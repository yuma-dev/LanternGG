//! Docked client / in-game overlay.
//!
//! A SINGLE transparent, always-on-top, no-activate webview window that docks to the League
//! client. One webview (not several) keeps it lean — the cost we fought to get idle CPU down.
//!
//! A background thread (Win32) tracks the client window: it positions the overlay over the
//! client, shows it only while the client is the active window, and emits the client geometry
//! to the page so it can lay out its cards. Because a transparent window still eats clicks, the
//! same thread polls the cursor and toggles click-through (`set_ignore_cursor_events`) so the
//! window is interactive ONLY while the cursor is over one of the page's cards — every gap
//! passes clicks straight through to the client. No second webview, no per-pixel region.

use serde_json::json;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

pub const OVERLAY_LABEL: &str = "overlay";

/// Debug full-screen mode: when on, the overlay covers the whole primary monitor regardless of
/// which app is focused (and the augment scan captures the screen, not the game window), so an
/// Arena VOD played fullscreen exercises the entire detection + chip UI without a live game.
static DEBUG_FULLSCREEN: AtomicBool = AtomicBool::new(false);

pub fn set_debug(on: bool) {
    DEBUG_FULLSCREEN.store(on, Ordering::Relaxed);
    println!("[overlay] debug full-screen mode {}", if on { "ON" } else { "off" });
}
pub fn debug_on() -> bool {
    DEBUG_FULLSCREEN.load(Ordering::Relaxed)
}

/// True while the in-game overlay is actually on screen (game context shown, or debug mode).
/// The auto-scan loop uses this to know when to capture + detect augments.
static GAME_SHOWN: AtomicBool = AtomicBool::new(false);
fn set_game_shown(v: bool) {
    GAME_SHOWN.store(v, Ordering::Relaxed);
}
pub fn game_overlay_active() -> bool {
    debug_on() || GAME_SHOWN.load(Ordering::Relaxed)
}

/// Append a diagnostic line to this run's overlay log (and stdout). Lets us debug "the overlay
/// doesn't show" on machines we can't reach — the file shows whether League windows are found,
/// the overlay is shown, monitor geometry, etc.
///
/// One file per app run, named by start time, kept permanently under
/// `%APPDATA%\gg.lantern.app\logs` (pruned to the newest [`LOG_KEEP`]) — so a session that
/// exhibited the bug can still be collected after the app was restarted.
pub(crate) fn dlog(msg: &str) {
    // UTC time-of-day prefix: freeze diagnosis is about GAPS between lines (heartbeats stopping,
    // events never arriving), which an unstamped log can't show.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (h, m, s) = (secs % 86_400 / 3600, secs % 3600 / 60, secs % 60);
    let line = format!("[{h:02}:{m:02}:{s:02}] {msg}");
    println!("{line}");
    use std::io::Write;
    static PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    let path = PATH.get_or_init(init_log_file);
    if let Some(path) = path {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    }
}

const LOG_KEEP: usize = 20;

/// Create `%APPDATA%\gg.lantern.app\logs`, prune old overlay logs, and pick this run's file name
/// (UTC start time). Called once, lazily, from the first `dlog`.
fn init_log_file() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("APPDATA")?)
        .join("gg.lantern.app")
        .join("logs");
    std::fs::create_dir_all(&dir).ok()?;

    // Prune: keep the newest LOG_KEEP-1 existing logs (plus the one this run creates). Names sort
    // chronologically, so lexicographic order is enough.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut logs: Vec<_> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("overlay-") && n.ends_with(".log"))
            })
            .collect();
        logs.sort();
        for old in logs.iter().rev().skip(LOG_KEEP - 1) {
            let _ = std::fs::remove_file(old);
        }
    }

    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(dir.join(format!("overlay-{}.log", utc_stamp(secs))))
}

/// `YYYYMMDD-HHMMSS` (UTC) from unix seconds — civil-date math, avoids pulling in chrono.
fn utc_stamp(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (h, m, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    // Howard Hinnant's civil_from_days, shifted so the era starts on 0000-03-01.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mth <= 2 { y + 1 } else { y };
    format!("{y:04}{mth:02}{d:02}-{h:02}{m:02}{s:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn utc_stamp_matches_known_dates() {
        assert_eq!(super::utc_stamp(1_751_700_000), "20250705-072000");
        assert_eq!(super::utc_stamp(951_847_200), "20000229-180000"); // leap day
        assert_eq!(super::utc_stamp(0), "19700101-000000");
    }
}

// Logical-pixel margins the overlay adds around the client rect: room for the logo that
// straddles the top-left corner and the modules that sit off the right edge.
const M_LEFT: f64 = 90.0;
const M_TOP: f64 = 90.0;
const M_RIGHT: f64 = 460.0;
const M_BOTTOM: f64 = 60.0;

/// Interactive card rectangles (logical CSS px within the overlay) reported by the page.
/// The cursor poll uses these to decide when the window should be click-through.
fn hit_rects() -> &'static Mutex<Vec<[f64; 4]>> {
    static C: OnceLock<Mutex<Vec<[f64; 4]>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Vec::new()))
}

