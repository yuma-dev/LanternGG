//! "Flip breaker": a 1x1-pixel, NON-layered, topmost window parked over a corner of the game
//! window while the in-game overlay is shown.
//!
//! Why it exists: on some machines (seen on Windows 11 26200 + NVIDIA) the game is promoted to
//! "Hardware: Independent Flip" - its frames scan out straight to the display and DWM never
//! composites the desktop over that region, so our transparent always-on-top overlay is invisible
//! no matter how correct its z-order is. PresentMon showed DWM demoting the game to
//! "Composed: Flip" for a few frames when our overlay appears, then re-promoting it: layered
//! windows (WS_EX_LAYERED - which Tauri's transparent + click-through overlay must be) are
//! deliberately ignored by DWM's occlusion test. A plain, non-layered window is NOT ignored:
//! while one overlaps the game's swapchain, the game stays composed and the overlay composites.
//!
//! So: one black pixel, WS_POPUP, topmost, no-activate, tool-window, hit-test transparent. Shown
//! only while the game-context overlay is up; hidden (not destroyed) otherwise. It lives on its
//! own thread with a message pump; the tracker thread controls it via ShowWindow/SetWindowPos,
//! which are safe cross-thread.

#![cfg(windows)]

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Once, OnceLock};

static HWND_VAL: AtomicIsize = AtomicIsize::new(0);
static INIT: Once = Once::new();

fn hwnd() -> Option<windows::Win32::Foundation::HWND> {
    let v = HWND_VAL.load(Ordering::Relaxed);
    (v != 0).then(|| windows::Win32::Foundation::HWND(v as *mut core::ffi::c_void))
}

/// Raw breaker hwnd value (0 = not created). The tracker uses this to treat the breaker as one
/// of our own windows in its foreground test - the breaker becoming the foreground window must
/// never count as "the game lost focus" (seen in the wild on first show).
pub fn hwnd_isize() -> isize {
    HWND_VAL.load(Ordering::Relaxed)
}

/// Debug-mode breaker size in physical px: a square big enough to SEE, to verify a non-layered
/// window reaches the screen over the game at all. Default 200x200; overridable via the
/// LANTERNGG_FLIPBREAK env var ("N" or "WxH") without a rebuild. The normal in-game breaker is
/// always 1x1 - this size is used only by debug full-screen mode.
fn debug_size() -> (i32, i32) {
    static SIZE: OnceLock<(i32, i32)> = OnceLock::new();
    *SIZE.get_or_init(|| {
        let Ok(v) = std::env::var("LANTERNGG_FLIPBREAK") else {
            return (200, 200);
        };
        let v = v.trim();
        let parsed = match v.split_once(['x', 'X']) {
            Some((w, h)) => w.trim().parse().ok().zip(h.trim().parse().ok()),
            None => v.parse().ok().map(|n: i32| (n, n)),
        };
        let (w, h) = parsed.unwrap_or((200, 200));
        (w.clamp(1, 4096), h.clamp(1, 4096))
    })
}

/// Show the normal (invisible) 1x1 breaker at physical screen position (x, y) - call with the
/// game window's bottom-left corner. Creates the window (once) on first use. No-op if creation
/// failed.
pub fn show_at(x: i32, y: i32) {
    place(x, y, 1, 1);
}

/// Debug-mode variant: a VISIBLE black square (see `debug_size`) extending up-right from (x, y).
/// Lets an affected machine verify that a plain non-layered window reaches the screen over the
/// game while the debug overlay is up.
pub fn show_debug_at(x: i32, y: i32) {
    let (w, h) = debug_size();
    place(x, y - (h - 1), w, h);
}

fn place(x: i32, y: i32, w: i32, h: i32) {
    ensure_created();
    let Some(hwnd) = hwnd() else { return };
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

pub fn hide() {
    let Some(h) = hwnd() else { return };
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
    }
}

fn ensure_created() {
    INIT.call_once(|| {
        let (tx, rx) = std::sync::mpsc::channel::<isize>();
        let _ = std::thread::Builder::new()
            .name("lantern-flipbreak-pump".into())
            .spawn(move || pump_thread(tx));
        // Wait (briefly) for the window so the first show_at can position it. 0 on failure/timeout.
        let v = rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or(0);
        HWND_VAL.store(v, Ordering::Relaxed);
        if v == 0 {
            tracing::error!(target: "flipbreak", "window creation FAILED");
        } else {
            let (w, h) = debug_size();
            tracing::info!(target: "flipbreak", w, h, "created (debug size)");
        }
    });
}

unsafe extern "system" fn wndproc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    unsafe { windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn pump_thread(tx: std::sync::mpsc::Sender<isize>) {
    use windows::core::w;
    use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, CS_HREDRAW, CS_VREDRAW, MSG, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("LanternFlipBreaker");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&wc);
        // Deliberately NOT WS_EX_LAYERED and NOT WS_EX_TRANSPARENT - being a plain window is the
        // entire point: both of those are exactly the "overlay-ish" categories DWM's occlusion
        // test exempts when deciding independent-flip eligibility. The cost is that the pixel
        // eats a click; at 1x1 on the game's bottom-left corner that's negligible.
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class,
            w!(""),
            WS_POPUP,
            -10000,
            -10000,
            1,
            1,
            None,
            None,
            Some(hinst.into()),
            None,
        );
        let hwnd_val = hwnd.map(|h| h.0 as isize).unwrap_or(0);
        let _ = tx.send(hwnd_val);
        if hwnd_val == 0 {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
