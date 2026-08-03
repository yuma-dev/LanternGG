//! Elevation (admin) detection + one-click self-elevation.
//!
//! The root cause of the long "overlay shows but Tab-hold and CV are dead in game" hunt: the
//! Riot Client on the affected machine was set to "Run as administrator", so the whole League
//! tree ran elevated. UIPI then makes Windows hide keyboard state (GetAsyncKeyState AND
//! WH_KEYBOARD_LL) from our non-elevated process while the elevated game has focus, and blocks
//! capturing its window - everything else (rendering, events, tracking) keeps working, which is
//! why it looked like a webview freeze.
//!
//! So: detect the mismatch two ways (the RUNASADMIN compat flag on Riot/League executables, and
//! the live elevation of the client/game processes we track), surface a warning with the two
//! fixes, and make "run LanternGG as administrator" a one-click, remembered choice - the
//! `run_as_admin` setting relaunches the app through a UAC prompt on every start until the user
//! toggles it back off in Settings.

use serde::Serialize;
use tauri::AppHandle;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevationStatus {
    /// Are WE running elevated right now?
    pub self_elevated: bool,
    /// Was an elevated League client/game process seen this run while we're not elevated?
    pub mismatch: bool,
    /// Riot/League executables whose app-compat layer contains RUNASADMIN.
    pub admin_flagged: Vec<String>,
}

/// Is the current process elevated?
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::GetCurrentProcess;
        proc_elevated(GetCurrentProcess()).unwrap_or(false)
    }
    #[cfg(not(windows))]
    false
}

#[cfg(windows)]
unsafe fn proc_elevated(proc: windows::Win32::Foundation::HANDLE) -> Option<bool> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::OpenProcessToken;

    let mut tok = HANDLE::default();
    unsafe { OpenProcessToken(proc, TOKEN_QUERY, &mut tok) }.ok()?;
    let mut info = TOKEN_ELEVATION::default();
    let mut n = 0u32;
    let r = unsafe {
        GetTokenInformation(
            tok,
            TokenElevation,
            Some(&mut info as *mut TOKEN_ELEVATION as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut n,
        )
    };
    let _ = unsafe { CloseHandle(tok) };
    r.ok()?;
    Some(info.TokenIsElevated != 0)
}

/// Elevation of another process by pid (PROCESS_QUERY_LIMITED_INFORMATION works cross-elevation).
#[cfg(windows)]
fn pid_elevated(pid: u32) -> Option<bool> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let e = proc_elevated(h);
        let _ = CloseHandle(h);
        e
    }
}

/// Riot/League executables flagged "Run this program as an administrator" (RUNASADMIN in the
/// AppCompatFlags\Layers data), across HKCU and HKLM ("for all users"). Catches the problem
/// BEFORE a game is even running.
pub fn admin_flagged_riot_apps() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    #[cfg(windows)]
    for root in ["HKCU", "HKLM"] {
        let key = format!(r"{root}\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers");
        let Some(out) = crate::fsopt::run_reg(&["query", &key]) else { continue };
        if !out.status.success() {
            continue;
        }
        // Line shape: `    C:\path\to.exe    REG_SZ    ~ RUNASADMIN HIGHDPIAWARE`.
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some(idx) = line.find("REG_SZ") else { continue };
            let name = line[..idx].trim();
            let data = line[idx + "REG_SZ".len()..].trim();
            let lname = name.to_ascii_lowercase();
            if data.to_ascii_uppercase().contains("RUNASADMIN")
                && (lname.contains("riot") || lname.contains("league"))
                && !found.iter().any(|f| f.eq_ignore_ascii_case(name))
            {
                found.push(name.to_string());
            }
        }
    }
    found
}

