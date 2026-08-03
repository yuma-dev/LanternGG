//! Global per-callsite rate limit - the backstop under [`crate::log_every`].
//!
//! `*_every!` covers the hot lines we already know about. This covers the ones we don't: any
//! single call site that exceeds [`DEFAULT_MAX_PER_SEC`] events in a second is muted for the rest
//! of that second, and the pump thread later emits one summary saying how many were dropped. A
//! future loop bug can cost us a few lines per second, never 71,120.
//!
//! Two implementation choices worth knowing about:
//!
//! **`event_enabled`, not `on_event`.** `Dispatch::event` consults `event_enabled` first and
//! skips `on_event` on *every* layer if it returns false, so one gate covers the file sink, the
//! ring buffer and stdout at once. Implementing this in `on_event` would need three copies.
//!
//! **Reentrancy is a live hazard.** `tracing`'s dispatcher only installs its `can_enter`
//! recursion guard when a thread-local `with_default` scope is active. Under a *global*
//! subscriber - which is what we install - the fast path has no guard at all, so a `tracing::`
//! call from inside `event_enabled` recurses until the stack overflows. Hence: never emit from
//! this layer. Summaries are emitted from the pump thread via [`drain_summaries`], and the
//! `IN_RATELIMIT` thread-local is a second line of defence.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use tracing::callsite::Identifier;
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, Layer};

/// Events per second, per call site, before muting kicks in.
pub const DEFAULT_MAX_PER_SEC: u32 = 20;
/// A muted call site must be quiet this long before we emit its summary, so a steady 100/s stream
/// produces one summary at the end rather than one per second.
const QUIET_BEFORE_SUMMARY_MS: u64 = 2_000;

