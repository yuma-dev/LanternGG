//! GPU screen capture via Windows.Graphics.Capture (WGC) of the primary monitor.
//!
//! Frames are composited on the GPU and stay GPU-resident; we pull one to the CPU only when the
//! scanner asks (pull-throttled), so we don't copy every refresh. This replaces the GDI BitBlt
//! for debug full-screen scans - it's also robust where BitBlt returns black (hardware-
//! accelerated / fullscreen games). The CV still runs on the CPU buffer in this phase; a later
//! phase moves the column-profile reduction to a D3D11 compute shader.
//!
//! Phase 1 captures the **primary monitor** (matches debug full-screen mode, where the overlay
//! covers the whole monitor). In-game window-scoped capture stays on GDI for now.

#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

#[derive(Default)]
struct Shared {
    want: AtomicBool,                                // consumer requests a fresh frame
    ready: AtomicBool,                               // handler delivered the requested frame
    latest: Mutex<Option<(i32, i32, Vec<u8>)>>,      // (w, h, BGRA8)
}

fn shared() -> &'static Arc<Shared> {
    static S: OnceLock<Arc<Shared>> = OnceLock::new();
    S.get_or_init(|| Arc::new(Shared::default()))
}

type HandlerError = Box<dyn std::error::Error + Send + Sync>;
type Ctl = CaptureControl<Handler, HandlerError>;

/// Live capture session (None when stopped). Tied to debug mode so we're not capturing - or
/// holding GPU/D3D resources at process exit - when it isn't needed.
fn control() -> &'static Mutex<Option<Ctl>> {
    static C: OnceLock<Mutex<Option<Ctl>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

struct Handler {
    shared: Arc<Shared>,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Arc<Shared>;
    type Error = HandlerError;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self { shared: ctx.flags })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _ctl: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        // Only pay the GPU→CPU copy when a scan actually asked for a frame.
        if self.shared.want.swap(false, Ordering::Relaxed) {
            let (w, h) = (frame.width() as i32, frame.height() as i32);
            let fb = frame.buffer()?;
            let mut work: Vec<u8> = Vec::new();
            let bytes = fb.as_nopadding_buffer(&mut work); // tightly-packed BGRA (stride removed)
            if let Ok(mut g) = self.shared.latest.lock() {
                *g = Some((w, h, bytes.to_vec()));
            }
            self.shared.ready.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Start primary-monitor capture (idempotent - no-op if already running). Free-threaded so it
/// doesn't block; the returned control lets us stop it cleanly when debug mode turns off.
pub fn start() {
    let mut guard = match control().lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    if guard.as_ref().is_some_and(|c| !c.is_finished()) {
        return; // already running
    }
    *guard = None; // drop any finished session

    let flags = shared().clone();
    let monitor = match Monitor::primary() {
        Ok(m) => m,
        Err(e) => {
            tracing::error!(target: "capture", error = %e, "wgc: no primary monitor");
            return;
        }
    };
    let settings = Settings::new(
        monitor,
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        flags,
    );
    match Handler::start_free_threaded(settings) {
        Ok(ctl) => {
            tracing::info!(target: "capture", "wgc: primary-monitor capture started");
            *guard = Some(ctl);
        }
        Err(e) => tracing::error!(target: "capture", error = %e, "wgc: capture failed to start"),
    }
}

/// Stop capture and release GPU resources (called when debug mode turns off / on shutdown).
pub fn stop() {
    if let Ok(mut guard) = control().lock() {
        if let Some(ctl) = guard.take() {
            let _ = ctl.stop();
            tracing::info!(target: "capture", "wgc: primary-monitor capture stopped");
        }
    }
}

/// Request and return the latest captured frame as (w, h, BGRA8). Returns None if WGC hasn't
/// produced a frame yet (caller should fall back to GDI).
pub fn latest_frame() -> Option<(i32, i32, Vec<u8>)> {
    let s = shared();
    s.want.store(true, Ordering::Relaxed);
    // Wait briefly for the handler to deliver a fresh frame (~display refresh).
    for _ in 0..12 {
        if s.ready.swap(false, Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    s.latest.lock().ok().and_then(|g| g.clone())
}
