//! Translation through the public Google Translate endpoint
//! (`translate_a/single`). No API key is required and no credentials are
//! stored by ScreenGlass.

use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

const ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
/// Second, independent Google front door. The main endpoint occasionally answers
/// 429 for a whole IP range; this one keeps translating without an API key.
const FALLBACK_ENDPOINT: &str = "https://clients5.google.com/translate_a/t";
const MYMEMORY_ENDPOINT: &str = "https://api.mymemory.translated.net/get";
const DEEPL_FREE_ENDPOINT: &str = "https://api-free.deepl.com/v2/translate";
const DEEPL_PRO_ENDPOINT: &str = "https://api.deepl.com/v2/translate";
const YANDEX_ENDPOINT: &str = "https://translate.yandex.net/api/v1.5/tr.json/translate";
const BROWSER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
const MAX_CHUNK: usize = 1500;
const MAX_TOTAL: usize = 20_000;
/// Above this size a batched request would produce an unreasonably long URL, so
/// lines are translated one by one instead.
const MAX_BATCH: usize = 1200;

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
    #[error("Translation is rate-limited right now (HTTP 429). Try again in a minute.")]
    RateLimited,
    #[error("Add a {0} API key in Settings → Translation service")]
    MissingKey(&'static str),
    #[error("The {0} API key was rejected")]
    InvalidKey(&'static str),
    #[error("Could not parse the translation response")]
    Parse,
}

/// Translation backends offered in Settings. Google and MyMemory work without
/// an API key; DeepL and Yandex need a (free tier) key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Google,
    MyMemory,
    DeepL,
    Yandex,
}

impl Provider {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_lowercase().as_str() {
            "mymemory" => Provider::MyMemory,
            "deepl" => Provider::DeepL,
            "yandex" => Provider::Yandex,
            _ => Provider::Google,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Google => "google",
            Provider::MyMemory => "mymemory",
            Provider::DeepL => "deepl",
            Provider::Yandex => "yandex",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Google => "Google Translate",
            Provider::MyMemory => "MyMemory",
            Provider::DeepL => "DeepL",
            Provider::Yandex => "Yandex Translate",
        }
    }

    pub fn needs_key(self) -> bool {
        matches!(self, Provider::DeepL | Provider::Yandex)
    }

    /// Request-size limit for one call, in characters.
    fn max_chunk(self) -> usize {
        match self {
            Provider::Google => MAX_CHUNK,
            Provider::MyMemory => 480,
            Provider::DeepL => 4000,
            Provider::Yandex => 8000,
        }
    }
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

