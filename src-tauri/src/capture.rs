//! Window pixel capture for the augment scanner (Windows, GDI BitBlt).
//!
//! Returns the target window's client area as a tightly-packed, top-down BGRA8 buffer - the
//! input `augment_cv::Frame` (Order::Bgra) + `augment_ocr` expect.
//!
//! CAVEAT: GDI BitBlt captures DWM-composited / windowed content fine, but can return black
//! for some hardware-accelerated game surfaces. League in **borderless** usually composites and
//! captures via GDI; if a live test shows black frames, switch this to Windows.Graphics.Capture
//! (WGC) - same output buffer, different acquisition. Tracked in docs/ingame-overlay-plan.md.
//!
//! (The module is `#[cfg(windows)]`-gated where it's declared in lib.rs.)

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
    SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT};

/// Capture `hwnd`'s client area to (width, height, BGRA8 top-down buffer).
///
/// Tries `PrintWindow(PW_RENDERFULLCONTENT)` first - it asks the window to redraw itself and
/// captures DWM-composited / many hardware-accelerated surfaces that plain `BitBlt` misses -
/// then falls back to `BitBlt`. If both come back essentially black it's almost certainly
/// exclusive fullscreen or a GPU surface GDI can't see; the caller gets a clear error so the UI
/// can tell the user to use Borderless (or we move this to Windows.Graphics.Capture).
pub fn capture_window_bgra(hwnd: HWND) -> Result<(i32, i32, Vec<u8>), String> {
    unsafe {
        let mut rc = RECT::default();
        GetClientRect(hwnd, &mut rc).map_err(|e| e.to_string())?;
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w <= 0 || h <= 0 {
            return Err("capture: empty client rect".into());
        }

        let hdc = GetDC(Some(hwnd));
        if hdc.is_invalid() {
            return Err("capture: GetDC failed".into());
        }
        let mem = CreateCompatibleDC(Some(hdc));
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old = SelectObject(mem, HGDIOBJ(bmp.0));

        // Attempt 1: PrintWindow (full content). Returns nonzero on success.
        let mut ok = PrintWindow(hwnd, mem, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        let mut buf = read_dib(mem, bmp, w, h);
        // Attempt 2: BitBlt fallback if PrintWindow failed or produced a black frame.
        if !ok || buf.as_ref().is_none_or(|b| is_mostly_black(b)) {
            ok = BitBlt(mem, 0, 0, w, h, Some(hdc), 0, 0, SRCCOPY).is_ok();
            buf = read_dib(mem, bmp, w, h);
        }

        // cleanup
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        ReleaseDC(Some(hwnd), hdc);

        let buf = buf.ok_or("capture: GetDIBits failed")?;
        if !ok {
            return Err("capture: PrintWindow and BitBlt both failed".into());
        }
        if is_mostly_black(&buf) {
            return Err(
                "capture: frame is black - GDI can't read this surface. Set League to Borderless \
                 (not exclusive fullscreen); otherwise this needs Windows.Graphics.Capture."
                    .into(),
            );
        }
        Ok((w, h, buf))
    }
}

/// Copy the current contents of `bmp` (selected into `mem`) into a top-down BGRA8 buffer.
unsafe fn read_dib(mem: HDC, bmp: windows::Win32::Graphics::Gdi::HBITMAP, w: i32, h: i32) -> Option<Vec<u8>> {
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // negative => top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let scan = GetDIBits(
        mem,
        bmp,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut _),
        &mut bi,
        DIB_RGB_COLORS,
    );
    if scan == 0 {
        None
    } else {
        Some(buf)
    }
}

/// True if (almost) every sampled pixel is near-black - i.e. the capture didn't see the surface.
fn is_mostly_black(buf: &[u8]) -> bool {
    if buf.len() < 4 {
        return true;
    }
    let px = buf.len() / 4;
    let step = (px / 4096).max(1); // sample up to ~4k pixels
    let mut lit = 0usize;
    let mut seen = 0usize;
    let mut i = 0;
    while i < px {
        let o = i * 4;
        if buf[o] as u16 + buf[o + 1] as u16 + buf[o + 2] as u16 > 24 {
            lit += 1;
        }
        seen += 1;
        i += step;
    }
    seen == 0 || (lit as f64 / seen as f64) < 0.002
}

/// Capture the **primary monitor** to (width, height, BGRA8 top-down buffer) via the screen DC.
/// Used by debug full-screen mode: it grabs whatever is on screen (e.g. an Arena VOD played
/// fullscreen), so the detection + chip UI can be exercised without a live game.
pub fn capture_primary_monitor_bgra() -> Result<(i32, i32, Vec<u8>), String> {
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
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return Err("capture: GetMonitorInfo failed".into());
        }
        let r = mi.rcMonitor;
        let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return Err("capture: bad monitor rect".into());
        }

        let screen = GetDC(None); // whole-screen DC
        if screen.is_invalid() {
            return Err("capture: GetDC(screen) failed".into());
        }
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        let blit = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
        let buf = read_dib(mem, bmp, w, h);

        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);

        if blit.is_err() {
            return Err("capture: screen BitBlt failed".into());
        }
        // Don't hard-fail on a dark frame here - a paused/blank VOD is legitimately dark and
        // detect_screen will just find no cards.
        buf.ok_or_else(|| "capture: GetDIBits failed".into()).map(|b| (w, h, b))
    }
}

/// Find the running game window (`League of Legends.exe`), if any.
pub fn find_game_window() -> Option<HWND> {
    let pids = crate::overlay::pids_for(&["League of Legends"]);
    crate::overlay::find_window_for_pids(&pids)
}
