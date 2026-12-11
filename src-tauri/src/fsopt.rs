//! HISTORY: LanternGG <= 0.15.2 forced League out of Independent Flip permanently via per-exe
//! registry flags. That cost FPS every match, so 0.15.3 only REVERTS them (`revert_legacy_flags`)
//! and forces composition on demand instead (flipbreak.rs). Original rationale kept below.
//!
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

const LAYERS_KEY: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
const FLAG: &str = "DISABLEDXMAXIMIZEDWINDOWEDMODE";
const GPU_PREFS_KEY: &str = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";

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

/// Undo the per-exe flags that LanternGG <= 0.15.2 wrote for `League of Legends.exe`:
/// the `DISABLEDXMAXIMIZEDWINDOWEDMODE` compat layer and `SwapEffectUpgradeEnable=0`.
///
/// Why they're gone: both force League's DX11 swapchain onto the legacy blt-model, DWM-composited
/// present path for the WHOLE match (and every later match - they persist in HKCU). That cost real
/// FPS and frame pacing on every movement, even with Lantern closed. The overlay now forces
/// composition only while it actually has something to show (see `flipbreak.rs`), so the
/// permanent flags are not needed. Only our own tokens are removed; anything else the user set
/// (HIGHDPIAWARE, GpuPreference=…, …) is preserved. Runs once per session; takes effect on the
/// game's next launch.
pub fn revert_legacy_flags() {
    if APPLIED.swap(true, Ordering::Relaxed) {
        return;
    }
    // Layers: space-separated, optional leading "~".
    for (name, data) in league_values(LAYERS_KEY) {
        let rest: Vec<&str> = data
            .split_whitespace()
            .filter(|t| *t != "~" && !t.eq_ignore_ascii_case(FLAG))
            .collect();
        if rest.len() == data.split_whitespace().filter(|t| *t != "~").count() {
            continue; // our flag isn't there
        }
        let new = if rest.is_empty() { None } else { Some(format!("~ {}", rest.join(" "))) };
        write_or_delete(LAYERS_KEY, &name, new.as_deref());
    }
    // UserGpuPreferences: ';'-separated tokens.
    for (name, data) in league_values(GPU_PREFS_KEY) {
        let toks: Vec<&str> = data.split(';').map(str::trim).filter(|t| !t.is_empty()).collect();
        let rest: Vec<&str> = toks
            .iter()
            .copied()
            .filter(|t| !t.eq_ignore_ascii_case("SwapEffectUpgradeEnable=0"))
            .collect();
        if rest.len() == toks.len() {
            continue;
        }
        let new = if rest.is_empty() { None } else { Some(format!("{};", rest.join(";"))) };
        write_or_delete(GPU_PREFS_KEY, &name, new.as_deref());
    }
}

/// (value name, REG_SZ data) for every value under `key` whose name is a League game exe path.
fn league_values(key: &str) -> Vec<(String, String)> {
    let Some(out) = run_reg(&["query", key]) else { return Vec::new() };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.lines()
        .filter_map(|l| {
            let (name, data) = l.trim().split_once("    REG_SZ    ")?;
            name.to_ascii_lowercase()
                .ends_with("league of legends.exe")
                .then(|| (name.trim().to_string(), data.trim().to_string()))
        })
        .collect()
}

fn write_or_delete(key: &str, name: &str, data: Option<&str>) {
    let res = match data {
        Some(d) => run_reg(&["add", key, "/v", name, "/t", "REG_SZ", "/d", d, "/f"]),
        None => run_reg(&["delete", key, "/v", name, "/f"]),
    };
    match res {
        Some(o) if o.status.success() => {
            tracing::info!(target: "fsopt", key, exe = %name, new = ?data, "reverted legacy League flag")
        }
        Some(o) => tracing::warn!(
            target: "fsopt",
            key,
            stderr = %String::from_utf8_lossy(&o.stderr).trim(),
            "reverting legacy League flag failed"
        ),
        None => tracing::warn!(target: "fsopt", "could not invoke reg.exe"),
    }
}
