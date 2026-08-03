//! In-memory tail of the log, for the in-app viewer, plus the 200ms pump that streams new lines
//! to the webview and drains rate-limit summaries.
//!
//! The ring is a second `fmt::Layer` behind a `MakeWriter` rather than a hand-written formatter,
//! so viewer lines are byte-identical to file lines for free.
//!
//! ## The feedback loop, and why every rule below is load-bearing
//!
//! The pump emits log lines to the webview. If emitting a batch could itself produce a log line,
//! that line lands in the ring, guaranteeing a non-empty next batch, which emits, which logs -
//! forever, at 5 Hz, filling the disk. So:
//!
//! 1. The ring layer filters out `lantern::log::*` entirely - a structural firewall, not a
//!    per-site fix, which is why every internal target in this module is namespaced that way.
//! 2. The emit-failure path uses an `AtomicU64` counter and never touches `tracing::`.
//! 3. `last_sent` advances even when the emit fails - retrying a batch that will fail again is
//!    the same loop with extra steps.
//! 4. The ring mutex is never held across `app.emit`, which crosses into webview IPC.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Lines kept in memory. ~2000 x ~200 B = ~400 KB resident, which buys a viewer that can show
/// the last few minutes without touching the disk.
const CAPACITY: usize = 2000;
const PUMP_INTERVAL: Duration = Duration::from_millis(200);
/// Event name the viewer subscribes to.
pub const STREAM_EVENT: &str = "log://lines";

#[derive(Clone, Serialize)]
pub struct Line {
    pub seq: u64,
    pub text: String,
}

struct Inner {
    lines: VecDeque<Line>,
    /// Monotonic and never reset, so the viewer can ask for "everything after N" and detect that
    /// it fell behind (the oldest retained seq being past N + 1 means lines were evicted).
    next_seq: u64,
}

#[derive(Clone)]
pub struct Ring(Arc<Mutex<Inner>>);

/// One page of the ring.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RingPage {
    pub lines: Vec<Line>,
    /// Oldest sequence still retained; a viewer whose cursor is below this missed lines.
    pub first_seq: u64,
    pub next_seq: u64,
}

fn lock(m: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Ring {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Inner { lines: VecDeque::with_capacity(CAPACITY), next_seq: 0 })))
    }

    pub fn writer(&self) -> RingMakeWriter {
        RingMakeWriter(Arc::clone(&self.0))
    }

    /// Lines after `after` (or the whole ring when `None`).
    pub fn page(&self, after: Option<u64>) -> RingPage {
        let g = lock(&self.0);
        let lines: Vec<Line> = match after {
            Some(a) => g.lines.iter().filter(|l| l.seq > a).cloned().collect(),
            None => g.lines.iter().cloned().collect(),
        };
        RingPage {
            lines,
            first_seq: g.lines.front().map(|l| l.seq).unwrap_or(g.next_seq),
            next_seq: g.next_seq,
        }
    }
}

impl Default for Ring {
    fn default() -> Self {
        Self::new()
    }
}

/// `MakeWriter` handing out a fresh [`RingWriter`] per event.
#[derive(Clone)]
pub struct RingMakeWriter(Arc<Mutex<Inner>>);

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for RingMakeWriter {
    type Writer = RingWriter;
    fn make_writer(&'a self) -> Self::Writer {
        RingWriter { ring: Arc::clone(&self.0), buf: Vec::with_capacity(256) }
    }
}

/// Accumulates one event's bytes and pushes on drop.
///
/// `fmt::Layer` currently issues exactly one `write_all` per event, but buffering until `Drop`
/// means a future change to that (or a formatter that writes the prefix separately) can't split
/// one event across two ring entries.
pub struct RingWriter {
    ring: Arc<Mutex<Inner>>,
    buf: Vec<u8>,
}

impl io::Write for RingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for RingWriter {
    fn drop(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(&self.buf).trim_end().to_string();
        let mut g = lock(&self.ring);
        let seq = g.next_seq;
        g.next_seq += 1;
        g.lines.push_back(Line { seq, text });
        while g.lines.len() > CAPACITY {
            g.lines.pop_front();
        }
    }
}

