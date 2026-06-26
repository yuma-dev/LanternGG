//! Window pixel capture for the augment scanner (Windows, GDI BitBlt).
//!
//! Returns the target window's client area as a tightly-packed, top-down BGRA8 buffer — the
//! input `augment_cv::Frame` (Order::Bgra) + `augment_ocr` expect.
//!
//! CAVEAT: GDI BitBlt captures DWM-composited / windowed content fine, but can return black
//! for some hardware-accelerated game surfaces. League in **borderless** usually composites and
//! captures via GDI; if a live test shows black frames, switch this to Windows.Graphics.Capture
//! (WGC) — same output buffer, different acquisition. Tracked in docs/ingame-overlay-plan.md.

#![cfg(windows)]

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

/// Capture `hwnd`'s client area to (width, height, BGRA8 top-down buffer).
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

        let blit = BitBlt(mem, 0, 0, w, h, Some(hdc), 0, 0, SRCCOPY);

        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // negative => top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0 as u32,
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

        // cleanup
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        ReleaseDC(Some(hwnd), hdc);

        if blit.is_err() || scan == 0 {
            return Err("capture: BitBlt/GetDIBits failed".into());
        }
        Ok((w, h, buf))
    }
}

/// Find the running game window (`League of Legends.exe`), if any.
pub fn find_game_window() -> Option<HWND> {
    let pids = crate::overlay::pids_for(&["League of Legends"]);
    crate::overlay::find_window_for_pids(&pids)
}
