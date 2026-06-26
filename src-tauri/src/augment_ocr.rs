//! WinRT OCR for the augment scanner.
//!
//! Calls `Windows.Media.Ocr.OcrEngine` — the *same* engine the validated test harness drives
//! from `ocr.ps1` (`Windows.Media.Ocr` via PowerShell), so Rust ↔ harness parity is real (see
//! `augment-cv-ocr-findings` memory). Builds a `SoftwareBitmap` directly from a BGRA8 buffer —
//! no temp PNG, no Tesseract bundle.

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// OCR a tightly-packed BGRA8 image. Returns the recognized text, whitespace-collapsed.
pub fn ocr_bgra(width: i32, height: i32, bgra: &[u8]) -> Result<String, String> {
    if width <= 0 || height <= 0 || bgra.len() < (width * height * 4) as usize {
        return Err("ocr_bgra: empty or undersized buffer".into());
    }
    let engine =
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| format!("OcrEngine: {e}"))?;

    // Wrap the bytes in an IBuffer, then copy into a SoftwareBitmap.
    let writer = DataWriter::new().map_err(|e| e.to_string())?;
    writer.WriteBytes(bgra).map_err(|e| e.to_string())?;
    let buffer = writer.DetachBuffer().map_err(|e| e.to_string())?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, width, height)
        .map_err(|e| format!("SoftwareBitmap: {e}"))?;

    let result = engine
        .RecognizeAsync(&bmp)
        .map_err(|e| e.to_string())?
        .get()
        .map_err(|e| e.to_string())?;
    let text = result.Text().map_err(|e| e.to_string())?.to_string();
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}