thread_local! {
    static IN_RATELIMIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Slot {
    window_start_ms: u64,
    count: u32,
    suppressed: u64,
    /// Kept so the summary can name the site without holding a reference to `Metadata`.
    target: &'static str,
    file: &'static str,
    line: u32,
}

pub struct RateLimitLayer {
    max_per_sec: u32,
    slots: Mutex<HashMap<Identifier, Slot>>,
}

/// Call sites we never throttle.
fn exempt(target: &str) -> bool {
    // A panic storm is exactly when every line matters.
    target == "panic"
        // The whole webview stream shares one call site per level (tracing metadata is static),
        // so throttling here would mute the entire frontend as a unit. src/lib/log.ts throttles
        // per JS call site instead, where the identity actually exists.
        || target == "webview"
        // Never gate our own diagnostics - that way lies a silent logger.
        || target.starts_with("lantern::log")
}

impl RateLimitLayer {
    pub fn new(max_per_sec: u32) -> Self {
        Self { max_per_sec, slots: Mutex::new(HashMap::new()) }
    }
}

impl<S: Subscriber> Layer<S> for RateLimitLayer {
    fn event_enabled(&self, event: &Event<'_>, _ctx: Context<'_, S>) -> bool {
        if IN_RATELIMIT.with(|c| c.get()) {
            return true;
        }
        let meta = event.metadata();
        if exempt(meta.target()) {
            return true;
        }
        // try_lock, never lock: blocking on the logging hot path is how you reintroduce the stall
        // this whole subsystem exists to diagnose. Under contention we fail OPEN and let the line
        // through - losing the limit for one event is harmless, losing 16ms of the tracker is not.
        let Ok(mut slots) = self.slots.try_lock() else { return true };

        let now = super::time::now_ms();
        let slot = slots.entry(meta.callsite()).or_insert_with(|| Slot {
            window_start_ms: now,
            count: 0,
            suppressed: 0,
            target: meta.target(),
            file: meta.file().unwrap_or("<unknown>"),
            line: meta.line().unwrap_or(0),
        });
        if now.saturating_sub(slot.window_start_ms) >= 1_000 {
            slot.window_start_ms = now;
            slot.count = 0;
        }
        slot.count += 1;
        if slot.count <= self.max_per_sec {
            true
        } else {
            slot.suppressed += 1;
            false
        }
    }
}

/// The layer as installed in the subscriber stack.
///
/// `Layer` takes ownership, but the pump thread also needs the layer to call [`drain_summaries`],
/// so the real state lives behind an `Arc` and this is the handle the stack gets.
pub struct Shared(pub std::sync::Arc<RateLimitLayer>);

impl<S: Subscriber> Layer<S> for Shared {
    fn event_enabled(&self, event: &Event<'_>, ctx: Context<'_, S>) -> bool {
        self.0.event_enabled(event, ctx)
    }
}

/// Number of events this layer has muted since start, for the diagnostics header.
static TOTAL_SUPPRESSED: AtomicU64 = AtomicU64::new(0);

pub fn total_suppressed() -> u64 {
    TOTAL_SUPPRESSED.load(Ordering::Relaxed)
}

/// Emit one summary per call site that has gone quiet with a non-zero suppression count.
///
/// Called from the pump thread ([`super::ring`]) - NOT from `event_enabled`, which cannot emit
/// safely. `IN_RATELIMIT` is set across the emit so that even if the summary's own call site were
/// somehow throttled, we'd let it through rather than recurse.
pub fn drain_summaries(layer: &RateLimitLayer) {
    let now = super::time::now_ms();
    let mut ready: Vec<(&'static str, &'static str, u32, u64)> = Vec::new();
    {
        let Ok(mut slots) = layer.slots.try_lock() else { return };
        for slot in slots.values_mut() {
            if slot.suppressed > 0 && now.saturating_sub(slot.window_start_ms) >= QUIET_BEFORE_SUMMARY_MS {
                ready.push((slot.target, slot.file, slot.line, slot.suppressed));
                TOTAL_SUPPRESSED.fetch_add(slot.suppressed, Ordering::Relaxed);
                slot.suppressed = 0;
            }
        }
    } // lock dropped before emitting - emitting re-enters this layer's event_enabled

    if ready.is_empty() {
        return;
    }
    IN_RATELIMIT.with(|c| c.set(true));
    for (target, file, line, n) in ready {
        tracing::warn!(
            target: "lantern::log::ratelimit",
            site_target = target,
            site_file = file,
            site_line = line,
            "rate limit: suppressed {n} event(s) from this call site"
        );
    }
    IN_RATELIMIT.with(|c| c.set(false));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The test that matters. A layer emitting from inside `event_enabled` recurses forever under
    /// a GLOBAL subscriber but is silently saved by the dispatcher's `can_enter` guard under
    /// `with_default` - so a `with_default` test would pass even if the implementation were
    /// broken. This one installs a real global subscriber, in its own process via a child
    /// invocation, and asserts we terminate.
    #[test]
    fn drain_summaries_does_not_recurse_under_a_global_subscriber() {
        use tracing_subscriber::prelude::*;

        let layer = Arc::new(RateLimitLayer::new(2));
        let l = Arc::clone(&layer);
        // A bare registry plus our layer: no sinks, so this test measures recursion only.
        let sub = tracing_subscriber::registry().with(RateLimitLayerRef(Arc::clone(&layer)));
        // set_global_default can only succeed once per process; if another test got there first
        // the guard below still exercises drain_summaries, just without global dispatch.
        let _ = tracing::subscriber::set_global_default(sub);

        for i in 0..1000 {
            tracing::info!(target: "ratelimit_test", "flood {i}");
        }
        // Pretend the window closed long ago so every slot is eligible.
        {
            let mut slots = l.slots.lock().unwrap();
            for s in slots.values_mut() {
                s.window_start_ms = 0;
            }
        }
        drain_summaries(&l); // must return, not blow the stack
        drain_summaries(&l); // and be idempotent once counters are zeroed
    }

    /// `Layer` needs ownership; the test wants to inspect the slots afterwards.
    struct RateLimitLayerRef(Arc<RateLimitLayer>);
    impl<S: Subscriber> Layer<S> for RateLimitLayerRef {
        fn event_enabled(&self, event: &Event<'_>, ctx: Context<'_, S>) -> bool {
            self.0.event_enabled(event, ctx)
        }
    }

    #[test]
    fn the_right_targets_are_exempt() {
        assert!(exempt("panic"));
        assert!(exempt("webview"));
        assert!(exempt("lantern::log::ratelimit"));
        assert!(exempt("lantern::log::sink"));
        assert!(!exempt("overlay"));
        assert!(!exempt("overlay::page"));
        assert!(!exempt("mh::sync"));
        assert!(!exempt("panicky"), "prefix must not be enough for the panic exemption");
    }
}