pub async fn translate_with(
    provider: Provider,
    api_key: &str,
    text: &str,
    target: &str,
) -> Result<TranslationOutput, TranslateError> {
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
    let chunks = split_text(trimmed, provider.max_chunk());
    let mut translated = String::new();
    let mut detected = String::from("auto");

    for chunk in &chunks {
        if chunk.trim().is_empty() {
            translated.push_str(chunk);
            continue;
        }
        let (chunk_text, source) = request(provider, api_key, chunk, target).await?;
        if detected == "auto" && !source.is_empty() && source != "auto" {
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

/// Translate a list of OCR lines, keeping their order. All non-empty lines are
/// sent in one request (newlines are preserved by the service); if the reply
/// cannot be split back into the same number of lines, they are translated one
/// by one.
pub async fn translate_many_with(
    provider: Provider,
    api_key: &str,
    lines: &[String],
    target: &str,
) -> Result<(Vec<String>, String), TranslateError> {
    let target = if target.trim().is_empty() {
        "ru"
    } else {
        target.trim()
    };
    let items: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| (index, line.trim().to_string()))
        .collect();
    if items.is_empty() {
        return Err(TranslateError::Empty);
    }

    let mut out = vec![String::new(); lines.len()];
    if items.len() == 1 {
        let (text, source) = request(provider, api_key, &items[0].1, target).await?;
        out[items[0].0] = text;
        return Ok((out, source));
    }

    let joined = items
        .iter()
        .map(|(_, line)| line.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    // Only Google reliably keeps newlines in one reply; MyMemory has a 500
    // character query limit, DeepL and Yandex are called per line.
    if provider == Provider::Google && joined.chars().count() <= MAX_BATCH {
        if let Ok((text, source)) = request(provider, api_key, &joined, target).await {
            let parts: Vec<&str> = text.split('\n').map(str::trim).collect();
            if parts.len() == items.len() && parts.iter().all(|part| !part.is_empty()) {
                for ((index, _), part) in items.iter().zip(parts) {
                    out[*index] = part.to_string();
                }
                return Ok((out, source));
            }
        }
    }

    // Slower path: one request per line, with a short pause between them.
    let mut detected = String::from("auto");
    for (index, line) in &items {
        let (text, source) = request(provider, api_key, line, target).await?;
        if detected == "auto" && !source.is_empty() && source != "auto" {
            detected = source;
        }
        out[*index] = text;
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    Ok((out, detected))
}

async fn request(
    provider: Provider,
    api_key: &str,
    text: &str,
    target: &str,
) -> Result<(String, String), TranslateError> {
    if provider.needs_key() && api_key.trim().is_empty() {
        return Err(TranslateError::MissingKey(provider.label()));
    }
    match provider {
        Provider::Google => request_best(text, target).await,
        Provider::MyMemory => request_mymemory(text, target).await,
        Provider::DeepL => request_deepl(text, target, api_key).await,
        Provider::Yandex => request_yandex(text, target, api_key).await,
    }
}

async fn request_google(text: &str, target: &str) -> Result<(String, String), TranslateError> {
    let response = client()
        .get(ENDPOINT)
        .query(&[
            ("client", "gtx"),
            ("sl", "auto"),
            ("tl", target),
            ("dt", "t"),
            ("q", text),
        ])
        .send()
        .await
        .map_err(|e| TranslateError::Network(e.to_string()))?;

    let status = response.status();
    if status.as_u16() == 429 {
        return Err(TranslateError::RateLimited);
    }
    if !status.is_success() {
        return Err(TranslateError::Http(status.as_u16()));
    }
    let json: Value = response.json().await.map_err(|_| TranslateError::Parse)?;
    parse_response(&json)
}

async fn request_clients5(text: &str, target: &str) -> Result<(String, String), TranslateError> {
    let response = client()
        .get(FALLBACK_ENDPOINT)
        .query(&[
            ("client", "dict-chrome-ex"),
            ("sl", "auto"),
            ("tl", target),
            ("q", text),
        ])
        .header(reqwest::header::USER_AGENT, BROWSER_AGENT)
        .send()
        .await
        .map_err(|e| TranslateError::Network(e.to_string()))?;

    let status = response.status();
    if status.as_u16() == 429 {
        return Err(TranslateError::RateLimited);
    }
    if !status.is_success() {
        return Err(TranslateError::Http(status.as_u16()));
    }
    let json: Value = response.json().await.map_err(|_| TranslateError::Parse)?;
    parse_clients5(&json)
}

/// Try the primary endpoint, then the fallback one. A 429 from the primary is
/// not fatal as long as the fallback answers.
async fn request_best(text: &str, target: &str) -> Result<(String, String), TranslateError> {
    match request_google(text, target).await {
        Ok(result) => Ok(result),
        Err(primary) => match request_clients5(text, target).await {
            Ok(result) => Ok(result),
            Err(TranslateError::RateLimited) => Err(TranslateError::RateLimited),
            Err(_) => Err(primary),
        },
    }
}

/// Parse the `clients5` payload: `[["text","en"]]` or `[["a","en"],["b","en"]]`.
pub fn parse_clients5(json: &Value) -> Result<(String, String), TranslateError> {
    let first = json.get(0).ok_or(TranslateError::Parse)?;
    let nested = first
        .get(0)
        .map(|value| value.is_array())
        .unwrap_or(false);
    let pair = if nested {
        first.get(0).ok_or(TranslateError::Parse)?
    } else {
        first
    };
    let text = pair
        .get(0)
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    if text.trim().is_empty() {
        return Err(TranslateError::Parse);
    }
    let source = pair
        .get(1)
        .and_then(|value| value.as_str())
        .unwrap_or("auto")
        .to_string();
    Ok((text, source))
}

async fn request_mymemory(text: &str, target: &str) -> Result<(String, String), TranslateError> {
    let langpair = format!("autodetect|{target}");
    let response = client()
        .get(MYMEMORY_ENDPOINT)
        .query(&[("q", text), ("langpair", langpair.as_str())])
        .header(reqwest::header::USER_AGENT, BROWSER_AGENT)
        .send()
        .await
        .map_err(|e| TranslateError::Network(e.to_string()))?;

    let status = response.status();
    if status.as_u16() == 429 {
        return Err(TranslateError::RateLimited);
    }
    if !status.is_success() {
        return Err(TranslateError::Http(status.as_u16()));
    }
    let json: Value = response.json().await.map_err(|_| TranslateError::Parse)?;
    parse_mymemory(&json)
}

async fn request_deepl(
    text: &str,
    target: &str,
    api_key: &str,
) -> Result<(String, String), TranslateError> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(TranslateError::MissingKey("DeepL"));
    }
    let lang = deepl_lang(target);
    let endpoint = if key.ends_with(":fx") {
        DEEPL_FREE_ENDPOINT
    } else {
        DEEPL_PRO_ENDPOINT
    };
    let response = client()
        .post(endpoint)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("DeepL-Auth-Key {key}"),
        )
        .form(&[("text", text), ("target_lang", lang.as_str())])
        .send()
        .await
        .map_err(|e| TranslateError::Network(e.to_string()))?;

    let status = response.status();
    match status.as_u16() {
        401 | 403 => return Err(TranslateError::InvalidKey("DeepL")),
        429 => return Err(TranslateError::RateLimited),
        _ => {}
    }
    if !status.is_success() {
        return Err(TranslateError::Http(status.as_u16()));
    }
    let json: Value = response.json().await.map_err(|_| TranslateError::Parse)?;
    parse_deepl(&json)
}

async fn request_yandex(
    text: &str,
    target: &str,
    api_key: &str,
) -> Result<(String, String), TranslateError> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(TranslateError::MissingKey("Yandex"));
    }
    let lang = yandex_lang(target);
    let response = client()
        .get(YANDEX_ENDPOINT)
        .query(&[
            ("key", key),
            ("text", text),
            ("lang", lang.as_str()),
            ("format", "plain"),
        ])
        .send()
        .await
        .map_err(|e| TranslateError::Network(e.to_string()))?;

    let status = response.status();
    if status.as_u16() == 429 {
        return Err(TranslateError::RateLimited);
    }
    if !status.is_success() {
        return Err(TranslateError::Http(status.as_u16()));
    }
    let json: Value = response.json().await.map_err(|_| TranslateError::Parse)?;
    parse_yandex(&json)
}

