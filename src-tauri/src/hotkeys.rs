//! Observe-only global keyboard watch for the in-game overlay.
//!
//! A low-level keyboard hook (`WH_KEYBOARD_LL`) on a dedicated message-pump thread. It NEVER
//! consumes a key - it always calls the next hook - so the game still gets Tab (scoreboard) and
//! everything else. It only mirrors two bits of state the overlay polls:
//!   - TAB held  → modules become click-through-interactive ("hold Tab to click")
//!   - scan key (F8) pressed → request a one-shot augment scan
//!
//! Keeping it observe-only is the whole point: a consuming hotkey on Tab would break the
//! scoreboard, and a consuming global shortcut is exactly the kind of input interference that
//! gets overlays flagged. The overlay's interactivity is still gated by hit-rects (see
//! overlay.rs), so this only decides *when* those rects are reported.
//!
//! (The module is `#[cfg(windows)]`-gated where it's declared in lib.rs.)

use std::sync::atomic::{AtomicBool, Ordering};

// VK codes (avoid pulling the KeyboardAndMouse feature for two constants).
const VK_TAB: u32 = 0x09;
const VK_SCAN: u32 = 0x77; // F8 - one-shot augment scan

static SCAN_REQ: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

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
        GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL,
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

    let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), None, 0) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!(target: "hotkeys", error = %e, "failed to install keyboard hook - Tab-hold and F8 are dead this run");
            STARTED.store(false, Ordering::Relaxed);
            return;
        }
    };
    tracing::info!(target: "hotkeys", "keyboard watch active (Tab=interact, F8=scan)");

    // LL hooks require the installing thread to pump messages.
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    let _ = UnhookWindowsHookEx(hook);
}
