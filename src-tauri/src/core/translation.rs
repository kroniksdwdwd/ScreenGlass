//! Translation through the public Google Translate endpoint
//! (`translate_a/single`). No API key is required and no credentials are
//! stored by ScreenGlass.

use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

const ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
const MAX_CHUNK: usize = 1500;
const MAX_TOTAL: usize = 20_000;

#[derive(Debug, Clone, Serialize)]
pub struct TranslationOutput {
    pub text: String,
    pub source_language: String,
    pub target_language: String,
    pub chunks: usize,
    pub duration_ms: u128,
}

#[derive(Debug, thiserror::Error)]
pub enum TranslateError {
    #[error("Nothing to translate")]
    Empty,
    #[error("Text is too long: {0} characters (maximum {MAX_TOTAL})")]
    TooLong(usize),
    #[error("Cannot reach the translation service: {0}")]
    Network(String),
    #[error("Translation service returned HTTP {0}")]
    Http(u16),
    #[error("Could not parse the translation response")]
    Parse,
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("ScreenGlass/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default()
    })
}

pub async fn translate(text: &str, target: &str) -> Result<TranslationOutput, TranslateError> {
    let started = std::time::Instant::now();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(TranslateError::Empty);
    }
    if trimmed.chars().count() > MAX_TOTAL {
        return Err(TranslateError::TooLong(trimmed.chars().count()));
    }

    let target = if target.trim().is_empty() {
        "ru"
    } else {
        target.trim()
    };
    let chunks = split_text(trimmed, MAX_CHUNK);
    let mut translated = String::new();
    let mut detected = String::from("auto");

    for chunk in &chunks {
        if chunk.trim().is_empty() {
            translated.push_str(chunk);
            continue;
        }
        let response = client()
            .get(ENDPOINT)
            .query(&[
                ("client", "gtx"),
                ("sl", "auto"),
                ("tl", target),
                ("dt", "t"),
                ("q", chunk.as_str()),
            ])
            .send()
            .await
            .map_err(|e| TranslateError::Network(e.to_string()))?;

        let status = response.status();
        if !status.is_success() {
            return Err(TranslateError::Http(status.as_u16()));
        }
        let json: Value = response.json().await.map_err(|_| TranslateError::Parse)?;
        let (chunk_text, source) = parse_response(&json)?;
        if detected == "auto" && !source.is_empty() {
            detected = source;
        }
        translated.push_str(&chunk_text);
    }

    Ok(TranslationOutput {
        text: translated.trim().to_string(),
        source_language: detected,
        target_language: target.to_string(),
        chunks: chunks.len(),
        duration_ms: started.elapsed().as_millis(),
    })
}

/// Parse the `translate_a/single` payload: `[[[t, s, ...], ...], null, "en", ...]`.
pub fn parse_response(json: &Value) -> Result<(String, String), TranslateError> {
    let segments = json
        .get(0)
        .and_then(|v| v.as_array())
        .ok_or(TranslateError::Parse)?;
    let mut text = String::new();
    for segment in segments {
        if let Some(part) = segment.get(0).and_then(|v| v.as_str()) {
            text.push_str(part);
        }
    }
    let source = json
        .get(2)
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_string();
    if text.is_empty() {
        return Err(TranslateError::Parse);
    }
    Ok((text, source))
}

/// Split text into request-sized chunks on line/word boundaries so long
/// selections do not hit the endpoint limit.
pub fn split_text(text: &str, max: usize) -> Vec<String> {
    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();

    for line in text.split_inclusive('\n') {
        if current.len() + line.len() <= max {
            current.push_str(line);
            continue;
        }
        if !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        let mut rest = line;
        while rest.len() > max {
            let mut cut = max;
            while cut > 0 && !rest.is_char_boundary(cut) {
                cut -= 1;
            }
            if let Some(pos) = rest[..cut].rfind(' ') {
                if pos > cut / 2 {
                    cut = pos + 1;
                }
            }
            if cut == 0 {
                break;
            }
            chunks.push(rest[..cut].to_string());
            rest = &rest[cut..];
        }
        current.push_str(rest);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    if chunks.is_empty() {
        chunks.push(String::new());
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_google_payload() {
        let payload = json!([
            [
                ["Привет, ", "Hello, ", null, null, 10],
                ["мир", "world", null, null, 3]
            ],
            null,
            "en",
            null,
            null,
            null,
            1.0
        ]);
        let (text, source) = parse_response(&payload).unwrap();
        assert_eq!(text, "Привет, мир");
        assert_eq!(source, "en");
    }

    #[test]
    fn rejects_unexpected_payload() {
        assert!(parse_response(&json!({"error": "nope"})).is_err());
        assert!(parse_response(&json!([[], null, "en"])).is_err());
    }

    #[test]
    fn splits_long_text_preserving_content() {
        let text = "a".repeat(4000);
        let chunks = split_text(&text, 1500);
        assert!(chunks.len() >= 3);
        assert!(chunks.iter().all(|c| c.len() <= 1500));
        assert_eq!(chunks.concat().len(), 4000);
    }

    #[test]
    fn splits_on_word_boundaries() {
        let text = "слово ".repeat(500);
        let chunks = split_text(&text, 100);
        assert!(chunks.iter().all(|c| c.len() <= 100));
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn short_text_is_single_chunk() {
        assert_eq!(split_text("hello", 100), vec!["hello".to_string()]);
    }

    #[tokio::test]
    async fn empty_input_is_rejected() {
        let err = translate("   ", "ru").await.unwrap_err();
        assert!(matches!(err, TranslateError::Empty));
    }
}