fn deepl_lang(target: &str) -> String {
    match target.to_lowercase().as_str() {
        "en" => "EN-US".to_string(),
        "pt" => "PT-PT".to_string(),
        "zh-cn" => "ZH".to_string(),
        other => other.to_uppercase(),
    }
}

fn yandex_lang(target: &str) -> String {
    match target.to_lowercase().as_str() {
        "zh-cn" => "zh".to_string(),
        other => other.to_string(),
    }
}

/// Parse the MyMemory payload.
pub fn parse_mymemory(json: &Value) -> Result<(String, String), TranslateError> {
    let status = json
        .get("responseStatus")
        .and_then(|value| value.as_u64())
        .unwrap_or(0);
    let text = json
        .get("responseData")
        .and_then(|data| data.get("translatedText"))
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    if status != 200 || text.trim().is_empty() {
        return Err(TranslateError::Parse);
    }
    Ok((text.trim().to_string(), "auto".to_string()))
}

/// Parse the DeepL payload.
pub fn parse_deepl(json: &Value) -> Result<(String, String), TranslateError> {
    let first = json
        .get("translations")
        .and_then(|value| value.get(0))
        .ok_or(TranslateError::Parse)?;
    let text = first
        .get("text")
        .and_then(|value| value.as_str())
        .ok_or(TranslateError::Parse)?;
    let source = first
        .get("detected_source_language")
        .and_then(|value| value.as_str())
        .unwrap_or("auto")
        .to_lowercase();
    Ok((text.to_string(), source))
}

/// Parse the Yandex payload.
pub fn parse_yandex(json: &Value) -> Result<(String, String), TranslateError> {
    let code = json
        .get("code")
        .and_then(|value| value.as_u64())
        .unwrap_or(0);
    if code == 401 || code == 403 {
        return Err(TranslateError::InvalidKey("Yandex"));
    }
    if code != 200 {
        return Err(TranslateError::Http(code as u16));
    }
    let text = json
        .get("text")
        .and_then(|value| value.get(0))
        .and_then(|value| value.as_str())
        .ok_or(TranslateError::Parse)?;
    let lang = json
        .get("lang")
        .and_then(|value| value.as_str())
        .unwrap_or("auto");
    let source = lang.split('-').next().unwrap_or("auto").to_string();
    Ok((text.to_string(), source))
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
        let err = translate_with(Provider::Google, "", "   ", "ru")
            .await
            .unwrap_err();
        assert!(matches!(err, TranslateError::Empty));
    }

    #[test]
    fn parses_mymemory_payload() {
        let payload = json!({
            "responseData": { "translatedText": "Привет, мир" },
            "responseStatus": 200
        });
        let (text, source) = parse_mymemory(&payload).unwrap();
        assert_eq!(text, "Привет, мир");
        assert_eq!(source, "auto");
        assert!(parse_mymemory(&json!({"responseStatus": 403})).is_err());
    }

    #[test]
    fn parses_deepl_and_yandex_payloads() {
        let deepl = json!({
            "translations": [
                { "detected_source_language": "EN", "text": "Привет, мир" }
            ]
        });
        let (text, source) = parse_deepl(&deepl).unwrap();
        assert_eq!(text, "Привет, мир");
        assert_eq!(source, "en");

        let yandex = json!({ "code": 200, "lang": "en-ru", "text": ["Привет, мир"] });
        let (text, source) = parse_yandex(&yandex).unwrap();
        assert_eq!(text, "Привет, мир");
        assert_eq!(source, "en");
        assert!(matches!(
            parse_yandex(&json!({ "code": 403 })),
            Err(TranslateError::InvalidKey("Yandex"))
        ));
    }

    #[test]
    fn provider_names_roundtrip() {
        for provider in [
            Provider::Google,
            Provider::MyMemory,
            Provider::DeepL,
            Provider::Yandex,
        ] {
            assert_eq!(Provider::from_name(provider.name()), provider);
            assert!(!provider.label().is_empty());
        }
        assert_eq!(Provider::from_name("unknown"), Provider::Google);
        assert!(Provider::DeepL.needs_key());
        assert!(!Provider::Google.needs_key());
    }
}
