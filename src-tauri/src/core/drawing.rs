//! Pure image operations used by the export and OCR pipelines.
//!
//! The overlay renders annotations on a `<canvas>`; everything that must be
//! pixel-exact and testable without a browser lives here.

use base64::Engine;
use image::{imageops, Rgba, RgbaImage};

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("Empty image")]
    Empty,
    #[error("Invalid image data: {0}")]
    Decode(String),
    #[error("Encoding error: {0}")]
    Encode(String),
}

/// Crop a rectangle from an image, clamped to the image bounds.
///
/// The overlay crops on its canvas; this helper exists so the same clamping
/// rules can be unit-tested without a browser.
#[allow(dead_code)]
pub fn crop(img: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> Result<RgbaImage, ImageError> {
    if img.width() == 0 || img.height() == 0 {
        return Err(ImageError::Empty);
    }
    let x = x.min(img.width().saturating_sub(1));
    let y = y.min(img.height().saturating_sub(1));
    let w = w.max(1).min(img.width() - x);
    let h = h.max(1).min(img.height() - y);
    Ok(imageops::crop_imm(img, x, y, w, h).to_image())
}

/// Downscale so the image fits into `max_w` x `max_h` while keeping the aspect.
///
/// Windows and macOS OCR downscale large captures before recognition; Linux
/// hands the PNG to Tesseract, so the helper is exercised by tests only there.
#[allow(dead_code)]
pub fn resize_max(img: &RgbaImage, max_w: u32, max_h: u32) -> RgbaImage {
    if img.width() <= max_w && img.height() <= max_h {
        return img.clone();
    }
    let scale = (max_w as f32 / img.width() as f32).min(max_h as f32 / img.height() as f32);
    let w = ((img.width() as f32 * scale).round() as u32).max(1);
    let h = ((img.height() as f32 * scale).round() as u32).max(1);
    imageops::resize(img, w, h, imageops::FilterType::Lanczos3)
}

/// Decode a `data:image/png;base64,...` URL produced by the overlay canvas.
pub fn decode_data_url(data_url: &str) -> Result<RgbaImage, ImageError> {
    let payload = data_url
        .split_once(',')
        .map(|(_, b)| b)
        .ok_or_else(|| ImageError::Decode("data URL without payload".into()))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|e| ImageError::Decode(e.to_string()))?;
    if bytes.is_empty() {
        return Err(ImageError::Empty);
    }
    Ok(image::load_from_memory(&bytes)
        .map_err(|e| ImageError::Decode(e.to_string()))?
        .to_rgba8())
}

/// Encode an image as a `data:image/png;base64,...` URL.
pub fn encode_png_data_url(img: &RgbaImage) -> Result<String, ImageError> {
    let mut bytes: Vec<u8> = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut bytes);
        image::DynamicImage::ImageRgba8(img.clone())
            .write_to(&mut cursor, image::ImageFormat::Png)
            .map_err(|e| ImageError::Encode(e.to_string()))?;
    }
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Distance from a point to a rounded box centred on the origin. Negative
/// values are inside the box.
fn rounded_box_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let r = radius.min(half_w).min(half_h);
    let qx = px.abs() - half_w + r;
    let qy = py.abs() - half_h + r;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Blend `top` over `bottom` using an 8-bit alpha.
fn over(bottom: [f32; 3], top: [f32; 3], alpha: f32) -> [f32; 3] {
    let a = alpha.clamp(0.0, 1.0);
    [
        bottom[0] * (1.0 - a) + top[0] * a,
        bottom[1] * (1.0 - a) + top[1] * a,
        bottom[2] * (1.0 - a) + top[2] * a,
    ]
}

