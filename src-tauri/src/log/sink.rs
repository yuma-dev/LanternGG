//! The asynchronous file sink: a staging buffer, a writer thread, and a *real* blocking flush.
//!
//! Why not `tracing-appender`: its `io::Write::flush` is a no-op with no public way to block
//! until the queue drains, and its `WorkerGuard` only drains on `Drop` - which never runs for a
//! `static` and is skipped entirely by the `std::process::exit` Tauri reaches on every exit path.
//! The panic hook needs a guarantee, so we own the writer.
//!
//! Why a double buffer rather than a channel: one mutex acquisition and ZERO allocations per
//! line (the formatted bytes are appended straight into a reused `Vec`), and batching falls out
//! for free - a burst from the 16ms tracker loop becomes one `write_all`. Compare the logger
//! this replaces, which did open + write + close for every single line.

use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::runfile::RunFile;

/// Wake the writer early once the staging buffer passes this, instead of waiting for the timer.
const NOTIFY_BYTES: usize = 64 * 1024;
/// Worst-case time a line can sit in memory. Also bounds what a hard kill (`taskkill /F`, a
/// bugcheck) can lose, which is why it is short.
const MAX_LATENCY: Duration = Duration::from_millis(500);
/// Hard ceiling on the staging buffer. Past this we count drops rather than grow without bound -
/// a logging subsystem must never be the thing that OOMs the app.
const STAGING_CAP: usize = 8 * 1024 * 1024;

struct Buf {
    bytes: Vec<u8>,
    /// Bumped by `flush_blocking`; the writer copies it to `done_gen` after syncing.
    want_gen: u64,
    done_gen: u64,
    dropped: u64,
    shutdown: bool,
}

struct Shared {
    buf: Mutex<Buf>,
    cv: Condvar,
    /// Whether the writer thread spawned. `init()` runs before the subscriber exists, so a spawn
    /// failure cannot be logged where it happens - the session header reports it instead.
    /// Without this, "the log file is empty" would have no explanation anywhere.
    writer_alive: std::sync::atomic::AtomicBool,
}

