# Logging

One stream carries everything: every Rust subsystem, both webviews, and panics. It is on disk from
the first millisecond of process life.

## Where the log is

```
%APPDATA%\gg.lantern.app\logs\
    lantern-<UTC YYYYMMDD-HHMMSS>-<pid>.log      one file per run
    lantern-<...>-<pid>.001.log                  further parts, past 32 MB
    lantern-panic.log                            never rotated, never pruned
```

Retention keeps the newest 20 runs, deleting whole runs (never a single part - a run missing its
tail is worse than no run, because you cannot tell truncation from a hang), and caps the folder at
512 MB.

From inside the app: **Settings > Diagnostics**. It has the file path, "Open folder", a live log
viewer, and **Export** - one button that writes a zip to the Desktop with the recent logs, the
panic file, `env.json`, and both config files, then reveals it in Explorer. That button exists so
collecting a log from someone is a single instruction instead of a conversation about
`%APPDATA%`.

## Reading a line

```
2026-08-01T18:31:47.123Z  INFO lantern-overlay-tracker overlay: shown over client w=1280 h=720
└─ UTC, ms                 │    └─ thread name        └─ target
                           └─ level
```

Milliseconds and thread names both matter. Three loops tick concurrently at 16ms, 90ms and 700ms;
the previous format (time-of-day, 1-second resolution, no thread) made their interleaving
impossible to untangle.

## Targets

The old bracket prefixes, promoted to real filters. `EnvFilter` matches by prefix, so `mh=trace`
covers `mh::sync` and `mh::store`.

| Target | What |
|---|---|
| `boot` | Session header, startup, shutdown |
| `env` | OS build, WebView2 version, MPO / windowed-game settings, in-game window diagnostics |
| `elevation` | UIPI / run-as-admin detection |
| `overlay`, `overlay::page` | The tracker; the overlay webview's own lines |
| `hotkeys`, `flipbreak`, `fsopt` | Tab/F8 hook, DWM flip breaker, per-exe compat flags |
| `capture`, `cv`, `autoscan` | Screen capture, OCR, the augment scan loop |
| `lcu`, `orch`, `push`, `data`, `ingame` | League client API, auto-apply, homeserver, Live Client |
| `mh::sync`, `mh::store` | Match-history sync and SQLite |
| `settings` | Config load/save |
| `ipc`, `webview` | Tauri command failures; everything from the two webviews |
| `panic` | Panic hook. Never rate-limited |
| `lantern::log::*` | The logging subsystem itself. Excluded from the viewer stream by design |

## Changing the level

Three ways, in precedence order at startup:

1. `LANTERN_LOG=overlay=debug,mh=trace` in the environment.
2. The persisted `logFilter` setting (Settings > Diagnostics > Detail level).
3. Default `info`.

The filter sits behind a `reload` layer, so a change from the UI takes effect **immediately**.
That is deliberate: restarting to raise the log level is how you lose the reproduction.

## Volume control

Two mechanisms, because one is not enough.

**Explicit**, for hot paths you know about:

```rust
crate::info_every!(Duration::from_secs(30), target: "overlay", "re-shown (OS had hidden it)");
```

Emits at most once per interval and carries a `skipped` count. That count is a rate, which is
more useful than the flood was - the log that motivated this system was 3.4 MB over 23 minutes,
71,120 of its 71,752 lines being that exact message.

`*_every!` and `*_once!` exist at all five levels. Each expansion gets its own counters, so the
limit is per call site, not per message.

**Automatic**, for the ones you don't: `log/ratelimit.rs` caps any single call site at 20
events/sec and, once it goes quiet, emits one summary of what it dropped. `panic` and `webview`
are exempt (the whole webview stream shares one Rust call site, so throttling it there would mute
the entire frontend at once; `src/lib/log.ts` throttles per JS call site instead).

## Frontend

`src/lib/log.ts` gives `log.info("overlay", …)` and friends. It batches (500ms, or immediately on
`error`, or on `pagehide`) into a single `app_log_batch` command.

`src/routes/+layout.svelte` is the one mount point both windows share, so it installs
`window.onerror`, `unhandledrejection`, and `console.*` capture there. `console.*` is wrapped, not
replaced - devtools behaves exactly as before, the lines just also reach the file.

`src/lib/tauri.ts` wraps `invoke` once, so every command failure lands on target `ipc` and slow
calls (>250ms) log at debug. Around thirty call sites in the app end in `.catch(() => {})` on
purpose, so the UI cannot break on a backend hiccup; the wrapper means the failure is on record
before it is swallowed.

The overlay's heartbeat is **not** a log line. `overlay_heartbeat` is its own command that
bypasses the batching, because the Rust stall detector compares "now" against the last beat and a
buffered beat would drift the baseline. A page-side rate limit on this exact signal once produced
a false STALL on game entry.

## Panics

`log/panic.rs` records three times, cheapest-and-most-reliable last:

1. `tracing::error!` on target `panic`, so it reaches the file, the viewer and stdout.
2. A blocking flush, because the sink is asynchronous and the process is probably about to die.
3. A direct append + `sync_all` to `lantern-panic.log` on its own descriptor - which survives the
   writer thread being the thing that panicked, the sink never having initialised, or the flush
   timing out.

Rust panics only. Access violations out of the `windows` / `webview2-com` FFI are SEH exceptions
and never reach this hook.

`[profile.release] debug = 1` is what makes the backtraces legible on a user's machine.

## Implementation notes

- **No `tracing-appender`.** Its `io::Write::flush` is a no-op with no blocking drain, and its
  `WorkerGuard` only flushes on `Drop` - which never runs for a `static` and is skipped by the
  `process::exit` Tauri reaches on every exit path. The panic path needs a real guarantee, so
  `log/sink.rs` owns the writer.
- **The sink is a double buffer, not a channel**: one mutex acquisition and zero allocations per
  line, with batching for free. The logger it replaced did open + write + close per line, from a
  16ms loop.
- **Layer order is load-bearing.** The reloadable filter must be the first `.with()` or the handle
  type becomes unnameable; the rate limiter must be last so its `event_enabled` gate runs before
  any sink.
- **The rate limiter must never emit.** `tracing`'s dispatcher only installs its recursion guard
  under a thread-local `with_default` scope; with a global subscriber the fast path has no guard,
  so a `tracing::` call from inside `event_enabled` recurses until the stack overflows. Summaries
  are emitted from the pump thread instead. The test for this runs under a *global* subscriber on
  purpose - a `with_default` test would pass even if the implementation were broken.
- **The viewer stream must never log.** If emitting a batch could produce a log line, that line
  enters the ring, guaranteeing a non-empty next batch - forever. The ring layer filters out
  `lantern::log::*` entirely, which makes the whole class of bug unreachable rather than fixing
  one instance of it.