/// The page calls this whenever its cards move/resize, passing [x,y,w,h] in CSS px.
#[tauri::command]
pub fn overlay_set_hit_rects(rects: Vec<[f64; 4]>) {
    if let Ok(mut g) = hit_rects().lock() {
        *g = rects;
    }
}

/// Unix millis of the overlay page's last heartbeat (0 = none yet) + whether the current gap has
/// already been flagged. The page heartbeats every few seconds; the tracker logs when they stop
/// while the in-game overlay is up — that's the "overlay shows but is frozen" report, and the
/// surrounding [page] lines tell us which layer died (page JS suspended vs events not delivered).
static LAST_PAGE_HB_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PAGE_HB_STALLED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Page-side diagnostics land in the same per-run log as the Rust side, interleaved by timestamp.
/// Heartbeat messages ("hb ...") also feed the tracker's stall detector.
#[tauri::command]
pub fn overlay_page_log(msg: String) {
    if msg.starts_with("hb") {
        LAST_PAGE_HB_MS.store(now_ms(), Ordering::Relaxed);
        if PAGE_HB_STALLED.swap(false, Ordering::Relaxed) {
            dlog("[page] heartbeat RESUMED");
        }
        // The page beats every ~3s for its whole life so the stall detector always has a fresh
        // baseline (rate-limiting on the page side made the last-beat time go stale by up to 30s
        // and produced a false STALL on game entry). Write every beat while the game overlay is
        // up — that's the evidence — but only 1-in-10 idle so idle logs stay small.
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        if !game_overlay_active() && n % 10 != 0 {
            return;
        }
    }
    dlog(&format!("[page] {msg}"));
}

/// Create the overlay window (hidden until the tracker shows it over the client).
pub fn open_overlay(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(OVERLAY_LABEL).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("overlay".into()))
        .title("LanternGG Overlay")
        .inner_size(600.0, 400.0)
        .position(-10000.0, -10000.0) // parked offscreen until first placement
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()?;
    let _ = win.set_ignore_cursor_events(true); // start click-through
    #[cfg(windows)]
    {
        set_overlay_exstyle(&win);
        disable_window_animations(&win);
    }
    Ok(())
}

/// Turn off DWM's open/minimize/maximize/restore transition animations for the overlay window.
/// Without this, the first interaction (or a show) plays a window min/maximize animation that
/// flashes the overlay and snaps it back — jarring for a docked HUD that should just appear.
#[cfg(windows)]
fn disable_window_animations(win: &tauri::WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
    if let Ok(hwnd) = win.hwnd() {
        let disable: i32 = 1; // BOOL TRUE
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &disable as *const i32 as *const core::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

#[cfg(windows)]
fn set_overlay_exstyle(win: &tauri::WebviewWindow) {
    // WS_EX_NOACTIVATE: clicking a card never steals focus from the client (so it stays the
    // foreground window). WS_EX_TOOLWINDOW: never appears in the alt-tab list.
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let ex = ex | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        }
    }
}

#[cfg(not(windows))]
pub fn start_tracker(_app: AppHandle) {}

#[cfg(windows)]
pub fn start_tracker(app: AppHandle) {
    std::thread::spawn(move || tracker_loop(app));
}

