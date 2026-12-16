//! Optional online OCR fallback through the public ocr.space API.
//!
//! Windows, macOS and Tesseract only recognise the language packs that are
//! installed locally. When a pack is missing (a Chinese screenshot on an
//! English Windows, for example) the local engine returns nothing usable; this
//! module uploads the selection to ocr.space and turns their per-line overlay
//! back into the same `OcrLine` list the overlay paints translations on.
//!
//! The fallback is opt-out in Settings, and the request only happens when the
//! local engine fails or finds no text at all.

use std::io::Cursor;
use std::sync::OnceLock;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::RgbaImage;
use serde_json::Value;

use super::ocr::{self, OcrError, OcrLine};

const ENDPOINT: &str = "https://api.ocr.space/parse/image";
/// ocr.space publishes this key for testing; it is rate limited but needs no
/// signup. Users can paste their own free key in Settings.
const PUBLIC_TEST_KEY: &str = "helloworld";
/// The free tier rejects images above ~1 MB.
const MAX_UPLOAD: usize = 950_000;

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("ScreenGlass/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default()
    })
}

/// ocr.space language codes. `None` means "let the engine detect it".
pub fn language_code(app: &str) -> Option<&'static str> {
    let base = app
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    let code = match base.as_str() {
        "en" | "eng" => "eng",
        "ru" | "rus" => "rus",
        "uk" | "ukr" => "ukr",
        "de" | "deu" => "ger",
        "fr" | "fra" => "fre",
        "es" | "spa" => "spa",
        "it" | "ita" => "ita",
        "pt" | "por" => "por",
        "pl" | "pol" => "pol",
        "tr" | "tur" => "tur",
        "zh" | "chi_sim" => "chs",
        "ja" | "jpn" => "jpn",
        "ko" | "kor" => "kor",
        "nl" | "dut" => "dut",
        "sv" | "swe" => "swe",
        "da" | "dan" => "dan",
        "fi" | "fin" => "fin",
        "cs" | "cze" => "cze",
        "hu" | "hun" => "hun",
        "ro" | "ron" => "ron",
        "bg" | "bul" => "bul",
        "el" | "gre" => "gre",
        "hr" | "hrv" => "hrv",
        "sl" | "slv" => "slv",
        "th" | "tha" => "tha",
        "vi" | "vie" => "vie",
        "ar" | "ara" => "ara",
        _ => return None,
    };
    Some(code)
}

/// Encode the selection for upload. Returns the data URL, the file type and the
/// size of the encoded image, which is what ocr.space reports coordinates in.
fn encode_upload(img: &RgbaImage) -> (String, &'static str, (u32, u32)) {
    let mut png: Vec<u8> = Vec::new();
    if image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .is_ok()
        && png.len() <= MAX_UPLOAD
    {
        return (
            format!("data:image/png;base64,{}", STANDARD.encode(&png)),
            "PNG",
            (img.width(), img.height()),
        );
    }

    // Too large for the free tier: photo-style JPEG, then shrink if needed.
    let mut current = img.clone();
    for _ in 0..6 {
        let rgb = image::DynamicImage::ImageRgba8(current.clone()).to_rgb8();
        let mut jpeg: Vec<u8> = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 82);
        if encoder.encode_image(&rgb).is_ok() && jpeg.len() <= MAX_UPLOAD {
            return (
                format!("data:image/jpeg;base64,{}", STANDARD.encode(&jpeg)),
                "JPG",
                (current.width(), current.height()),
            );
        }
        let width = ((current.width() as f32) * 0.75).round().max(32.0) as u32;
        let height = ((current.height() as f32) * 0.75).round().max(32.0) as u32;
        current = image::imageops::resize(
            &current,
            width,
            height,
            image::imageops::FilterType::Lanczos3,
        );
    }
    // Last resort: send the (still readable) JPEG even if it is over the limit;
    // the service answers with a clear error instead of us failing silently.
    let size = (current.width(), current.height());
    let rgb = image::DynamicImage::ImageRgba8(current).to_rgb8();
    let mut jpeg: Vec<u8> = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 70);
    let _ = encoder.encode_image(&rgb);
    (
        format!("data:image/jpeg;base64,{}", STANDARD.encode(&jpeg)),
        "JPG",
        size,
    )
}