thread_local! {
    /// Set on the writer thread. `flush_blocking` checks it so a panic *inside* the writer thread
    /// doesn't deadlock the panic hook against itself.
    static IN_WRITER_THREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The `MakeWriter` handed to the fmt layer. Cheap to clone; every clone shares one staging buffer.
#[derive(Clone)]
pub struct LogSink(Arc<Shared>);

/// A mutex here is always recoverable: a poisoned lock just means some thread panicked while
/// logging, and the buffer contents are still perfectly valid bytes. Never propagate the panic -
/// right after a panic is exactly when we need the log to keep working.
fn lock(m: &Mutex<Buf>) -> MutexGuard<'_, Buf> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl LogSink {
    /// Start the writer thread for `file`.
    pub fn start(mut file: RunFile) -> Self {
        let shared = Arc::new(Shared {
            buf: Mutex::new(Buf {
                bytes: Vec::with_capacity(256 * 1024),
                want_gen: 0,
                done_gen: 0,
                dropped: 0,
                shutdown: false,
            }),
            cv: Condvar::new(),
            writer_alive: std::sync::atomic::AtomicBool::new(false),
        });

        let worker = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name("lantern-log-writer".into())
            .spawn(move || {
                IN_WRITER_THREAD.with(|c| c.set(true));
                loop {
                    let (batch, gen, shutdown, dropped) = {
                        let mut g = lock(&worker.buf);
                        while g.bytes.is_empty() && g.want_gen == g.done_gen && !g.shutdown {
                            let (ng, _) = worker
                                .cv
                                .wait_timeout(g, MAX_LATENCY)
                                .unwrap_or_else(|e| e.into_inner());
                            g = ng;
                        }
                        let batch = std::mem::replace(&mut g.bytes, Vec::with_capacity(256 * 1024));
                        (batch, g.want_gen, g.shutdown, std::mem::take(&mut g.dropped))
                    }; // lock released BEFORE any I/O - a slow disk must not stall logging threads

                    if dropped > 0 {
                        use io::Write;
                        let _ = writeln!(
                            file,
                            "{} WARN lantern::log::sink: staging buffer full, dropped {dropped} write(s)",
                            super::time::stamp_now()
                        );
                    }
                    if !batch.is_empty() {
                        use io::Write;
                        let _ = file.write_all(&batch);
                    }

                    let needs_sync = {
                        let g = lock(&worker.buf);
                        g.done_gen < gen
                    };
                    if needs_sync {
                        let _ = io::Write::flush(&mut file);
                        file.sync();
                    }

                    let mut g = lock(&worker.buf);
                    g.done_gen = gen;
                    let done = g.shutdown && g.bytes.is_empty();
                    drop(g);
                    worker.cv.notify_all(); // wake flush_blocking waiters

                    if shutdown && done {
                        break;
                    }
                }
            });

        // If the thread can't start we still hand back a usable sink; lines accumulate up to
        // STAGING_CAP and are then counted as dropped. Logging must never be the reason the app
        // fails to boot - `writer_alive` is how the session header reports the degradation.
        debug_assert!(spawned.is_ok(), "log writer thread failed to spawn");
        shared.writer_alive.store(spawned.is_ok(), std::sync::atomic::Ordering::Relaxed);

        Self(shared)
    }

    /// Whether the writer thread actually started. False means nothing will reach disk this run.
    pub fn writer_alive(&self) -> bool {
        self.0.writer_alive.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Block until everything written so far is on disk, or `timeout` elapses. Returns whether it
    /// actually landed - the panic hook records that answer so a truncated log is self-describing.
    pub fn flush_blocking(&self, timeout: Duration) -> bool {
        if IN_WRITER_THREAD.with(|c| c.get()) {
            return false; // would wait on ourselves
        }
        let target = {
            let mut g = lock(&self.0.buf);
            g.want_gen += 1;
            g.want_gen
        };
        self.0.cv.notify_all();

        let deadline = Instant::now() + timeout;
        let mut g = lock(&self.0.buf);
        while g.done_gen < target {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else { return false };
            let (ng, res) = self.0.cv.wait_timeout(g, rem).unwrap_or_else(|e| e.into_inner());
            g = ng;
            if res.timed_out() && g.done_gen < target {
                return false;
            }
        }
        true
    }

    /// Drain and stop the writer thread. Idempotent.
    pub fn shutdown(&self, timeout: Duration) {
        {
            let mut g = lock(&self.0.buf);
            g.shutdown = true;
        }
        self.flush_blocking(timeout);
    }
}

impl io::Write for LogSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut g = lock(&self.0.buf);
        if g.bytes.len() + buf.len() > STAGING_CAP {
            g.dropped += 1;
            return Ok(buf.len()); // claim success: a logging failure must not become an error path
        }
        g.bytes.extend_from_slice(buf);
        let big = g.bytes.len() >= NOTIFY_BYTES;
        drop(g);
        if big {
            self.0.cv.notify_one();
        }
        Ok(buf.len())
    }

    /// Deliberately a no-op: the fmt layer flushes after every event, and honouring that would
    /// undo the batching. Real flushing is [`LogSink::flush_blocking`].
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogSink {
    type Writer = LogSink;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A scratch log dir. Tests must never touch the real `%APPDATA%` log folder.
    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lanterngg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_line_reaches_disk_after_a_blocking_flush() {
        let dir = temp_dir("sink");
        let sink = LogSink::start(RunFile::open_in(dir.clone()));
        let mut w = sink.clone();
        for i in 0..1000 {
            writeln!(w, "line {i}").unwrap();
        }
        assert!(sink.flush_blocking(Duration::from_secs(5)), "flush should complete well inside 5s");

        // The point of flush_blocking: after it returns true, the bytes are readable. This is
        // what the panic hook depends on, and what tracing-appender cannot promise.
        let written: String = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
            .collect();
        assert_eq!(written.lines().count(), 1000, "every line should be on disk");
        assert!(written.contains("line 0") && written.contains("line 999"));

        sink.shutdown(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn staging_cap_counts_drops_instead_of_growing() {
        let dir = temp_dir("sinkcap");
        let sink = LogSink::start(RunFile::open_in(dir.clone()));
        let mut w = sink.clone();
        let chunk = vec![b'x'; 1024 * 1024];
        // Far more than STAGING_CAP, faster than the writer can drain - must not panic or OOM.
        for _ in 0..64 {
            w.write_all(&chunk).unwrap();
        }
        sink.shutdown(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_splits_a_long_run_into_parts() {
        let dir = temp_dir("sinkroll");
        let sink = LogSink::start(RunFile::open_in(dir.clone()));
        let mut w = sink.clone();
        // Comfortably past PART_MAX_BYTES (32 MiB), in chunks small enough to stay under the
        // staging cap while the writer drains.
        let chunk = vec![b'y'; 512 * 1024];
        for _ in 0..80 {
            w.write_all(&chunk).unwrap();
            sink.flush_blocking(Duration::from_secs(5));
        }
        sink.shutdown(Duration::from_secs(5));

        let parts = std::fs::read_dir(&dir).unwrap().flatten().count();
        assert!(parts >= 2, "expected the run to roll into parts, found {parts} file(s)");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
