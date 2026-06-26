//! Observe-only global keyboard watch for the in-game overlay.
//!
//! A low-level keyboard hook (`WH_KEYBOARD_LL`) on a dedicated message-pump thread. It NEVER
//! consumes a key — it always calls the next hook — so the game still gets Tab (scoreboard) and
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
const VK_SCAN: u32 = 0x77; // F8 — one-shot augment scan

static TAB_DOWN: AtomicBool = AtomicBool::new(false);
static SCAN_REQ: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

/// Is Tab currently held? (hold-to-interact)
pub fn tab_down() -> bool {
    TAB_DOWN.load(Ordering::Relaxed)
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
    std::thread::spawn(|| unsafe { run() });
}

unsafe fn run() {
    // LPARAM/LRESULT/WPARAM are used by `proc`'s signature.
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL,
    };

    unsafe extern "system" fn proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, HC_ACTION, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
            WM_SYSKEYUP,
        };
        if code == HC_ACTION as i32 {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let vk = kb.vkCode;
            let msg = wparam.0 as u32;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if vk == VK_TAB {
                if down {
                    TAB_DOWN.store(true, Ordering::Relaxed);
                } else if up {
                    TAB_DOWN.store(false, Ordering::Relaxed);
                }
            } else if vk == VK_SCAN && down {
                SCAN_REQ.store(true, Ordering::Relaxed);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), None, 0) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[hotkeys] failed to install keyboard hook: {e}");
            STARTED.store(false, Ordering::Relaxed);
            return;
        }
    };
    println!("[hotkeys] keyboard watch active (Tab=interact, F8=scan)");

    // LL hooks require the installing thread to pump messages.
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    let _ = UnhookWindowsHookEx(hook);
}
