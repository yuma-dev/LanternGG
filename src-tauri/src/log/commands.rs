//! Tauri commands backing the Diagnostics panel and the in-app log viewer.

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogStatus {
    /// Current `EnvFilter` directives.
    pub filter: String,
    /// Absolute path of the log part being written (empty when logging to disk is unavailable).
    pub file: String,
    /// Log directory, for the "open folder" button and for telling a user where to look.
    pub dir: String,
    /// Events dropped by the global rate limiter so far. A large number here is itself a finding.
    pub rate_limited: u64,
    /// Failed viewer-stream emits. Not logged (that would feed back), so it is surfaced here.
    pub stream_emit_errors: u64,
}

#[tauri::command]
pub fn log_status() -> LogStatus {
    LogStatus {
        filter: super::filter_string(),
        file: super::run_path().map(|p| p.display().to_string()).unwrap_or_default(),
        dir: super::runfile::log_dir().map(|p| p.display().to_string()).unwrap_or_default(),
        rate_limited: super::ratelimit::total_suppressed(),
        stream_emit_errors: super::ring::emit_errors(),
    }
}

/// Change the log level live. Persists the choice so the next run starts the same way.
#[tauri::command]
pub fn log_set_filter(app: tauri::AppHandle, directives: String) -> Result<(), String> {
    super::set_filter(&directives)?;
    let mut s = crate::settings::get();
    s.log_filter = directives;
    crate::settings::save(&app, s);
    Ok(())
}

/// Lines currently in the in-memory ring. Pass the last sequence you have to get only new ones.
#[tauri::command]
pub fn log_tail(after: Option<u64>) -> super::ring::RingPage {
    super::tail(after)
}

/// Gate the 200ms viewer stream. While closed the pump does not emit at all.
#[tauri::command]
pub fn log_viewer_set_open(open: bool) {
    super::ring::set_viewer_open(open);
}

/// Reveal the log folder in Explorer.
///
/// Done from Rust rather than the frontend so `capabilities/default.json` does not have to be
/// widened past the `opener:default` set it already has.
#[tauri::command]
pub fn log_open_dir() -> Result<(), String> {
    let dir = super::runfile::log_dir().ok_or_else(|| "no log directory".to_string())?;
    open_in_explorer(&dir)
}

/// Build a diagnostics zip and reveal it. Returns the path so the UI can show it.
#[tauri::command]
pub fn export_diagnostics(app: tauri::AppHandle) -> Result<String, String> {
    let path = super::export::build(&app)?;
    let _ = reveal_in_explorer(&path);
    Ok(path.display().to_string())
}

pub(crate) fn open_in_explorer(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(path)
            // explorer.exe returns a nonzero exit code even on success, so only a spawn failure
            // is worth reporting.
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Windows only".into())
    }
}

pub(crate) fn reveal_in_explorer(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg("/select,")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Windows only".into())
    }
}
