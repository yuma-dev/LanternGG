//! App-wide logging.
//!
//! One stream carries everything: every Rust subsystem, both webviews, and panics. It is on disk
//! from the first millisecond of process life - [`init`] is the first statement in `run()`, before
//! `tauri::Builder` - which is the whole point. The logger this replaced only created its file
//! once the overlay tracker started, at the very end of `setup()`, so anything that failed before
//! that (settings, the match store, the main window, a missing WebView2 runtime, a panic) left no
//! trace whatsoever.
//!
//! ## Reading a line
//!
//! ```text
//! 2026-08-01T18:31:47.123Z  INFO overlay-tracker overlay: shown over client 1280x720 @ (316,160)
//! └─ UTC, ms resolution      │    └─ thread name  └─ target
//!                            └─ level
//! ```
//!
//! Milliseconds and thread names both matter: three loops tick concurrently at 16ms, 90ms and
//! 700ms, and the old format (time-of-day, 1s resolution, no thread) made their interleaving
//! impossible to untangle.
//!
//! ## Targets
//!
//! Targets are the old bracket prefixes promoted to first-class filters: `overlay`,
//! `overlay::page`, `env`, `elevation`, `hotkeys`, `flipbreak`, `fsopt`, `capture`, `cv`,
//! `autoscan`, `lcu`, `orch`, `push`, `data`, `ingame`, `mh::sync`, `mh::store`, `settings`,
//! `ipc`, `webview`, `panic`, `boot`. `EnvFilter` matches by prefix, so `mh=trace` covers both
//! `mh::sync` and `mh::store`.
//!
//! `lantern::log::*` is reserved for this subsystem's own diagnostics and is deliberately
//! excluded from the viewer stream - see [`ring`].
//!
//! ## Controlling it
//!
//! `LANTERN_LOG=overlay=debug,mh=trace` at startup, the persisted `logFilter` setting, or the
//! Diagnostics panel at runtime. The filter is behind a `reload` layer, so a level change takes
//! effect immediately without a restart.
//!
//! ## Volume
//!
//! Two mechanisms, because one is not enough. [`crate::info_every`] and friends throttle the hot
//! lines we know about; [`ratelimit`] is a global backstop that caps any single call site at 20
//! events/sec and reports what it dropped. The motivating log was 3.4 MB in 23 minutes, 71,120
//! lines of which were one repeated message.

pub mod commands;
pub mod export;
pub mod frontend;
pub mod macros;
pub mod panic;
pub mod ratelimit;
pub mod ring;
pub mod runfile;
pub mod sink;
pub mod time;

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tracing_subscriber::filter::{self, LevelFilter};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, reload, EnvFilter, Layer, Registry};

/// The reload handle's `S` is the subscriber the reload layer was applied to. Because the filter
/// is the FIRST `.with()` on a bare `Registry`, that is `Registry` - add it later in the chain and
/// this becomes an unnameable `Layered<...>` instead.
pub type FilterHandle = reload::Handle<EnvFilter, Registry>;

static FILTER: OnceLock<FilterHandle> = OnceLock::new();
/// `EnvFilter` is not `Clone` and cannot be stringified back to directives, so the current
/// directive string is kept alongside it for read-back by the Diagnostics panel.
static FILTER_STR: Mutex<String> = Mutex::new(String::new());
static SINK: OnceLock<sink::LogSink> = OnceLock::new();
static RING: OnceLock<ring::Ring> = OnceLock::new();
static RATELIMIT: OnceLock<Arc<ratelimit::RateLimitLayer>> = OnceLock::new();
static RUN_PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();

const DEFAULT_DIRECTIVES: &str = "info";

/// Install the subscriber and the panic hook. Call once, as early as possible.
///
/// The persisted filter cannot be read here - it lives in `settings.json`, whose path needs an
/// `AppHandle` we do not have yet - so this seeds from `LANTERN_LOG` or `info` and
/// [`apply_filter`] refines it a moment later in `setup()`. That is precisely what the reload
/// layer is for.
pub fn init() {
    let seed = std::env::var("LANTERN_LOG").unwrap_or_else(|_| DEFAULT_DIRECTIVES.to_string());
    let env = EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .parse_lossy(&seed);
    let (filter_layer, handle) = reload::Layer::<EnvFilter, Registry>::new(env);

    let run_file = runfile::RunFile::open_for_this_run();
    let run_path = run_file.current_path();
    let file_sink = sink::LogSink::start(run_file);
    let ring = ring::Ring::new();
    let limiter = Arc::new(ratelimit::RateLimitLayer::new(ratelimit::DEFAULT_MAX_PER_SEC));

    let file_layer = fmt::layer()
        .with_ansi(false)
        .with_target(true)
        .with_thread_names(true)
        .with_timer(time::LanternTime)
        .with_writer(file_sink.clone());

    let ring_layer = fmt::layer()
        .with_ansi(false)
        .with_target(true)
        .with_thread_names(true)
        .with_timer(time::LanternTime)
        .with_writer(ring.writer())
        // Firewall: the log subsystem's own events must never reach the viewer stream, or the
        // pump's emit-failure path could feed itself. See ring's module docs.
        .with_filter(filter::filter_fn(|m| !m.target().starts_with("lantern::log")));

    // Release builds set `windows_subsystem = "windows"`, so there is no console to write to.
    // `cfg!` rather than `#[cfg]` keeps both arms type-checked in both profiles.
    let stdout_layer = cfg!(debug_assertions).then(|| {
        fmt::layer()
            .with_ansi(false)
            .with_target(true)
            .with_thread_names(true)
            .with_timer(time::LanternTime)
            .with_writer(std::io::stdout)
    });

    Registry::default()
        .with(filter_layer) // FIRST: pins FilterHandle's S to Registry
        .with(file_layer)
        .with(ring_layer)
        .with(stdout_layer)
        .with(ratelimit::Shared(Arc::clone(&limiter))) // LAST: its event_enabled gate runs first
        .init();

    let _ = FILTER.set(handle);
    if let Ok(mut g) = FILTER_STR.lock() {
        *g = seed.clone();
    }
    let _ = SINK.set(file_sink);
    let _ = RING.set(ring);
    let _ = RATELIMIT.set(limiter);
    let _ = RUN_PATH.set(run_path);

    panic::install();
    session_header(&seed);
}

