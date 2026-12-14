//! Platform independent OCR entry point.

use image::RgbaImage;
use serde::Serialize;

use crate::core::drawing;
use crate::platform;

#[derive(Debug, Clone, Serialize)]
pub struct OcrOutput {
    pub text: String,
    pub engine: String,
    pub language: String,
    pub lines: usize,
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
    let prepared = drawing::prepare_for_ocr(img);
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
    Ok(OcrOutput {
        text,
        engine: raw.engine,
        language: raw.language,
        lines,
        duration_ms: started.elapsed().as_millis(),
    })
}