#[cfg(windows)]
static MISMATCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Runtime check when the tracker latches onto a League window: log both sides' elevation and,
/// on a mismatch (they're admin, we're not), emit ONE `elevation-warning` event per run so the
/// main window can show the banner.
#[cfg(windows)]
pub fn check_pids(app: &AppHandle, what: &str, pids: &std::collections::HashSet<u32>) {
    use std::sync::atomic::Ordering;
    use tauri::Emitter;

    let me = is_elevated();
    let Some((pid, other)) = pids.iter().find_map(|&pid| pid_elevated(pid).map(|e| (pid, e))) else {
        tracing::warn!(target: "elevation", lantern = me, what, "token query failed for every pid");
        return;
    };
    tracing::info!(target: "elevation", lantern = me, what, other, pid, "elevation");
    if other && !me {
        MISMATCH.store(true, Ordering::Relaxed);
        tracing::warn!(
            target: "elevation",
            what,
            "elevation MISMATCH - {what} is admin, we are not: Windows blocks our key-state \
             reads and window capture while it has focus (Tab-hold + CV dead). Fix: remove 'Run as \
             administrator' from Riot/League, or run LanternGG as administrator."
        );
        if !WARNED.swap(true, Ordering::Relaxed) {
            let _ = app.emit("elevation-warning", serde_json::json!({ "what": what }));
        }
    }
}

#[tauri::command]
pub fn get_elevation_status() -> ElevationStatus {
    ElevationStatus {
        self_elevated: is_elevated(),
        #[cfg(windows)]
        mismatch: MISMATCH.load(std::sync::atomic::Ordering::Relaxed),
        #[cfg(not(windows))]
        mismatch: false,
        admin_flagged: admin_flagged_riot_apps(),
    }
}

/// Relaunch this exe elevated (UAC prompt). Returns only on failure (user declined / launch
/// error); on success the current process exits.
#[cfg(windows)]
fn relaunch_elevated(app: &AppHandle) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let h = unsafe {
        ShellExecuteW(None, w!("runas"), &HSTRING::from(exe.as_os_str()), None, None, SW_SHOWNORMAL)
    };
    // ShellExecute contract: values > 32 mean success.
    if h.0 as isize > 32 {
        tracing::info!(target: "elevation", "relaunching elevated - exiting this instance");
        // The relaunch is a process exit; get what we have on disk first.
        crate::log::flush_blocking(std::time::Duration::from_secs(2));
        app.exit(0);
        Ok(())
    } else {
        Err("UAC prompt was declined".into())
    }
}

/// One-click "run LanternGG as administrator": persist the choice FIRST (the elevated instance
/// must read it on startup), relaunch through UAC, and roll the setting back if the user declines.
#[tauri::command]
pub fn restart_elevated(app: AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut s = crate::settings::get();
        s.run_as_admin = true;
        crate::settings::save(&app, s);
        if let Err(e) = relaunch_elevated(&app) {
            let mut s = crate::settings::get();
            s.run_as_admin = false;
            crate::settings::save(&app, s);
            return Err(e);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Windows only".into())
    }
}

/// Startup hook: if the user chose "start as administrator" and we aren't, relaunch elevated
/// (UAC prompt every start - that's the remembered choice). Declining the prompt falls through
/// to a normal non-elevated run instead of locking the user out of the app.
///
/// Returns true when the elevated instance was launched and this process is exiting, so the
/// caller can stop setting up a process that is about to die.
///
/// CAUTION for callers: `relaunch_elevated` goes through `ShellExecuteW`, which PUMPS THE
/// WINDOWS MESSAGE QUEUE while the UAC dialog is up. Any queued webview IPC gets dispatched
/// during that call, so every global a command can touch must already be initialized before this
/// runs. See the ordering comment in `lib.rs::run`.
#[cfg(windows)]
pub fn auto_elevate_on_startup(app: &AppHandle) -> bool {
    if crate::settings::get().run_as_admin && !is_elevated() {
        match relaunch_elevated(app) {
            Ok(()) => return true,
            Err(e) => tracing::warn!(
                target: "elevation",
                error = %e,
                "start-as-admin is on but elevation failed - continuing non-elevated"
            ),
        }
    }
    false
}