#[cfg(windows)]
fn tracker_loop(app: AppHandle) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
    };

    // The overlay docks to either the champ-select client (LeagueClientUx) or the in-game
    // window (League of Legends), preferring the game when both are open. `context` tells the
    // page which layout to render; `target_pids` is the pid set of whichever we latched onto.
    let mut client: Option<HWND> = None;
    let mut client_pids: HashSet<u32> = HashSet::new();
    let mut game_pids: HashSet<u32> = HashSet::new();
    let mut target_pids: HashSet<u32> = HashSet::new();
    let mut context = "client";
    let mut last_tab = false;
    let mut last_rescan = Instant::now() - Duration::from_secs(10);
    let mut last_pid_refresh = Instant::now() - Duration::from_secs(10);

    crate::hotkeys::start(); // observe-only Tab/F8 watch for in-game interaction

    let mut shown = false;
    let mut ignoring = true; // current click-through state
    // Screen position of the flip-breaker pixel while it's up (None = hidden). See flipbreak.rs.
    let mut breaker_at: Option<(i32, i32)> = None;
    let mut last_diag = Instant::now() - Duration::from_secs(10);
    let mut last_geom: Option<(i32, i32, i32, i32)> = None;
    let mut last_fgw: isize = 0; // previous foreground window (re-raise on change)
    let mut tick: u64 = 0;

    // Our own overlay handle (for the foreground test — clicking a card must not hide us).
    // Only the overlay itself counts: the standalone "main" window must NOT keep the overlay
    // shown, otherwise focusing the companion app leaves the overlay floating over it.
    let mut self_hwnds: Vec<isize> = Vec::new();
    if let Some(w) = app.get_webview_window(OVERLAY_LABEL) {
        if let Ok(h) = w.hwnd() {
            self_hwnds.push(h.0 as isize);
        }
    }

    dlog(&format!(
        "[overlay] tracker start — overlay webview present={}, self_hwnds={}",
        app.get_webview_window(OVERLAY_LABEL).is_some(),
        self_hwnds.len()
    ));
    dlog_env();
    dlog_webview_args_later();
    let mut last_game_diag = Instant::now() - Duration::from_secs(60);
    let mut last_hb_check = Instant::now();

    loop {
        tick = tick.wrapping_add(1);
        let active_fast = shown; // poll fast (cursor) only while visible
        std::thread::sleep(Duration::from_millis(if active_fast { 16 } else { 250 }));

        let overlay = match app.get_webview_window(OVERLAY_LABEL) {
            Some(w) => w,
            None => continue,
        };

        // Page-heartbeat stall detector: the page beats every ~3s while the in-game overlay is
        // up. Rust staying alive while the beats stop is the frozen-overlay bug, caught in the
        // log the moment it happens (RESUMED is logged from overlay_page_log).
        if last_hb_check.elapsed() >= Duration::from_secs(2) {
            last_hb_check = Instant::now();
            let last = LAST_PAGE_HB_MS.load(Ordering::Relaxed);
            if game_overlay_active() && last != 0 {
                let age_ms = now_ms().saturating_sub(last);
                if age_ms > 10_000 && !PAGE_HB_STALLED.swap(true, Ordering::Relaxed) {
                    dlog(&format!(
                        "[page] heartbeat STALLED — last beat {:.1}s ago (page JS frozen or invoke path dead; Rust alive)",
                        age_ms as f64 / 1000.0
                    ));
                }
            }
        }

        // --- Debug full-screen mode: cover the whole primary monitor, always visible, no window
        // tracking. Lets an Arena VOD played fullscreen drive the augment UI + detection. ---
        if debug_on() {
            if let Some(r) = primary_monitor_rect() {
                // Debug mode shows the VISIBLE flip-breaker square at the monitor's bottom-left:
                // if the square shows over the game while the overlay doesn't, non-layered
                // windows reach the screen and the bug is confined to layered-window handling.
                let bpos = (r.left, r.bottom - 1);
                if breaker_at != Some(bpos) {
                    crate::flipbreak::show_debug_at(bpos.0, bpos.1);
                    breaker_at = Some(bpos);
                    dlog(&format!("[flipbreak] debug square shown at ({},{})", bpos.0, bpos.1));
                }
            }
            if let Some(r) = primary_monitor_rect() {
                let scale = overlay.scale_factor().unwrap_or(1.0);
                let (ox, oy, ow, oh) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
                let geom = (ox, oy, ow, oh);
                if last_geom != Some(geom) {
                    let _ = overlay.set_position(PhysicalPosition::new(ox, oy));
                    let _ = overlay.set_size(PhysicalSize::new(ow.max(1) as u32, oh.max(1) as u32));
                    last_geom = Some(geom);
                }
                if !shown {
                    let _ = overlay.show();
                    let _ = overlay.set_always_on_top(true);
                    shown = true;
                    dlog(&format!("[overlay] DEBUG full-screen: covering {ow}x{oh}"));
                } else if tick.is_multiple_of(64) {
                    let _ = overlay.set_always_on_top(true);
                }
                let cw = ow as f64 / scale;
                let ch = oh as f64 / scale;
                let _ = app.emit(
                    "overlay-target",
                    json!({
                        "present": true, "active": true, "context": "game", "debug": true,
                        "marginLeft": 0.0, "marginTop": 0.0,
                        "clientW": cw, "clientH": ch, "overlayW": cw, "overlayH": ch,
                        "monLeft": 0.0, "monTop": 0.0, "monRight": cw, "monBottom": ch,
                    }),
                );
                context = "game";
                interact_tick(&app, &overlay, "game", ox, oy, scale, &mut last_tab, &mut ignoring);
            }
            continue;
        } else if shown && last_geom.is_some() && client.is_none() {
            // Just left debug mode with no client to track — hide so the normal path re-acquires.
            let _ = overlay.hide();
            shown = false;
            last_geom = None;
            if breaker_at.take().is_some() {
                crate::flipbreak::hide();
            }
        }

        // Keep the League PID set fresh so the by-process foreground test below stays correct
        // even when the client recreates or restarts its windows. Only while hidden (idle 250ms
        // loop) so we never add a process scan to the in-game fast path.
        if !shown
            && ((client_pids.is_empty() && game_pids.is_empty())
                || last_pid_refresh.elapsed() > Duration::from_secs(2))
        {
            client_pids = pids_for(&["LeagueClientUx"]);
            game_pids = pids_for(&["League of Legends"]);
            last_pid_refresh = Instant::now();
        }

        // Periodic state dump so a "the overlay never shows" report has something to read.
        if last_diag.elapsed() > Duration::from_secs(3) {
            last_diag = Instant::now();
            dlog(&format!(
                "[overlay] state: client_pids={} game_pids={} target={} ctx={} shown={} debug={}",
                client_pids.len(),
                game_pids.len(),
                client.map(|h| format!("{:?}", h.0)).unwrap_or_else(|| "none".into()),
                context,
                shown,
                debug_on()
            ));
        }

        // Deeper in-game diagnostics (every 10s): both windows' rects/styles/cloak state and
        // their relative z-order. Tells a z-order fight (game window above the overlay) apart
        // from a composition bypass (overlay above the game yet invisible on screen).
        if context == "game" && last_game_diag.elapsed() > Duration::from_secs(10) {
            if let Some(g) = client {
                last_game_diag = Instant::now();
                dlog_game_diag(&overlay, g);
            }
        }

        // --- 1. Make sure we have a live window to position over ---
        // The in-game window ALWAYS takes priority over the client: if League is in a game but
        // we're still tracking a client window, switch to the game — even when that client window
        // is still valid. On multi-monitor / "don't minimize client during game" setups the client
        // window stays visible the whole game, so the old behavior (only look for the game once the
        // client handle became invalid) left the overlay glued to the background client and it never
        // appeared in-game.
        let valid = client
            .map(|h| unsafe { IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() })
            .unwrap_or(false);
        let want_game = !game_pids.is_empty() && context != "game";
        if (!valid || want_game) && last_rescan.elapsed() > Duration::from_millis(1000) {
            last_rescan = Instant::now();
            if let Some(h) = find_window_for_pids(&game_pids) {
                // Game window found — dock to it (priority over any client window).
                if !valid || context != "game" {
                    client = Some(h);
                    context = "game";
                    target_pids = game_pids.clone();
                    dlog(&format!("[overlay] found GAME window {:?} (pids={:?})", h.0, game_pids));
                    dlog_elevation(&game_pids);
                    // Force League off Independent Flip so this always-on-top overlay actually
                    // composites over it (no-op after the first successful run). Takes effect on
                    // the game's next launch, so it's a one-time fix that sticks.
                    crate::fsopt::ensure_disabled();
                    crate::fsopt::ensure_swap_upgrade_disabled();
                }
            } else if !valid {
                // No game window yet and our client handle is gone — (re)acquire the client window.
                // (Never null a still-valid client just because the game has no window yet.)
                client = None;
                if let Some(h) = find_window_for_pids(&client_pids) {
                    client = Some(h);
                    context = "client";
                    target_pids = client_pids.clone();
                    dlog(&format!("[overlay] found client window {:?} (pids={:?})", h.0, client_pids));
                }
            }
        }

        let Some(chwnd) = client else {
            set_game_shown(false);
            if breaker_at.take().is_some() {
                crate::flipbreak::hide();
            }
            if shown {
                let _ = overlay.hide();
                shown = false;
                let _ = app.emit("overlay-target", json!({ "present": false }));
            }
            continue;
        };

        // --- 2. Client geometry + foreground ---
        let mut r = RECT::default();
        if unsafe { GetWindowRect(chwnd, &mut r) }.is_err() {
            client = None;
            continue;
        }
        let (cl, ct, cw, ch) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
        if cw < 200 || ch < 200 {
            // minimized / collapsed
            set_game_shown(false);
            if breaker_at.take().is_some() {
                crate::flipbreak::hide();
            }
            if shown {
                let _ = overlay.hide();
                shown = false;
                let _ = app.emit("overlay-target", json!({ "present": false }));
            }
            continue;
        }

        // "Active" = the focused window belongs to the League client (ANY of its processes — the
        // LeagueClientUx frame and its CEF render windows all share the PID set) or to us.
        // Matching by PID rather than the single tracked handle is what lets the overlay reappear
        // every time you tab back into the client, even when the focused window isn't the exact
        // top-level handle we latched onto for positioning.
        let fgw = unsafe { GetForegroundWindow() };
        let fg_pid = unsafe {
            let mut p = 0u32;
            GetWindowThreadProcessId(fgw, Some(&mut p));
            p
        };
        // Honor the per-context overlay toggles: the client overlay and the in-game overlay can be
        // turned off independently in settings.
        let context_enabled = if context == "game" {
            crate::settings::overlay_in_game()
        } else {
            crate::settings::overlay_on_client()
        };
        let active = context_enabled
            && ((fg_pid != 0 && target_pids.contains(&fg_pid))
                || self_hwnds.contains(&(fgw.0 as isize))
                // The flip-breaker pixel is ours too: it grabbing the foreground (seen on its
                // first show) must not read as "the game lost focus" and hide the overlay.
                // (Guard against 0 == 0 when the breaker doesn't exist and fgw is null.)
                || (!fgw.0.is_null() && (fgw.0 as isize) == crate::flipbreak::hwnd_isize()));

        // Work area (screen minus taskbar) of the monitor the client sits on, so the page can
        // keep its modules on-screen.
        let work = monitor_work_area(chwnd).unwrap_or(r);

        let scale = overlay.scale_factor().unwrap_or(1.0);
        // In-game the overlay covers the game window exactly (chips anchor to card rects in
        // client px); the client overlay keeps margins for the logo + right rail.
        let (lm, tm, rm, bm) = if context == "game" {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            (M_LEFT, M_TOP, M_RIGHT, M_BOTTOM)
        };
        let (ml, mt) = ((lm * scale) as i32, (tm * scale) as i32);
        let (mr, mb) = ((rm * scale) as i32, (bm * scale) as i32);
        let ox = cl - ml;
        let oy = ct - mt;
        let ow = cw + ml + mr;
        let oh = ch + mt + mb;

        // --- 3. Position + visibility ---
        let geom = (ox, oy, ow, oh);
        if last_geom != Some(geom) {
            let _ = overlay.set_position(PhysicalPosition::new(ox, oy));
            let _ = overlay.set_size(PhysicalSize::new(ow.max(1) as u32, oh.max(1) as u32));
            last_geom = Some(geom);
        }

        if active {
            // Re-show if we think it's shown but the OS actually hid it, and re-assert topmost
            // so a focus / Z-order shuffle can never bury it behind the client. The client
            // window can itself be topmost; when it gets raised on focus it lands above us, so
            // we re-assert the moment the foreground window changes (e.g. tabbing back into the
            // client) rather than waiting on the periodic safety-net tick.
            let os_visible = overlay
                .hwnd()
                .map(|h| unsafe { IsWindowVisible(h).as_bool() })
                .unwrap_or(false);
            let fg_changed = (fgw.0 as isize) != last_fgw;
            if !shown || !os_visible {
                let _ = overlay.show();
                let _ = overlay.set_always_on_top(true);
                // Re-assert NOACTIVATE/TOOLWINDOW: WebView2/Tauri can clobber the ex-style bits we
                // set at creation (seen in the wild: exstyle without them → a card click steals
                // focus from the game and the overlay hides itself).
                set_overlay_exstyle(&overlay);
                if shown {
                    dlog("[overlay] re-shown (OS had hidden it)");
                } else {
                    dlog(&format!("[overlay] shown over client {cw}x{ch} @ ({cl},{ct})"));
                }
                shown = true;
            } else if fg_changed || tick.is_multiple_of(16) {
                let _ = overlay.set_always_on_top(true);
            }
        } else if shown {
            let _ = overlay.hide();
            shown = false;
            // Log WHO took the foreground — tells "user tabbed away" apart from "some window
            // (ours? an overlay app's?) stole focus from the game".
            let fg_desc = unsafe {
                use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
                let mut cls = [0u16; 64];
                let n = GetClassNameW(fgw, &mut cls).max(0) as usize;
                format!("fg_class={:?} fg_pid={fg_pid}", String::from_utf16_lossy(&cls[..n]))
            };
            dlog(&format!("[overlay] hidden (client not active; {fg_desc})"));
        }
        last_fgw = fgw.0 as isize;
        // Let the auto-scan loop know the in-game overlay is up (only in game context).
        set_game_shown(shown && context == "game");

        // Flip breaker: while the in-game overlay is up, park a 1px non-layered window on the
        // game's bottom-left corner so DWM keeps the game composited (layered windows like our
        // overlay are ignored by the occlusion test that decides independent flip — see
        // flipbreak.rs). Hidden the moment the overlay isn't over a game.
        if shown && context == "game" {
            let pos = (cl, ct + ch - 1);
            if breaker_at != Some(pos) {
                crate::flipbreak::show_at(pos.0, pos.1);
                if breaker_at.is_none() {
                    dlog(&format!("[flipbreak] shown at ({},{})", pos.0, pos.1));
                }
                breaker_at = Some(pos);
            }
        } else if breaker_at.take().is_some() {
            crate::flipbreak::hide();
            dlog("[flipbreak] hidden");
        }

        // Tell the page where the client sits inside the overlay (logical px).
        if tick.is_multiple_of(4) || last_geom == Some(geom) {
            let _ = app.emit(
                "overlay-target",
                json!({
                    "present": true,
                    "active": active,
                    "context": context,
                    "marginLeft": lm,
                    "marginTop": tm,
                    "clientW": cw as f64 / scale,
                    "clientH": ch as f64 / scale,
                    "overlayW": ow as f64 / scale,
                    "overlayH": oh as f64 / scale,
                    // monitor work area, in overlay-local CSS px (origin = overlay top-left)
                    "monLeft": (work.left - ox) as f64 / scale,
                    "monTop": (work.top - oy) as f64 / scale,
                    "monRight": (work.right - ox) as f64 / scale,
                    "monBottom": (work.bottom - oy) as f64 / scale,
                }),
            );
        }

        if !shown {
            continue;
        }

        interact_tick(&app, &overlay, context, ox, oy, scale, &mut last_tab, &mut ignoring);
    }
}

