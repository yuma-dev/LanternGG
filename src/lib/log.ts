// Webview side of the app-wide log.
//
// Lines from both windows are batched and shipped to Rust, where they join the same per-run file
// as everything else, ordered by the same clock. Before this the main window had no path to disk
// at all and the overlay only had a single ad-hoc command, so a JS exception in either window was
// completely invisible from a user's machine.
//
// Three rules this file exists to enforce:
//
//  1. Logging must never throw into UI code. Every path here swallows its own errors.
//  2. Logging must never become the bottleneck. Lines are batched, not sent one IPC call each,
//     and errors flush immediately because they are the ones you cannot afford to lose to a
//     crash a moment later.
//  3. A runaway caller must not flood the log. Rust's global rate limiter exempts `webview`
//     (every frontend line shares one Rust callsite, so throttling there would mute the whole
//     stream at once), which means per-site throttling has to happen here.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

export type Level = "error" | "warn" | "info" | "debug" | "trace";

interface Line {
  level: Level;
  target: string;
  msg: string;
  ts: number;
  win: string;
}

// `main` or `overlay`. Read once - the known overlay freeze bug is window-specific, so every
// line has to say which webview it came from.
let windowLabel = "?";
try {
  windowLabel = getCurrentWindow().label;
} catch {
  // Not running under Tauri (vite dev in a plain browser). Console still works.
}

const FLUSH_MS = 500;
// Past this the buffer flushes early rather than growing.
const MAX_BUFFERED = 200;
// Matches the backend's per-batch cap; anything beyond is dropped with a count.
const MAX_BATCH = 500;

let buffer: Line[] = [];
let timer: ReturnType<typeof setTimeout> | null = null;
let dropped = 0;
let sending = false;

function schedule() {
  if (timer !== null) return;
  timer = setTimeout(() => {
    timer = null;
    void flush();
  }, FLUSH_MS);
}

/** Ship whatever is buffered. Safe to call at any time; never throws. */
export async function flush(): Promise<void> {
  if (sending || buffer.length === 0) return;
  const batch = buffer.slice(0, MAX_BATCH);
  buffer = buffer.slice(MAX_BATCH);
  if (dropped > 0) {
    batch.unshift({
      level: "warn",
      target: "log",
      msg: `frontend log buffer overflowed, dropped ${dropped} line(s)`,
      ts: Date.now(),
      win: windowLabel,
    });
    dropped = 0;
  }
  sending = true;
  try {
    await invoke("app_log_batch", { lines: batch });
  } catch {
    // The IPC bridge is down. Reporting that through the same bridge is not an option, and
    // re-queueing would retry forever - so the batch is dropped and the console keeps the copy.
  } finally {
    sending = false;
    if (buffer.length > 0) schedule();
  }
}

function push(level: Level, target: string, msg: string) {
  if (buffer.length >= MAX_BUFFERED + MAX_BATCH) {
    dropped++;
    return;
  }
  buffer.push({ level, target, msg, ts: Date.now(), win: windowLabel });
  // Errors go now: the thing that made you log an error is often about to take the page with it.
  if (level === "error" || buffer.length >= MAX_BUFFERED) void flush();
  else schedule();
}

function fmt(parts: unknown[]): string {
  return parts
    .map((p) => {
      if (typeof p === "string") return p;
      if (p instanceof Error) return `${p.name}: ${p.message}${p.stack ? `\n${p.stack}` : ""}`;
      try {
        return JSON.stringify(p);
      } catch {
        return String(p);
      }
    })
    .join(" ");
}

export const log = {
  error: (target: string, ...parts: unknown[]) => push("error", target, fmt(parts)),
  warn: (target: string, ...parts: unknown[]) => push("warn", target, fmt(parts)),
  info: (target: string, ...parts: unknown[]) => push("info", target, fmt(parts)),
  debug: (target: string, ...parts: unknown[]) => push("debug", target, fmt(parts)),
  trace: (target: string, ...parts: unknown[]) => push("trace", target, fmt(parts)),
};

// ---- per-call-site throttling ----

const lastEmit = new Map<string, { at: number; skipped: number }>();

/**
 * Log at most once per `everyMs` for a given `key`, reporting how many were suppressed.
 *
 * The frontend mirror of Rust's `info_every!`. Use it for anything inside an animation frame,
 * a resize handler, or a poll - the pattern that produced a 3.4 MB log file with 71,120 copies
 * of one line.
 */
export function logEvery(everyMs: number, level: Level, target: string, key: string, ...parts: unknown[]) {
  const now = Date.now();
  const prev = lastEmit.get(key);
  if (prev && now - prev.at < everyMs) {
    prev.skipped++;
    return;
  }
  const skipped = prev?.skipped ?? 0;
  lastEmit.set(key, { at: now, skipped: 0 });
  push(level, target, skipped > 0 ? `${fmt(parts)} (skipped ${skipped})` : fmt(parts));
}

// ---- global capture ----

let installed = false;

/**
 * Install `window.onerror`, `unhandledrejection`, and `console.*` capture.
 *
 * Called from the shared `+layout.svelte`, which is the one mount point both windows go through.
 * `console.*` is wrapped rather than replaced: devtools keeps working exactly as before, the
 * lines just also reach the file.
 */
export function installGlobalCapture() {
  if (installed || typeof window === "undefined") return;
  installed = true;

  window.addEventListener("error", (e) => {
    // Resource load failures (img/script) fire here too, with no `error` object.
    const where = e.filename ? ` at ${e.filename}:${e.lineno}:${e.colno}` : "";
    log.error("window", e.error ?? e.message ?? "unknown error", where);
  });

  window.addEventListener("unhandledrejection", (e) => {
    log.error("window", "unhandled rejection:", e.reason);
  });

  // Last chance to get buffered lines out before the page goes away.
  window.addEventListener("pagehide", () => void flush());

  const console_ = window.console;
  for (const [method, level] of [
    ["error", "error"],
    ["warn", "warn"],
    ["info", "info"],
    ["log", "debug"],
    ["debug", "trace"],
  ] as const) {
    const original = console_[method]?.bind(console_);
    if (!original) continue;
    console_[method] = (...args: unknown[]) => {
      original(...args);
      push(level, "console", fmt(args));
    };
  }

  log.info("boot", `webview ready (${windowLabel})`);
}
