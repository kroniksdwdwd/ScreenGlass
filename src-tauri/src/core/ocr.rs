//! Platform independent OCR entry point.

use image::RgbaImage;
use serde::Serialize;

use crate::core::drawing;
use crate::platform;

#[derive(Debug, Clone, Serialize)]
pub struct OcrRegion {
    pub text: String,
    /// Bounding box in pixels of the original (unprepared) image.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrOutput {
    pub text: String,
    pub engine: String,
    pub language: String,
    pub lines: usize,
    /// Per-line boxes so the overlay can paint a translation over each line of
    /// the original capture instead of covering the whole selection.
    pub regions: Vec<OcrRegion>,
    pub duration_ms: u128,
}

#[derive(Debug, thiserror::Error)]
pub enum OcrError {
    #[error("Empty area for OCR")]
    Empty,
    #[error("OCR is unavailable: {0}")]
    Unavailable(String),
    #[error("Text recognition failed: {0}")]
    Failed(String),
}

pub fn recognize(img: &RgbaImage, lang: Option<&str>) -> Result<OcrOutput, OcrError> {
    if img.width() < 4 || img.height() < 4 {
        return Err(OcrError::Empty);
    }
    let started = std::time::Instant::now();
    let source_w = img.width() as f32;
    let source_h = img.height() as f32;
    let prepared = drawing::prepare_for_ocr(img);
    // `prepare_for_ocr` may upscale small selections; map the boxes back to the
    // coordinates the overlay draws in.
    let scale_x = source_w / prepared.width() as f32;
    let scale_y = source_h / prepared.height() as f32;
    let raw = platform::ocr_recognize(&prepared, lang)?;
    let text = raw
        .text
        .lines()
        .map(|l| l.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
    let regions = raw
        .regions
        .iter()
        .filter(|r| !r.text.trim().is_empty() && r.width > 1.0 && r.height > 1.0)
        .map(|r| OcrRegion {
            text: r.text.trim().to_string(),
            x: (r.x * scale_x).max(0.0),
            y: (r.y * scale_y).max(0.0),
            width: r.width * scale_x,
            height: r.height * scale_y,
        })
        .collect();
    Ok(OcrOutput {
        text,
        engine: raw.engine,
        language: raw.language,
        lines,
        regions,
        duration_ms: started.elapsed().as_millis(),
    })
}