/// Shared per-tick interaction: emit Tab-hold / scan-request hotkey events, then toggle
/// click-through based on whether the cursor is over one of the page's reported card rects.
/// `ox/oy` are the overlay's screen origin (physical px); `scale` its DPI factor.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn interact_tick(
    app: &AppHandle,
    overlay: &tauri::WebviewWindow,
    context: &str,
    ox: i32,
    oy: i32,
    scale: f64,
    last_tab: &mut bool,
    ignoring: &mut bool,
) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    // --- In-game hotkeys (observe-only): Tab=hold-to-interact, F8=scan ---
    let tab = crate::hotkeys::tab_down();
    if tab != *last_tab {
        let _ = app.emit("overlay-interact", json!({ "active": tab }));
        // Emit-side record (in game only — on the desktop Tab fires constantly). Pairs with the
        // page's "tab held=" receipt line: emit without receipt = event path dead, no emit at
        // all = the key poll/tracker never saw the press.
        if context == "game" {
            dlog(&format!("[hotkeys] tab held={tab} (emitted)"));
        }
        *last_tab = tab;
    }
    if context == "game" && crate::hotkeys::take_scan_request() {
        dlog("[hotkeys] F8 scan request (emitted)");
        let _ = app.emit("overlay-scan-request", json!({}));
    }

    // --- Click-through toggle from cursor position vs the page's card rects ---
    // In game the only interactive surface is the Tab-hold panel, so gate on OUR Tab state rather
    // than waiting for the page to clear its hit rects: releasing Tab makes the overlay click-through
    // on the very next poll (~16ms) instead of after the JS round-trip that re-reports rects — which
    // is what let the first post-Tab click land on the overlay instead of the game.
    let interactive_ctx = context != "game" || tab;
    // A few logical px of slop around each rect so a click that just barely catches an edge (or
    // lands a frame before the cursor poll catches up) still registers as "on a card" instead of
    // slipping through to the app underneath.
    const HIT_MARGIN: f64 = 5.0;
    let mut p = POINT::default();
    let inside = interactive_ctx
        && unsafe { GetCursorPos(&mut p) }.is_ok()
        && {
            let m = HIT_MARGIN * scale;
            let rects = hit_rects().lock().map(|g| g.clone()).unwrap_or_default();
            rects.iter().any(|[x, y, w, h]| {
                let rx = ox as f64 + x * scale - m;
                let ry = oy as f64 + y * scale - m;
                (p.x as f64) >= rx
                    && (p.x as f64) < rx + w * scale + 2.0 * m
                    && (p.y as f64) >= ry
                    && (p.y as f64) < ry + h * scale + 2.0 * m
            })
        };
    // interactive over a card, click-through everywhere else
    if inside == *ignoring {
        let _ = overlay.set_ignore_cursor_events(!inside);
        *ignoring = !inside;
    }
}

