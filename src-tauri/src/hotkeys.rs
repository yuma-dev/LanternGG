//! Observe-only global input watch for the in-game overlay.
//!
//! Low-level keyboard and mouse hooks (`WH_KEYBOARD_LL` / `WH_MOUSE_LL`) on a dedicated
//! message-pump thread. Neither hook ever CONSUMES an event - both always call the next hook -
//! so the game still gets Tab (scoreboard), right-click, and everything else. They only mirror
//! state the overlay polls:
//!   - TAB held  → modules become click-through-interactive ("hold Tab to click")
//!   - scan key (F8) pressed → request a one-shot augment scan
//!   - right mouse button held → the overlay is forced click-through for the duration
//!
//! That last one is why the mouse hook exists. Left-click is how you use a card, but a
//! right-click over one was landing on the WebView2: it opened the webview's default context
//! menu ("Print", "Save as", ...) on top of the game and ate the click the game wanted, since
//! right-click is move/attack. A low-level hook runs BEFORE the event is routed to a window, so
//! clearing the overlay's hit-testing from inside it makes the very click that triggered it fall
//! through to the game. Polling the button from the 16ms tracker would always be one click late.
//!
//! Keeping it observe-only is the whole point: a consuming hotkey on Tab would break the
//! scoreboard, and a consuming global shortcut is exactly the kind of input interference that
//! gets overlays flagged. The overlay's interactivity is still gated by hit-rects (see
//! overlay.rs), so this only decides *when* those rects are reported.
//!
//! (The module is `#[cfg(windows)]`-gated where it's declared in lib.rs.)

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

// VK codes (avoid pulling the KeyboardAndMouse feature for two constants).
const VK_TAB: u32 = 0x09;
const VK_SCAN: u32 = 0x77; // F8 - one-shot augment scan

static SCAN_REQ: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
static RMB_DOWN: AtomicBool = AtomicBool::new(false);
/// Set when the mouse hook has forced the overlay click-through, so the tracker knows tao's
/// cached window flags no longer match the real ex-style and must be re-synced.
static FORCED: AtomicBool = AtomicBool::new(false);
/// The overlay window handle, so the mouse hook can drop its hit-testing without a round trip
/// through Tauri (the hook runs on its own thread and must return in microseconds). 0 = unknown.
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
/// Hook thread id (for PostThreadMessage) and whether the mouse hook should currently be installed.
static HOOK_TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static MOUSE_WANTED: AtomicBool = AtomicBool::new(true);
/// WM_APP + 1: (re)evaluate MOUSE_WANTED and install/remove the mouse hook on the hook thread.
const MSG_MOUSE_HOOK: u32 = 0x8000 + 1;

/// Install the low-level mouse hook only while the overlay can actually take a click (client
/// overlay, or Tab held in game). PERF: a WH_MOUSE_LL hook makes Windows route EVERY mouse event
/// (at the mouse's full polling rate) through this process's hook thread before the game sees it -
/// ~5% of a core plus a cross-process hop per event, for the entire match, while the in-game
/// overlay is click-through and the hook has nothing to do. Edge-triggered; cheap to call per tick.
pub fn set_mouse_hook_wanted(want: bool) {
    if MOUSE_WANTED.swap(want, Ordering::Relaxed) == want {
        return;
    }
    let tid = HOOK_TID.load(Ordering::Relaxed);
    if tid != 0 {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
        unsafe {
            let _ = PostThreadMessageW(tid, MSG_MOUSE_HOOK, WPARAM(0), LPARAM(0));
        }
    }
    if !want {
        RMB_DOWN.store(false, Ordering::Relaxed); // no hook = no RMB-up edge; don't leave it stuck
    }
}

/// Is Tab currently physically held? Polls the real-time key state rather than tracking
/// key-down/up edges - a low-level hook can miss the key-up when a click changes focus, which
/// would leave an edge-tracked flag stuck "held" (the overlay then never hides).
pub fn tab_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe { (GetAsyncKeyState(VK_TAB as i32) as u16 & 0x8000) != 0 }
}

/// Consume a pending scan request (true once per F8 press).
pub fn take_scan_request() -> bool {
    SCAN_REQ.swap(false, Ordering::Relaxed)
}

/// Is the right mouse button currently held? The overlay stays click-through while it is, so a
/// right-drag (camera pan, attack-move) can't snag on a card part-way through either.
pub fn rmb_down() -> bool {
    RMB_DOWN.load(Ordering::Relaxed)
}