fn error_message(payload: &Value) -> Option<String> {
    let value = payload.get("ErrorMessage")?;
    if let Some(text) = value.as_str() {
        let text = text.trim();
        if !text.is_empty() {
            return Some(text.to_string());
        }
        return None;
    }
    let list = value.as_array()?;
    let joined = list
        .iter()
        .filter_map(|item| item.as_str())
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    if joined.is_empty() {
        None
    } else {
        Some(joined)
    }
}

fn friendly_error(raw: &str) -> OcrError {
    let lower = raw.to_lowercase();
    if lower.contains("limit")
        || lower.contains("concurrent")
        || lower.contains("too many")
        || lower.contains("e556")
    {
        OcrError::Unavailable(
            "The online OCR service is rate-limited. Add your own free ocr.space API key in Settings → Recognition and translation, or try again in a minute."
                .to_string(),
        )
    } else {
        OcrError::Failed(format!("Online OCR failed: {raw}"))
    }
}

fn number(value: Option<&Value>) -> f32 {
    value.and_then(Value::as_f64).unwrap_or(0.0) as f32
}

/// The public demo key injects an advertising line into the result. Never show
/// it as recognised text.
fn is_service_notice(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("helloworld")
        || lower.contains("demo key")
        || lower.contains("ocr.space/ocrapi")
        || lower.starts_with("[note:")
}

