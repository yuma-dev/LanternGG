//! Panic capture.
//!
//! Before this existed there was no `set_hook` anywhere in the app, so a panic in the overlay
//! tracker, the augment scanner, the hotkey pump, or either async task killed that subsystem
//! silently while the app kept looking healthy - and a panic during startup closed the window
//! with no file written at all, which is the report that started this work.
//!
//! Three independent recordings, cheapest-and-most-reliable last:
//!
//! 1. `tracing::error!` on target `panic`, so the line reaches the file, the in-app viewer and
//!    stdout like anything else (and is exempt from rate limiting - a panic storm is exactly when
//!    every line counts).
//! 2. A blocking flush, because the file sink is asynchronous and the process is probably about
//!    to die.
//! 3. A direct append + `sync_all` to `lantern-panic.log` on its own descriptor. This survives
//!    the cases the first two can't: the writer thread is the thing that panicked, the sink was
//!    never initialised, or the flush timed out. It is small, never rotated and never pruned - the
//!    one file a user can always be told to send.
//!
//! Scope: Rust panics only. Access violations out of the `windows` / `webview2-com` FFI are SEH
//! exceptions, not panics, and never reach this hook.

use std::io::Write;
use std::time::Duration;

thread_local! {
    /// A panic inside the hook would abort the process and lose everything, so re-entry bails.
    static IN_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How long to wait for the async sink to drain before falling back to the direct write.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

pub fn install() {
    let previous = std::panic::take_hook();
    // The parameter type is left inferred on purpose: it is `PanicHookInfo` on current Rust and
    // `PanicInfo` on older toolchains, and naming it would pin us to one.
    std::panic::set_hook(Box::new(move |info| {
        if IN_HOOK.with(|c| c.replace(true)) {
            return;
        }

        // Nothing below may panic: no unwrap, no indexing, no slicing.
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "<non-string panic payload>".to_string());
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown location>".to_string());
        let thread = std::thread::current().name().unwrap_or("<unnamed>").to_string();
        // force_capture ignores RUST_BACKTRACE - a user's machine will never have it set, and
        // this is the one place we cannot attach a debugger. `[profile.release] debug = 1` in
        // Cargo.toml is what makes the frames legible.
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();

        tracing::error!(
            target: "panic",
            thread = %thread,
            location = %location,
            "PANIC: {payload}\n{backtrace}"
        );

        let flushed = super::flush_blocking(FLUSH_TIMEOUT);

        if let Some(dir) = super::runfile::log_dir() {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(super::runfile::PANIC_FILE))
            {
                let _ = writeln!(
                    f,
                    "\n===== {} pid={} thread={thread} =====\n\
                     at {location}\n{payload}\n\n{backtrace}\n\
                     (async log sink flushed: {flushed})",
                    super::time::stamp_now(),
                    std::process::id()
                );
                let _ = f.sync_all();
            }
        }

        IN_HOOK.with(|c| c.set(false));
        // Keep the default stderr report for debug runs and for anything chaining after us.
        previous(info);
    }));
}