/// One-time environment dump: OS build, WebView2 runtime, and the graphics settings that decide
/// whether a topmost transparent window composites over a game (MPO override, Windows 11
/// "Optimizations for windowed games"). All of these vary per machine and are the usual suspects
/// when the overlay shows on one PC and not another.
#[cfg(windows)]
fn dlog_env() {
    let os = sysinfo::System::long_os_version().unwrap_or_else(|| "?".into());
    let build = sysinfo::System::kernel_version().unwrap_or_else(|| "?".into());
    let wv = tauri::webview_version().unwrap_or_else(|_| "?".into());
    dlog(&format!("[env] os={os} build={build} webview2={wv}"));
    for (what, key, val) in [
        ("MPO override", r"HKLM\SOFTWARE\Microsoft\Windows\Dwm", "OverlayTestMode"),
        (
            "windowed-game optimizations",
            r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences",
            "DirectXUserGlobalSettings",
        ),
    ] {
        let data = crate::fsopt::read_reg_value(key, val).unwrap_or_else(|| "<unset>".into());
        dlog(&format!("[env] {what}: {val} = {data}"));
    }
}

/// Log the command line our WebView2 BROWSER process actually got (delayed a few seconds — the
/// browser process spawns with the first webview). We ship Chromium flags via
/// WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS (CalculateNativeWinOcclusion off, no
/// occluded-window backgrounding); whether the runtime merged or dropped them can vary by
/// WebView2 version, so the freeze investigation must trust only what the process really has.
#[cfg(windows)]
fn dlog_webview_args_later() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ForEach-Object { $_.CommandLine }",
            ])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output();
        let Ok(out) = out else {
            dlog("[env] webview2 args: process query failed to launch");
            return;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        // Ours = command lines referencing our data dir; the browser process is the one
        // without a --type= switch (renderer/gpu/utility children all carry one).
        let mut found = false;
        for line in text.lines() {
            if !line.contains("gg.lantern.app") || line.contains("--type=") {
                continue;
            }
            found = true;
            dlog(&format!("[env] webview2 browser cmdline: {line}"));
            dlog(&format!(
                "[env] webview2 flags honored: occlusion-off={} no-backgrounding={}",
                line.contains("CalculateNativeWinOcclusion"),
                line.contains("disable-backgrounding-occluded-windows"),
            ));
        }
        if !found {
            dlog("[env] webview2 args: no browser process matched (query returned no gg.lantern.app line)");
        }
    });
}