/// Convert the `TextOverlay` payload into lines with boxes mapped back to the
/// source image size.
fn overlay_lines(
    payload: &Value,
    target: (f32, f32),
    upload: (f32, f32),
    language: &str,
) -> Vec<OcrLine> {
    let (target_w, target_h) = target;
    let (upload_w, upload_h) = upload;
    let mut lines: Vec<OcrLine> = Vec::new();
    let Some(results) = payload.get("ParsedResults").and_then(Value::as_array) else {
        return lines;
    };

    // ocr.space may answer with coordinates in its own downscaled space;
    // detect the factor from the largest extent instead of trusting a
    // documented value.
    let mut max_right = 0.0f32;
    let mut max_bottom = 0.0f32;
    for result in results {
        let Some(overlay_lines) = result
            .get("TextOverlay")
            .and_then(|overlay| overlay.get("Lines"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for line in overlay_lines {
            if let Some(words) = line.get("Words").and_then(Value::as_array) {
                for word in words {
                    max_right = max_right.max(number(word.get("Left")) + number(word.get("Width")));
                    max_bottom =
                        max_bottom.max(number(word.get("Top")) + number(word.get("Height")));
                }
            }
        }
    }
    // `target / upload` maps the uploaded image back to the selection; the
    // `upload / max_*` part undoes ocr.space's internal scaling.
    let upload_factor_w = if upload_w > 1.0 { target_w / upload_w } else { 1.0 };
    let upload_factor_h = if upload_h > 1.0 { target_h / upload_h } else { 1.0 };
    let inner_w = if max_right > upload_w * 1.02 && max_right > 1.0 {
        upload_w / max_right
    } else {
        1.0
    };
    let inner_h = if max_bottom > upload_h * 1.02 && max_bottom > 1.0 {
        upload_h / max_bottom
    } else {
        1.0
    };
    let scale_x = upload_factor_w * inner_w;
    let scale_y = upload_factor_h * inner_h;

    for result in results {
        let Some(overlay_lines) = result
            .get("TextOverlay")
            .and_then(|overlay| overlay.get("Lines"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for line in overlay_lines {
            let text = line
                .get("LineText")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() || is_service_notice(&text) {
                continue;
            }
            let mut min_x = f32::MAX;
            let mut min_y = f32::MAX;
            let mut max_x = f32::MIN;
            let mut max_y = f32::MIN;
            if let Some(words) = line.get("Words").and_then(Value::as_array) {
                for word in words {
                    let left = number(word.get("Left"));
                    let top = number(word.get("Top"));
                    min_x = min_x.min(left);
                    min_y = min_y.min(top);
                    max_x = max_x.max(left + number(word.get("Width")));
                    max_y = max_y.max(top + number(word.get("Height")));
                }
            }
            if max_x <= min_x || max_y <= min_y {
                // No word boxes: keep the text, but let the overlay fall back to
                // the whole-selection cover instead of a zero-sized box.
                continue;
            }
            lines.push(OcrLine {
                text,
                x: (min_x * scale_x).max(0.0),
                y: (min_y * scale_y).max(0.0),
                width: (max_x - min_x) * scale_x,
                height: (max_y - min_y) * scale_y,
                language: language.to_string(),
                words: Vec::new(),
            });
        }
    }
    lines
}

/// Lines from the plain `ParsedText` field, used when no overlay is returned.
fn plain_lines(payload: &Value, language: &str) -> Vec<OcrLine> {
    let mut lines = Vec::new();
    let Some(results) = payload.get("ParsedResults").and_then(Value::as_array) else {
        return lines;
    };
    for result in results {
        let Some(text) = result.get("ParsedText").and_then(Value::as_str) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if !line.is_empty() && !is_service_notice(line) {
                lines.push(OcrLine {
                    text: line.to_string(),
                    x: 0.0,
                    y: 0.0,
                    width: 0.0,
                    height: 0.0,
                    language: language.to_string(),
                    words: Vec::new(),
                });
            }
        }
    }
    lines
}

async fn send(
    img: &RgbaImage,
    api_key: &str,
    engine: &str,
    language: &str,
) -> Result<(Value, (f32, f32)), OcrError> {
    let (data_url, filetype, upload) = encode_upload(img);
    let upload = (upload.0 as f32, upload.1 as f32);
    let key = if api_key.trim().is_empty() {
        PUBLIC_TEST_KEY
    } else {
        api_key.trim()
    };
    let form = reqwest::multipart::Form::new()
        .text("apikey", key.to_string())
        .text("base64Image", data_url)
        .text("filetype", filetype.to_string())
        .text("language", language.to_string())
        .text("OCREngine", engine.to_string())
        .text("isOverlayRequired", "true")
        .text("detectOrientation", "true")
        .text("scale", "true");

    let response = client()
        .post(ENDPOINT)
        .multipart(form)
        .send()
        .await
        .map_err(|error| OcrError::Failed(format!("Cannot reach ocr.space: {error}")))?;
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(friendly_error("rate limit"));
    }
    if !status.is_success() {
        return Err(OcrError::Failed(format!(
            "ocr.space returned HTTP {}",
            status.as_u16()
        )));
    }
    let payload = response
        .json::<Value>()
        .await
        .map_err(|error| OcrError::Failed(format!("Could not read the ocr.space reply: {error}")))?;
    Ok((payload, upload))
}

/// Recognise text through ocr.space. `language` is the stored setting; unknown
/// codes fall back to automatic detection.
pub async fn recognize(
    img: &RgbaImage,
    language: Option<&str>,
    api_key: &str,
) -> Result<(Vec<OcrLine>, String), OcrError> {
    let requested = language
        .map(str::trim)
        .filter(|code| !code.is_empty() && *code != "auto");
    let code = requested.and_then(language_code);
    // Automatic detection needs engine 2. Some keys do not include it, so a
    // failure there retries with the classic engine and English, which still
    // reads Latin and CJK text far better than nothing.
    let engine = if code.is_some() { "1" } else { "2" };
    let lang = code.unwrap_or("auto");

    let (payload, upload) = match send(img, api_key, engine, lang).await {
        Ok(result) => result,
        Err(error) if engine == "2" => {
            let _ = error;
            send(img, api_key, "1", "eng").await?
        }
        Err(error) => return Err(error),
    };

    if payload
        .get("IsErroredOnProcessing")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        let message = error_message(&payload).unwrap_or_else(|| "unknown error".to_string());
        if engine == "2" {
            if let Ok((retry, upload)) = send(img, api_key, "1", "eng").await {
                return finish(retry, requested, img, upload);
            }
        }
        return Err(friendly_error(&message));
    }

    finish(payload, requested, img, upload)
}

fn finish(
    payload: Value,
    requested: Option<&str>,
    img: &RgbaImage,
    upload: (f32, f32),
) -> Result<(Vec<OcrLine>, String), OcrError> {
    let requested = requested.and_then(ocr::canonical_language);
    let placeholder = requested.unwrap_or("auto");
    let mut lines = overlay_lines(
        &payload,
        (img.width() as f32, img.height() as f32),
        upload,
        placeholder,
    );
    if lines.is_empty() {
        lines = plain_lines(&payload, placeholder);
    }
    if lines.is_empty() {
        return Err(OcrError::Failed(
            "Online OCR found no text in the selection".to_string(),
        ));
    }
    // ocr.space auto mode does not report the language itself. Detect it from
    // the returned text, so the overlay shows `zh-CN`/`ja`/`ko` instead of
    // "auto" and only ever names languages the app supports.
    let detected = requested.map(str::to_string).unwrap_or_else(|| {
        let text = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        ocr::language_of_text(&text)
    });
    for line in &mut lines {
        line.language = detected.clone();
    }
    Ok((lines, detected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_language_codes() {
        assert_eq!(language_code("en-US"), Some("eng"));
        assert_eq!(language_code("de"), Some("ger"));
        assert_eq!(language_code("zh-CN"), Some("chs"));
        assert_eq!(language_code("auto"), None);
        assert_eq!(language_code("eo"), None);
    }

    #[test]
    fn reads_overlay_lines_and_keeps_boxes() {
        let payload: Value = serde_json::from_str(
            r#"{
              "ParsedResults": [{
                "TextOverlay": { "Lines": [
                  { "LineText": "Hallo Welt",
                    "Words": [
                      { "WordText": "Hallo", "Left": 100, "Top": 50, "Width": 80, "Height": 20 },
                      { "WordText": "Welt", "Left": 190, "Top": 50, "Width": 60, "Height": 20 }
                    ] }
                ] },
                "ParsedText": "Hallo Welt\r\n"
              }],
              "OCRExitCode": 1,
              "IsErroredOnProcessing": false
            }"#,
        )
        .unwrap();
        let (lines, language) = finish(
            payload,
            Some("de"),
            &RgbaImage::new(500, 250),
            (500.0, 250.0),
        )
        .unwrap();
        assert_eq!(language, "de");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Hallo Welt");
        assert!((lines[0].x - 100.0).abs() < 0.01);
        assert!((lines[0].width - 150.0).abs() < 0.01);
    }

    #[test]
    fn reports_the_language_used_by_auto_ocr() {
        let payload: Value = serde_json::from_str(
            r#"{
              "ParsedResults": [{
                "TextOverlay": { "Lines": [
                  { "LineText": "人工智能正在改变我们的工作方式。",
                    "Words": [ { "WordText": "人工智能正在改变我们的工作方式。", "Left": 10, "Top": 10, "Width": 400, "Height": 30 } ] }
                ] }
              }],
              "IsErroredOnProcessing": false
            }"#,
        )
        .unwrap();
        let (lines, language) = finish(
            payload,
            None,
            &RgbaImage::new(500, 100),
            (500.0, 100.0),
        )
        .unwrap();
        assert_eq!(language, "zh-CN");
        assert_eq!(lines[0].language, "zh-CN");
    }

    #[test]
    fn maps_boxes_back_after_downscaling() {
        let payload: Value = serde_json::from_str(
            r#"{
              "ParsedResults": [{
                "TextOverlay": { "Lines": [
                  { "LineText": "test",
                    "Words": [ { "WordText": "test", "Left": 100, "Top": 50, "Width": 50, "Height": 20 } ] }
                ] }
              }],
              "IsErroredOnProcessing": false
            }"#,
        )
        .unwrap();
        // The upload was 300x150, the selection is 600x300: boxes double.
        let (lines, _) = finish(
            payload,
            Some("en"),
            &RgbaImage::new(600, 300),
            (300.0, 150.0),
        )
        .unwrap();
        assert!((lines[0].x - 200.0).abs() < 0.01);
        assert!((lines[0].width - 100.0).abs() < 0.01);
        assert!((lines[0].y - 100.0).abs() < 0.01);
    }

    #[test]
    fn drops_the_demo_key_notice() {
        let payload: Value = serde_json::from_str(
            r#"{
              "ParsedResults": [ { "ParsedText": "[Note: the 'helloworld' demo key is for testing only]\r\nHallo\r\n" } ],
              "IsErroredOnProcessing": false
            }"#,
        )
        .unwrap();
        let (lines, _) = finish(payload, Some("de"), &RgbaImage::new(10, 10), (10.0, 10.0)).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Hallo");
    }

    #[test]
    fn falls_back_to_plain_text_without_overlay() {
        let payload: Value = serde_json::from_str(
            r#"{
              "ParsedResults": [ { "ParsedText": "One\r\nTwo\r\n" } ],
              "IsErroredOnProcessing": false
            }"#,
        )
        .unwrap();
        let (lines, _) = finish(payload, None, &RgbaImage::new(10, 10), (10.0, 10.0)).unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "One");
    }
}