/// The first lines of every run: enough to answer "what was this build, on what machine, with
/// what privileges" without asking the user a single question.
fn session_header(directives: &str) {
    tracing::info!(
        target: "boot",
        version = env!("CARGO_PKG_VERSION"),
        profile = if cfg!(debug_assertions) { "debug" } else { "release" },
        pid = std::process::id(),
        filter = directives,
        "LanternGG starting"
    );
    match run_path() {
        Some(p) => tracing::info!(target: "boot", path = %p.display(), "log file"),
        // Both of these mean "you will not find a file for this run", which a user reporting a
        // bug needs to hear from us rather than discover by looking in an empty folder.
        None => tracing::warn!(target: "boot", "no log file this run (APPDATA unset or the log directory is not writable)"),
    }
    if SINK.get().is_some_and(|s| !s.writer_alive()) {
        tracing::warn!(target: "boot", "log writer thread did not start; nothing will be written to disk this run");
    }
    match std::env::current_exe() {
        Ok(exe) => tracing::info!(target: "boot", exe = %exe.display(), "executable"),
        Err(e) => tracing::warn!(target: "boot", error = %e, "current_exe failed"),
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        tracing::info!(target: "boot", args = ?args, "command line");
    }
}

/// Replace the active filter. Returns the parse error if the directives are malformed, so the
/// Diagnostics panel can show it instead of silently keeping the old level.
pub fn set_filter(directives: &str) -> Result<(), String> {
    let env = EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .parse(directives)
        .map_err(|e| e.to_string())?;
    let handle = FILTER.get().ok_or_else(|| "logging not initialised".to_string())?;
    // reload() rebuilds the callsite interest cache, so previously-disabled call sites start
    // firing immediately - no restart, and no stale per-callsite fast path.
    handle.reload(env).map_err(|e| e.to_string())?;
    if let Ok(mut g) = FILTER_STR.lock() {
        *g = directives.to_string();
    }
    tracing::info!(target: "lantern::log", directives, "log filter changed");
    Ok(())
}

/// The directives currently in force.
pub fn filter_string() -> String {
    FILTER_STR.lock().map(|g| g.clone()).unwrap_or_else(|_| DEFAULT_DIRECTIVES.to_string())
}

/// Apply the persisted filter (called from `setup()` once settings are loaded) and start the
/// viewer pump. A blank or invalid saved value leaves the startup seed in place.
pub fn init_late(app: &tauri::AppHandle, persisted: &str) {
    if !persisted.trim().is_empty() && persisted != filter_string() {
        if let Err(e) = set_filter(persisted) {
            tracing::warn!(target: "lantern::log", error = %e, persisted, "saved log filter is invalid; keeping startup filter");
        }
    }
    if let (Some(ring), Some(limiter)) = (RING.get(), RATELIMIT.get()) {
        ring::start_pump(app.clone(), ring.clone(), Arc::clone(limiter));
    }
}

/// Path of the log part currently being written.
pub fn run_path() -> Option<std::path::PathBuf> {
    RUN_PATH.get().cloned().flatten()
}

/// Lines currently held in memory, for the in-app viewer.
pub fn tail(after: Option<u64>) -> ring::RingPage {
    match RING.get() {
        Some(r) => r.page(after),
        None => ring::RingPage { lines: Vec::new(), first_seq: 0, next_seq: 0 },
    }
}

/// Block until everything logged so far is on disk. Returns false on timeout or if called from
/// the writer thread itself.
pub fn flush_blocking(timeout: Duration) -> bool {
    SINK.get().map(|s| s.flush_blocking(timeout)).unwrap_or(false)
}

/// Drain and stop the writer thread. Safe to call more than once.
pub fn shutdown() {
    let suppressed = ratelimit::total_suppressed();
    let emit_errors = ring::emit_errors();
    tracing::info!(
        target: "boot",
        rate_limited = suppressed,
        stream_emit_errors = emit_errors,
        "LanternGG shutting down"
    );
    if let Some(s) = SINK.get() {
        s.shutdown(Duration::from_secs(3));
    }
}