/// True once after a right-click forced the overlay click-through and the button has since been
/// released. tao caches the window flags it thinks a window has and skips a "no change" toggle
/// entirely, so without this re-sync the overlay would stay click-through for good after the
/// first right-click over a card.
pub fn take_forced_click_through() -> bool {
    if RMB_DOWN.load(Ordering::Relaxed) {
        return false; // still held; leave it forced
    }
    FORCED.swap(false, Ordering::Relaxed)
}

/// Tell the mouse hook which window to make click-through on right-click.
pub fn set_overlay_hwnd(hwnd: isize) {
    OVERLAY_HWND.store(hwnd, Ordering::Relaxed);
}

/// Set WS_EX_TRANSPARENT on the overlay right now, from whatever thread we are on. It is the
/// same bit Tauri's `set_ignore_cursor_events(true)` sets; the tracker reads the real ex-style
/// back each tick rather than trusting a cached flag, so it notices this and restores
/// interactivity once the button is released.
fn force_click_through() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TRANSPARENT,
    };
    let raw = OVERLAY_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex & (WS_EX_TRANSPARENT.0 as isize) == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_TRANSPARENT.0 as isize));
            FORCED.store(true, Ordering::Relaxed);
        }
    }
}

/// Install the hook on its own message-pump thread. Idempotent.
pub fn start() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("lantern-hotkeys".into())
        .spawn(|| unsafe { run() });
}

unsafe fn run() {
    // LPARAM/LRESULT/WPARAM are used by `proc`'s signature.
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL, WH_MOUSE_LL,
    };

    unsafe extern "system" fn proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, HC_ACTION, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_SYSKEYDOWN,
        };
        if code == HC_ACTION as i32 {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let msg = wparam.0 as u32;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            // Tab (hold-to-interact) is read via GetAsyncKeyState; the hook only watches the
            // F8 scan key. It never consumes a key, so the in-game scoreboard still gets Tab.
            if kb.vkCode == VK_SCAN && down {
                SCAN_REQ.store(true, Ordering::Relaxed);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    // Mouse: right-button state only. Down also drops the overlay's hit-testing immediately, so
    // the click it belongs to reaches the game instead of the webview underneath the cursor.
    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, HC_ACTION, WM_RBUTTONDOWN, WM_RBUTTONUP,
        };
        if code == HC_ACTION as i32 {
            match wparam.0 as u32 {
                WM_RBUTTONDOWN => {
                    RMB_DOWN.store(true, Ordering::Relaxed);
                    force_click_through();
                }
                WM_RBUTTONUP => RMB_DOWN.store(false, Ordering::Relaxed),
                _ => {}
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), None, 0) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!(target: "hotkeys", error = %e, "failed to install keyboard hook - Tab-hold and F8 are dead this run");
            STARTED.store(false, Ordering::Relaxed);
            return;
        }
    };
    // A failed mouse hook is not fatal: the overlay still works, right-click over a card just
    // goes back to hitting the webview. Say so rather than leaving it a silent mystery.
    let install_mouse = || match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) {
        Ok(h) => Some(h),
        Err(e) => {
            tracing::error!(target: "hotkeys", error = %e, "failed to install mouse hook - right-click will not pass through the overlay");
            None
        }
    };
    let mut mouse_hook = if MOUSE_WANTED.load(Ordering::Relaxed) { install_mouse() } else { None };
    HOOK_TID.store(windows::Win32::System::Threading::GetCurrentThreadId(), Ordering::Relaxed);
    tracing::info!(target: "hotkeys", "input watch active (Tab=interact, F8=scan, RMB=pass-through)");

    // LL hooks require the installing thread to pump messages. The tracker posts MSG_MOUSE_HOOK
    // when the mouse hook should come or go (hooks must be (un)installed on this thread).
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        if msg.hwnd.0.is_null() && msg.message == MSG_MOUSE_HOOK {
            let want = MOUSE_WANTED.load(Ordering::Relaxed);
            match (want, mouse_hook.is_some()) {
                (true, false) => {
                    mouse_hook = install_mouse();
                    tracing::debug!(target: "hotkeys", "mouse hook installed");
                }
                (false, true) => {
                    if let Some(h) = mouse_hook.take() {
                        let _ = UnhookWindowsHookEx(h);
                    }
                    tracing::debug!(target: "hotkeys", "mouse hook removed (overlay click-through)");
                }
                _ => {}
            }
        }
    }
    let _ = UnhookWindowsHookEx(hook);
    if let Some(h) = mouse_hook {
        let _ = UnhookWindowsHookEx(h);
    }
}
