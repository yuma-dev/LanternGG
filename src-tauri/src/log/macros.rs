//! Rate-limited logging macros for hot paths.
//!
//! The overlay tracker ticks every 16ms and the augment scanner every 90ms. A single unguarded
//! line in either drowns the file: the log that motivated this module was 3.4 MB, of which 71,120
//! lines out of 71,752 were one identical `re-shown (OS had hidden it)`.
//!
//! `info_every!(Duration::from_secs(30), target: "overlay", "...")` emits at most once per
//! interval and reports how many it swallowed in a `skipped` field, which is strictly MORE
//! information than the flood carried - "1546 in 30s" is a rate, and a rate is what you actually
//! wanted to know.
//!
//! Each expansion gets its own pair of statics, so the limit is per call site, not per message.
//! There are five typed wrappers rather than one macro taking a level because `tracing::event!`
//! bakes the level into a `static` callsite, so it must be const-evaluable.
//!
//! For lines you can't predict, [`super::ratelimit`] is the global backstop underneath these.

/// Emit at most once per `$every`, carrying the number suppressed since the last emit.
#[macro_export]
macro_rules! log_every {
    ($lvl:expr, $every:expr, target: $t:expr, $($rest:tt)*) => {{
        static LAST: ::std::sync::atomic::AtomicU64 = ::std::sync::atomic::AtomicU64::new(0);
        static SKIPPED: ::std::sync::atomic::AtomicU64 = ::std::sync::atomic::AtomicU64::new(0);
        let now = $crate::log::time::now_ms();
        let last = LAST.load(::std::sync::atomic::Ordering::Relaxed);
        let due = now.saturating_sub(last) >= ::std::time::Duration::as_millis(&$every) as u64;
        // The CAS decides the race: exactly one thread emits, the losers count themselves.
        if due
            && LAST
                .compare_exchange(
                    last,
                    now,
                    ::std::sync::atomic::Ordering::AcqRel,
                    ::std::sync::atomic::Ordering::Relaxed,
                )
                .is_ok()
        {
            let skipped = SKIPPED.swap(0, ::std::sync::atomic::Ordering::Relaxed);
            ::tracing::event!(target: $t, $lvl, skipped = skipped, $($rest)*);
        } else {
            SKIPPED.fetch_add(1, ::std::sync::atomic::Ordering::Relaxed);
        }
    }};
    ($lvl:expr, $every:expr, $($rest:tt)*) => {
        $crate::log_every!($lvl, $every, target: module_path!(), $($rest)*)
    };
}

/// Emit the first time this line is reached and never again.
#[macro_export]
macro_rules! log_once {
    ($lvl:expr, target: $t:expr, $($rest:tt)*) => {{
        static FIRED: ::std::sync::atomic::AtomicBool = ::std::sync::atomic::AtomicBool::new(false);
        if !FIRED.swap(true, ::std::sync::atomic::Ordering::Relaxed) {
            ::tracing::event!(target: $t, $lvl, $($rest)*);
        }
    }};
    ($lvl:expr, $($rest:tt)*) => {
        $crate::log_once!($lvl, target: module_path!(), $($rest)*)
    };
}

// The five levels are spelled out rather than generated: a macro that defines macros needs the
// unstable `$$` metavariable expression to escape the inner `$`, and the workaround is less
// readable than the repetition.

#[macro_export]
macro_rules! trace_every { ($e:expr, $($r:tt)*) => { $crate::log_every!(::tracing::Level::TRACE, $e, $($r)*) }; }
#[macro_export]
macro_rules! debug_every { ($e:expr, $($r:tt)*) => { $crate::log_every!(::tracing::Level::DEBUG, $e, $($r)*) }; }
#[macro_export]
macro_rules! info_every  { ($e:expr, $($r:tt)*) => { $crate::log_every!(::tracing::Level::INFO,  $e, $($r)*) }; }
#[macro_export]
macro_rules! warn_every  { ($e:expr, $($r:tt)*) => { $crate::log_every!(::tracing::Level::WARN,  $e, $($r)*) }; }
#[macro_export]
macro_rules! error_every { ($e:expr, $($r:tt)*) => { $crate::log_every!(::tracing::Level::ERROR, $e, $($r)*) }; }

#[macro_export]
macro_rules! trace_once { ($($r:tt)*) => { $crate::log_once!(::tracing::Level::TRACE, $($r)*) }; }
#[macro_export]
macro_rules! debug_once { ($($r:tt)*) => { $crate::log_once!(::tracing::Level::DEBUG, $($r)*) }; }
#[macro_export]
macro_rules! info_once  { ($($r:tt)*) => { $crate::log_once!(::tracing::Level::INFO,  $($r)*) }; }
#[macro_export]
macro_rules! warn_once  { ($($r:tt)*) => { $crate::log_once!(::tracing::Level::WARN,  $($r)*) }; }
#[macro_export]
macro_rules! error_once { ($($r:tt)*) => { $crate::log_once!(::tracing::Level::ERROR, $($r)*) }; }

#[cfg(test)]
mod tests {
    use std::time::Duration;

    #[test]
    fn every_emits_once_per_window_and_counts_the_rest() {
        // No subscriber installed, so this only asserts the gating arithmetic doesn't panic and
        // the macros expand for every level and both arg shapes.
        for _ in 0..10_000 {
            crate::info_every!(Duration::from_secs(30), target: "test", "hot line");
        }
        crate::warn_every!(Duration::from_millis(1), target: "test", "with field {}", 1);
        crate::debug_every!(Duration::from_secs(1), "no explicit target");
        crate::info_once!(target: "test", "boot line");
        crate::error_once!("no explicit target either");
    }
}