/// Log whether the game process runs ELEVATED vs us. This is the UIPI trap: while an elevated
/// window has focus, Windows hides keyboard state from non-elevated processes — GetAsyncKeyState
/// sees nothing and WH_KEYBOARD_LL gets nothing — and window capture of it fails too. That is
/// exactly "overlay renders fine but Tab-hold and CV are dead", with everything else healthy.
#[cfg(windows)]
fn dlog_elevation(game_pids: &HashSet<u32>) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe fn elevated(proc: HANDLE) -> Option<bool> {
        let mut tok = HANDLE::default();
        unsafe { OpenProcessToken(proc, TOKEN_QUERY, &mut tok) }.ok()?;
        let mut info = TOKEN_ELEVATION::default();
        let mut n = 0u32;
        let r = unsafe {
            GetTokenInformation(
                tok,
                TokenElevation,
                Some(&mut info as *mut TOKEN_ELEVATION as *mut core::ffi::c_void),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut n,
            )
        };
        let _ = unsafe { CloseHandle(tok) };
        r.ok()?;
        Some(info.TokenIsElevated != 0)
    }

    unsafe {
        let me = elevated(GetCurrentProcess());
        let game = game_pids.iter().find_map(|&pid| {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let e = elevated(h);
            let _ = CloseHandle(h);
            e.map(|e| (pid, e))
        });
        match (me, game) {
            (Some(m), Some((pid, g))) => {
                dlog(&format!("[env] elevation: lantern={m} game={g} (game pid {pid})"));
                if g && !m {
                    dlog("[env] elevation MISMATCH — game is admin, we are not: Windows blocks our key-state reads and window capture while the game has focus (Tab-hold + CV dead). Fix: don't run League/Riot Client as administrator, or run LanternGG elevated.");
                }
            }
            _ => dlog("[env] elevation: query failed"),
        }
    }
}

