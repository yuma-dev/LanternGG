//! The "Export diagnostics" bundle.
//!
//! The point is to replace a conversation. Collecting a log used to mean telling a user, over
//! chat, to open `%APPDATA%\gg.lantern.app\logs` - a path that appeared in no UI string and no
//! document - and pick the right file out of twenty. Now they press one button and send a zip.
//!
//! What goes in is chosen so the first reply after "here's the zip" can be an answer rather than
//! another question: the logs, the panic file, the environment facts that differ between the
//! machine where the overlay works and the one where it doesn't, and both settings files. What
//! stays out: the match-history database (it is large and it is the user's game data - row counts
//! answer "is sync working?" without shipping it).

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;
use tauri::Manager;

/// Runs included beyond the current one. Enough to cover "it broke, I restarted, it broke again".
const PREVIOUS_RUNS: usize = 4;

/// Build the zip and return its path.
pub fn build(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = super::runfile::log_dir().ok_or_else(|| "no log directory".to_string())?;

    // Flush first: the sink is asynchronous, and the most interesting lines are usually the last
    // ones the user saw before pressing the button.
    super::flush_blocking(std::time::Duration::from_secs(3));

    let out_dir = app
        .path()
        .desktop_dir()
        .or_else(|_| app.path().download_dir())
        .map_err(|e| format!("no place to write the export: {e}"))?;
    let stamp = super::time::utc_stamp(super::time::now_ms() / 1000);
    let out_path = out_dir.join(format!("LanternGG-diagnostics-{stamp}.zip"));

    let file = std::fs::File::create(&out_path).map_err(|e| format!("create {out_path:?}: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts: zip::write::FileOptions<'_, ()> =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    for (name, bytes) in collect(app, &dir) {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;

    tracing::info!(target: "lantern::log", path = %out_path.display(), "diagnostics exported");
    Ok(out_path)
}

/// `(name in zip, contents)`. Anything unreadable is skipped rather than failing the export - a
/// partial bundle is worth far more than an error message.
fn collect(app: &tauri::AppHandle, dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();

    // Logs, newest runs first.
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .collect();
    files.sort();
    files.reverse();

    // Current run's parts + the previous few runs, plus the panic file whatever its age.
    let current = super::run_path();
    let mut kept = 0usize;
    for p in files {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let is_panic = name == super::runfile::PANIC_FILE;
        let is_current = current.as_deref() == Some(p.as_path());
        if !is_panic && !is_current {
            if kept >= PREVIOUS_RUNS * 2 {
                continue;
            }
            kept += 1;
        }
        if let Ok(bytes) = std::fs::read(&p) {
            out.push((format!("logs/{name}"), bytes));
        }
    }

    out.push(("env.json".into(), env_json(app).into_bytes()));

    // Both settings files, read straight off disk so we capture exactly what the app will load
    // next start rather than the in-memory copy.
    if let Ok(cfg) = app.path().app_config_dir() {
        for name in ["settings.json", "overlay.json"] {
            if let Ok(bytes) = std::fs::read(cfg.join(name)) {
                out.push((format!("config/{name}"), bytes));
            }
        }
    }

    out
}

fn env_json(app: &tauri::AppHandle) -> String {
    let mut v = json!({
        "app": {
            "version": env!("CARGO_PKG_VERSION"),
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
            "pid": std::process::id(),
            "exe": std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default(),
            "exportedAt": super::time::stamp_now(),
        },
        "log": {
            "filter": super::filter_string(),
            "rateLimited": super::ratelimit::total_suppressed(),
            "streamEmitErrors": super::ring::emit_errors(),
        },
        "os": {
            "name": sysinfo::System::long_os_version().unwrap_or_else(|| "?".into()),
            "kernel": sysinfo::System::kernel_version().unwrap_or_else(|| "?".into()),
            "webview2": tauri::webview_version().unwrap_or_else(|_| "?".into()),
        },
    });

    // Windows-only facts, every one of which has been the answer to a real bug report: the MPO
    // override that made the overlay invisible, the windowed-game optimizations that broke
    // compositing, and the elevation mismatch that killed Tab-hold and capture through UIPI.
    #[cfg(windows)]
    {
        v["graphics"] = json!({
            "OverlayTestMode": crate::fsopt::read_reg_value(
                r"HKLM\SOFTWARE\Microsoft\Windows\Dwm", "OverlayTestMode",
            ),
            "DirectXUserGlobalSettings": crate::fsopt::read_reg_value(
                r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences", "DirectXUserGlobalSettings",
            ),
        });
        v["elevation"] = json!({
            "selfElevated": crate::elevation::is_elevated(),
            "adminFlagged": crate::elevation::admin_flagged_riot_apps(),
        });
    }

    // Row counts only - enough to tell "sync never ran" from "sync ran and found nothing",
    // without shipping the user's match database.
    v["matchStore"] = json!(crate::store::counts());
    let _ = app;

    serde_json::to_string_pretty(&v).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
}