/// Presentation export: gradient background, soft shadow, rounded corners and
/// a hairline glass border around the screenshot.
pub fn beautify(src: &RgbaImage, padding: u32, radius: u32) -> RgbaImage {
    let padding = padding.max(8);
    let w = src.width() + padding * 2;
    let h = src.height() + padding * 2;
    let mut out = RgbaImage::new(w, h);

    let half_w = src.width() as f32 / 2.0;
    let half_h = src.height() as f32 / 2.0;
    let spread = (padding as f32) * 0.9;
    let shadow_offset = (padding as f32) * 0.18;

    // Background: deep navy gradient with a soft blue glow in the top-left.
    for y in 0..h {
        let ty = y as f32 / h as f32;
        for x in 0..w {
            let tx = x as f32 / w as f32;
            let mut color = [
                18.0 + 10.0 * ty + 6.0 * tx,
                20.0 + 11.0 * ty,
                26.0 + 18.0 * ty,
            ];
            let glow = (1.0 - ((tx - 0.15).powi(2) + (ty - 0.1).powi(2)).sqrt() * 1.6).max(0.0);
            color = over(color, [104.0, 167.0, 255.0], glow * 0.18);

            let px = x as f32 - (w as f32 / 2.0) + padding as f32 * 0.0;
            let py = y as f32 - (h as f32 / 2.0) + shadow_offset;
            let sd = rounded_box_sdf(px, py, half_w + 6.0, half_h + 6.0, radius as f32);
            if sd > 0.0 {
                let strength = (1.0 - (sd / spread).min(1.0)).powi(2) * 0.42;
                color = over(color, [0.0, 0.0, 0.0], strength);
            }
            out.put_pixel(
                x,
                y,
                Rgba([color[0] as u8, color[1] as u8, color[2] as u8, 255]),
            );
        }
    }

    // Screenshot with rounded corners and a hairline border.
    let offset = padding as f32;
    for y in 0..src.height() {
        for x in 0..src.width() {
            let px = x as f32 - half_w + 0.5;
            let py = y as f32 - half_h + 0.5;
            let sd = rounded_box_sdf(px, py, half_w, half_h, radius as f32);
            let alpha = (0.5 - sd).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let src_px = src.get_pixel(x, y);
            let dst = out.get_pixel_mut((x as f32 + offset) as u32, (y as f32 + offset) as u32);
            let base = [dst[0] as f32, dst[1] as f32, dst[2] as f32];
            let src_rgb = [src_px[0] as f32, src_px[1] as f32, src_px[2] as f32];
            let mut blended = over(base, src_rgb, alpha);

            // Hairline border inside the rounded edge.
            let border =
                ((sd + 1.2).max(0.0) / 1.2).min(1.0) * (1.0 - (sd + 0.6).max(0.0) / 0.6).max(0.0);
            if border > 0.0 {
                blended = over(blended, [255.0, 255.0, 255.0], border * 0.22);
            }

            dst.0 = [blended[0] as u8, blended[1] as u8, blended[2] as u8, 255];
        }
    }

    out
}

/// Scale small crops up and add a bit of contrast so OCR engines perform well.
pub fn prepare_for_ocr(src: &RgbaImage) -> RgbaImage {
    let mut img = src.clone();
    let factor = if img.width() < 320 {
        3.0
    } else if img.width() < 640 {
        2.0
    } else {
        1.0
    };
    if factor > 1.0 {
        img = imageops::resize(
            &img,
            (img.width() as f32 * factor) as u32,
            (img.height() as f32 * factor) as u32,
            imageops::FilterType::Lanczos3,
        );
    }
    imageops::contrast(&img, 8.0);
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(w: u32, h: u32) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = if (x + y) % 2 == 0 {
                Rgba([255, 255, 255, 255])
            } else {
                Rgba([0, 0, 0, 255])
            };
        }
        img
    }

    #[test]
    fn crop_clamps_to_bounds() {
        let img = checker(10, 10);
        let out = crop(&img, 8, 8, 50, 50).unwrap();
        assert_eq!((out.width(), out.height()), (2, 2));
        let out = crop(&img, 0, 0, 4, 3).unwrap();
        assert_eq!((out.width(), out.height()), (4, 3));
    }

    #[test]
    fn crop_rejects_empty_source() {
        let img = RgbaImage::new(0, 0);
        assert!(crop(&img, 0, 0, 10, 10).is_err());
    }

    #[test]
    fn resize_keeps_aspect_ratio() {
        let img = checker(2000, 1000);
        let out = resize_max(&img, 500, 500);
        assert_eq!((out.width(), out.height()), (500, 250));
    }

    #[test]
    fn resize_max_is_noop_for_small_images() {
        let img = checker(120, 80);
        let out = resize_max(&img, 400, 400);
        assert_eq!((out.width(), out.height()), (120, 80));
    }

    #[test]
    fn data_url_roundtrip() {
        let img = checker(8, 8);
        let url = encode_png_data_url(&img).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        let back = decode_data_url(&url).unwrap();
        assert_eq!(back.dimensions(), img.dimensions());
        assert_eq!(back.get_pixel(0, 0), img.get_pixel(0, 0));
    }

    #[test]
    fn beautify_expands_canvas_and_keeps_center_pixel() {
        let img = RgbaImage::from_pixel(40, 30, Rgba([200, 100, 50, 255]));
        let out = beautify(&img, 16, 10);
        assert_eq!(out.width(), 40 + 32);
        assert_eq!(out.height(), 30 + 32);
        assert_eq!(out.get_pixel(36, 31).0[3], 255);
        // corner stays background (opaque) rather than transparent garbage
        assert_eq!(out.get_pixel(0, 0).0[3], 255);
    }

    #[test]
    fn prepare_for_ocr_upscales_small_crops() {
        let img = checker(100, 50);
        let out = prepare_for_ocr(&img);
        assert!(out.width() >= 300);
    }
}