/// In-game diagnostic: log the overlay and game windows' rects, ex-styles, visibility and DWM
/// cloak state, plus which of the two is higher in the z-order (and what big visible windows sit
/// above the higher one). "overlay ABOVE game but invisible on screen" = composition bypass
/// (independent flip / MPO); "game ABOVE overlay" = z-order fight we can fix by raising harder.
#[cfg(windows)]
fn dlog_game_diag(overlay: &tauri::WebviewWindow, game: windows::Win32::Foundation::HWND) {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
        IsWindowVisible, GWL_EXSTYLE, WS_EX_TOPMOST,
    };

    let Ok(oh) = overlay.hwnd() else { return };

    unsafe fn describe(h: HWND) -> String {
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let mut cls = [0u16; 64];
        let n = GetClassNameW(h, &mut cls).max(0) as usize;
        format!(
            "class={:?} rect=({},{} {}x{}) exstyle={ex:#x} topmost={} visible={} cloaked={cloaked}",
            String::from_utf16_lossy(&cls[..n]),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            ex & WS_EX_TOPMOST.0 as isize != 0,
            IsWindowVisible(h).as_bool(),
        )
    }
    unsafe {
        dlog(&format!("[diag] overlay {}", describe(oh)));
        dlog(&format!("[diag] game    {}", describe(game)));
    }

    // EnumWindows walks top-level windows in z-order (topmost band first): whichever of the two
    // windows we meet first is the higher one; big visible windows met before that point sit
    // above it.
    struct Z {
        overlay: isize,
        game: isize,
        verdict: &'static str,
        above: Vec<String>,
    }
    unsafe extern "system" fn zcb(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let z = &mut *(lparam.0 as *mut Z);
        let h = hwnd.0 as isize;
        if h == z.overlay {
            z.verdict = "overlay ABOVE game (z-order OK — if still invisible it's a composition bypass)";
            return false.into();
        }
        if h == z.game {
            z.verdict = "game ABOVE overlay (z-order problem)";
            return false.into();
        }
        if IsWindowVisible(hwnd).as_bool() && z.above.len() < 12 {
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_ok() && r.right - r.left > 200 && r.bottom - r.top > 200 {
                let mut cls = [0u16; 64];
                let n = GetClassNameW(hwnd, &mut cls).max(0) as usize;
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                z.above.push(format!("{}#{}", String::from_utf16_lossy(&cls[..n]), pid));
            }
        }
        true.into()
    }
    let mut z = Z {
        overlay: oh.0 as isize,
        game: game.0 as isize,
        verdict: "neither window seen",
        above: Vec::new(),
    };
    unsafe {
        // Returns Err when the callback stops the walk early — that's the normal "found it" path.
        let _ = EnumWindows(Some(zcb), LPARAM(&mut z as *mut Z as isize));
    }
    dlog(&format!(
        "[diag] z-order: {}; large visible windows above it: [{}]",
        z.verdict,
        z.above.join(", ")
    ));
}

