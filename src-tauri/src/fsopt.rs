//! Force League out of Independent Flip / fullscreen optimizations so an external always-on-top
//! overlay actually composites over it.
//!
//! The problem: when Windows grants the (borderless) game "Independent Flip" / fullscreen
//! optimizations, the GPU scans the game's back buffer straight to the display, bypassing DWM
//! compositing. A separate top-most transparent window - our overlay - then has nothing to ride
//! on top of and is invisible. Whether this kicks in is GPU/driver/setting dependent, which is
//! exactly why the overlay shows on one "borderless" machine and not another.
//!
//! Every reliable in-game overlay (Discord, Steam, Blitz) sidesteps this by injecting and drawing
//! inside the game's own swapchain - but injecting into a Vanguard-protected process is a ban
//! risk we won't take. The no-injection, no-admin, no-user-action fix is to set the per-user
//! app-compat layer `DISABLEDXMAXIMIZEDWINDOWEDMODE` for League's executable. That disables
//! fullscreen optimizations for that exe, forcing the legacy composited windowed path, so DWM
//! composites and the overlay shows. It takes effect on the game's next launch.
//!
//! We read the existing layer string first and merge, so any flags the user set themselves
//! (HIGHDPIAWARE, RunAsAdmin, …) are preserved rather than clobbered.

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};

static APPLIED: AtomicBool = AtomicBool::new(false);
static SWAP_APPLIED: AtomicBool = AtomicBool::new(false);

const LAYERS_KEY: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
const FLAG: &str = "DISABLEDXMAXIMIZEDWINDOWEDMODE";
const GPU_PREFS_KEY: &str = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";

/// Full path of the running `League of Legends.exe` (the game, not the client), via sysinfo -
/// the same source `overlay::pids_for` uses.
fn league_exe_path() -> Option<String> {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    for proc in sys.processes().values() {
        if proc.name().to_string_lossy().contains("League of Legends") {
            if let Some(exe) = proc.exe() {
                return Some(exe.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// Run `reg.exe` with no console window (we're a GUI process - a visible flash would be ugly).
pub(crate) fn run_reg(args: &[&str]) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
}

/// Existing compat-layer string for `exe` (the `REG_SZ` data), or None if no value is set yet.
fn existing_layers(exe: &str) -> Option<String> {
    read_reg_value(LAYERS_KEY, exe)
}

/// Read one registry value's data via `reg.exe query` (no console window). Returns the data
/// string after the type token, or None if the key/value doesn't exist.
pub(crate) fn read_reg_value(key: &str, value: &str) -> Option<String> {
    let out = run_reg(&["query", key, "/v", value])?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // Line shape: `    <name>    REG_SZ    <data>`. Name and data can both contain spaces, but
    // the type token is a stable delimiter, so split on it.
    for line in text.lines() {
        for ty in ["REG_EXPAND_SZ", "REG_DWORD", "REG_QWORD", "REG_SZ"] {
            if let Some(idx) = line.find(ty) {
                return Some(line[idx + ty.len()..].trim().to_string());
            }
        }
    }
    None
}

/// Ensure fullscreen optimizations are disabled for the running League executable. Idempotent and
/// cheap to call repeatedly - it does real work at most once per session (guarded by `APPLIED`),
/// and only once it can resolve the exe path (so calling it before the game launches is a no-op
/// that retries later).
pub fn ensure_disabled() {
    if APPLIED.load(Ordering::Relaxed) {
        return;
    }
    let Some(exe) = league_exe_path() else {
        return; // game not running yet - try again next time we find its window
    };

    let current = existing_layers(&exe).unwrap_or_default();
    if current
        .split_whitespace()
        .any(|t| t.eq_ignore_ascii_case(FLAG))
    {
        // Already disabled - by us on a previous run, or by the user. Nothing to do.
        APPLIED.store(true, Ordering::Relaxed);
        tracing::info!(target: "fsopt", exe = %exe, "fullscreen-opt already disabled");
        return;
    }

    // Merge: preserve any flags the user set, drop the leading "~" marker, re-add it once.
    let mut tokens: Vec<&str> = current.split_whitespace().filter(|t| *t != "~").collect();
    tokens.push(FLAG);
    let value = format!("~ {}", tokens.join(" "));

    match run_reg(&["add", LAYERS_KEY, "/v", &exe, "/t", "REG_SZ", "/d", &value, "/f"]) {
        Some(o) if o.status.success() => {
            APPLIED.store(true, Ordering::Relaxed);
            tracing::info!(
                target: "fsopt",
                exe = %exe,
                value = %value,
                "disabled fullscreen optimizations; takes effect on the next game launch"
            );
        }
        Some(o) => tracing::warn!(
            target: "fsopt",
            stderr = %String::from_utf8_lossy(&o.stderr).trim(),
            "reg add failed"
        ),
        None => tracing::warn!(target: "fsopt", "could not invoke reg.exe"),
    }
}

/// Ensure Windows 11's "Optimizations for windowed games" is disabled for the running League
/// executable. On 24H2+ this optimization upgrades even windowed/borderless games to the
/// flip-model presentation path, which bypasses DWM composition exactly like classic fullscreen
/// optimizations do - and `DISABLEDXMAXIMIZEDWINDOWEDMODE` does NOT cover it. Writing
/// `SwapEffectUpgradeEnable=0` per-exe under UserGpuPreferences is the same registry value the
/// supported Settings > Graphics "Don't use optimizations for windowed games" checkbox writes:
/// HKCU, no admin, takes effect on the game's next launch. Merges with any tokens already there
/// (GpuPreference=…, etc.). Idempotent, same call pattern as `ensure_disabled`.
pub fn ensure_swap_upgrade_disabled() {
    if SWAP_APPLIED.load(Ordering::Relaxed) {
        return;
    }
    let Some(exe) = league_exe_path() else {
        return; // game not running yet - try again next time we find its window
    };

    let current = read_reg_value(GPU_PREFS_KEY, &exe).unwrap_or_default();
    let mut tokens: Vec<&str> = current
        .split(';')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.iter().any(|t| t.eq_ignore_ascii_case("SwapEffectUpgradeEnable=0")) {
        SWAP_APPLIED.store(true, Ordering::Relaxed);
        tracing::info!(target: "fsopt", exe = %exe, "windowed-game optimizations already disabled");
        return;
    }
    tokens.retain(|t| !t.to_ascii_lowercase().starts_with("swapeffectupgradeenable"));
    tokens.push("SwapEffectUpgradeEnable=0");
    let value = format!("{};", tokens.join(";"));

    match run_reg(&["add", GPU_PREFS_KEY, "/v", &exe, "/t", "REG_SZ", "/d", &value, "/f"]) {
        Some(o) if o.status.success() => {
            SWAP_APPLIED.store(true, Ordering::Relaxed);
            tracing::info!(
                target: "fsopt",
                exe = %exe,
                value = %value,
                "disabled windowed-game optimizations; takes effect on the next game launch"
            );
        }
        Some(o) => tracing::warn!(
            target: "fsopt",
            stderr = %String::from_utf8_lossy(&o.stderr).trim(),
            "reg add (UserGpuPreferences) failed"
        ),
        None => tracing::warn!(target: "fsopt", "could not invoke reg.exe"),
    }
}
