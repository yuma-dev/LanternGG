//! Webview log ingestion: both windows' lines land in the same file as the Rust ones, ordered by
//! the same clock.
//!
//! Before this, only the overlay route could log (via `overlay_page_log`), the main window had no
//! path to disk at all, and neither window installed `window.onerror` or an `unhandledrejection`
//! handler - a JS exception in either was completely invisible.
//!
//! ## Why one static target
//!
//! `tracing::event!` bakes target and level into a `static` callsite, so neither can come from a
//! runtime value. The workaround is a five-arm match over the level (five static call sites) with
//! the JS module name carried as the `src` *field* rather than as a target. The alternative - a
//! closed enum of Rust-side targets - would mean editing Rust to add a JS module, and per-module
//! JS filtering belongs in JS anyway, where you can drop a line before it crosses IPC.
//!
//! Consequence: all frontend lines at a given level share one callsite, so the global rate
//! limiter would mute the entire webview stream as a unit. `webview` is exempt there; throttling
//! happens per JS call site in `src/lib/log.ts`.

use serde::Deserialize;

/// Most lines a single batch may carry. A page stuck in a logging loop costs us 500 lines per
/// flush interval, not the disk.
const MAX_BATCH: usize = 500;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebLine {
    /// `error` | `warn` | `info` | `debug` | anything else -> trace.
    pub level: String,
    /// JS-side module/component name, e.g. `overlay`, `mh`, `ipc`.
    pub target: String,
    pub msg: String,
    /// Unix millis recorded in the page when the line was *created*.
    ///
    /// Kept as a field rather than used as the line's timestamp: the gap between it and the
    /// ingest timestamp is the batching delay plus IPC latency, and a growing gap is direct
    /// evidence for "the page is frozen but Rust is alive" - the exact question this app has
    /// spent several releases trying to answer.
    pub ts: u64,
    /// Window label: `main` or `overlay`. The known freeze bug is overlay-specific.
    pub win: String,
}

macro_rules! emit {
    ($lvl:expr, $l:expr) => {
        ::tracing::event!(
            target: "webview",
            $lvl,
            src = %$l.target,
            win = %$l.win,
            cts = $l.ts,
            "{}",
            $l.msg
        )
    };
}

/// Receive a batch of lines from a webview.
#[tauri::command]
pub fn app_log_batch(lines: Vec<WebLine>) {
    for l in lines.into_iter().take(MAX_BATCH) {
        match l.level.as_str() {
            "error" => emit!(tracing::Level::ERROR, l),
            "warn" => emit!(tracing::Level::WARN, l),
            "info" => emit!(tracing::Level::INFO, l),
            "debug" => emit!(tracing::Level::DEBUG, l),
            _ => emit!(tracing::Level::TRACE, l),
        }
    }
}