/// Work area (screen minus taskbar) of the monitor that `hwnd` is on.
#[cfg(windows)]
fn monitor_work_area(hwnd: windows::Win32::Foundation::HWND) -> Option<windows::Win32::Foundation::RECT> {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            Some(mi.rcWork)
        } else {
            None
        }
    }
}

/// Full bounds (physical px) of the primary monitor — used by debug full-screen mode.
#[cfg(windows)]
fn primary_monitor_rect() -> Option<windows::Win32::Foundation::RECT> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    };
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            Some(mi.rcMonitor)
        } else {
            None
        }
    }
}

/// PIDs of running processes whose name contains any of `names`.
#[cfg(windows)]
pub(crate) fn pids_for(names: &[&str]) -> HashSet<u32> {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let mut out = HashSet::new();
    for proc in sys.processes().values() {
        let n = proc.name().to_string_lossy();
        if names.iter().any(|want| n.contains(want)) {
            out.insert(proc.pid().as_u32());
        }
    }
    out
}

/// First visible, reasonably-sized top-level window owned by one of `pids`.
#[cfg(windows)]
pub(crate) fn find_window_for_pids(pids: &HashSet<u32>) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Ctx {
        pids: *const HashSet<u32>,
        found: isize,
        best_area: i64,
    }
    if pids.is_empty() {
        return None;
    }
    let mut ctx = Ctx { pids, found: 0, best_area: 0 };

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() {
            return true.into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if (*ctx.pids).contains(&pid) {
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_ok() {
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                // Keep the LARGEST qualifying window — the League client has several top-level
                // windows (CEF helpers, tooltips); the main client is the biggest, so picking by
                // area avoids latching onto a small secondary window.
                if w > 300 && h > 300 {
                    let area = w as i64 * h as i64;
                    if area > ctx.best_area {
                        ctx.best_area = area;
                        ctx.found = hwnd.0 as isize;
                    }
                }
            }
        }
        true.into() // keep enumerating to find the largest
    }

    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    if ctx.found != 0 {
        Some(HWND(ctx.found as *mut core::ffi::c_void))
    } else {
        None
    }
}