// ---- pump ----

/// Whether the in-app viewer is open. While false the pump skips emitting entirely and
/// fast-forwards its cursor, so closing the viewer doesn't build a backlog that gets dumped on
/// the next open (the viewer refills from [`Ring::page`] anyway).
static VIEWER_OPEN: AtomicBool = AtomicBool::new(false);
/// Failed `app.emit` calls. NOT logged - see the module docs.
static EMIT_ERRORS: AtomicU64 = AtomicU64::new(0);

pub fn set_viewer_open(open: bool) {
    VIEWER_OPEN.store(open, Ordering::Relaxed);
}

pub fn emit_errors() -> u64 {
    EMIT_ERRORS.load(Ordering::Relaxed)
}

/// Start the pump. Owns a plain OS thread, not a tokio task, so it survives async-runtime
/// trouble - the times we most want the viewer working are the times the app is misbehaving.
pub fn start_pump(app: AppHandle, ring: Ring, ratelimit: Arc<super::ratelimit::RateLimitLayer>) {
    let spawned = std::thread::Builder::new().name("lantern-log-pump".into()).spawn(move || {
        let mut last_sent: u64 = 0;
        loop {
            std::thread::sleep(PUMP_INTERVAL);
            super::ratelimit::drain_summaries(&ratelimit);

            if !VIEWER_OPEN.load(Ordering::Relaxed) {
                last_sent = lock(&ring.0).next_seq;
                continue;
            }
            // Clone out, then release the lock: emit crosses into webview IPC and holding the
            // ring across it would stall every thread that logs.
            let batch: Vec<Line> = {
                let g = lock(&ring.0);
                g.lines.iter().filter(|l| l.seq > last_sent).cloned().collect()
            };
            let Some(hi) = batch.last().map(|l| l.seq) else { continue };
            if app.emit(STREAM_EVENT, &batch).is_err() {
                EMIT_ERRORS.fetch_add(1, Ordering::Relaxed);
            }
            // Advance regardless of the outcome.
            last_sent = hi;
        }
    });
    debug_assert!(spawned.is_ok(), "log pump thread failed to spawn");
    let _ = spawned;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn push(ring: &Ring, s: &str) {
        use tracing_subscriber::fmt::MakeWriter;
        let mw = ring.writer();
        let mut w = mw.make_writer();
        write!(w, "{s}\n").unwrap();
        drop(w); // Drop is what commits the line
    }

    #[test]
    fn sequences_are_monotonic_and_paging_is_exclusive() {
        let ring = Ring::new();
        for i in 0..5 {
            push(&ring, &format!("line {i}"));
        }
        let all = ring.page(None);
        assert_eq!(all.lines.len(), 5);
        assert_eq!(all.first_seq, 0);
        assert_eq!(all.next_seq, 5);
        assert_eq!(all.lines[0].text, "line 0");

        let tail = ring.page(Some(2));
        assert_eq!(tail.lines.iter().map(|l| l.seq).collect::<Vec<_>>(), vec![3, 4]);
    }

    #[test]
    fn eviction_keeps_capacity_and_advances_first_seq() {
        let ring = Ring::new();
        for i in 0..(CAPACITY + 50) {
            push(&ring, &format!("line {i}"));
        }
        let page = ring.page(None);
        assert_eq!(page.lines.len(), CAPACITY);
        assert_eq!(page.next_seq as usize, CAPACITY + 50);
        // A viewer sitting at seq 0 can see it fell behind.
        assert_eq!(page.first_seq, 50);
    }

    #[test]
    fn a_split_write_still_produces_one_line() {
        use tracing_subscriber::fmt::MakeWriter;
        let ring = Ring::new();
        let mw = ring.writer();
        let mut w = mw.make_writer();
        w.write_all(b"first half ").unwrap();
        w.write_all(b"second half\n").unwrap();
        drop(w);
        let page = ring.page(None);
        assert_eq!(page.lines.len(), 1);
        assert_eq!(page.lines[0].text, "first half second half");
    }
}
