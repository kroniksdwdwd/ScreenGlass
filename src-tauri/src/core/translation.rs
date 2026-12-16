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
    #[error("Translation task failed: {0}")]
    Task(String),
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
    // Never translate a language that is not in the app menu. This applies to
    // the single-block path as well; the multi-line path checks every line.
    if outside_menu(trimmed) {
        return Ok(TranslationOutput {
            text: trimmed.to_string(),
            source_language: "auto".to_string(),
            target_language: target.to_string(),
            chunks: 1,
            duration_ms: started.elapsed().as_millis(),
        });
    }
    // Mixed-language screenshots: Google (and the other providers) detect only
    // one source language for a whole request, so the lines of the other
    // languages are left untranslated. Translate line by line instead; each
    // request then gets its own detection.
    if trimmed.contains('\n') {
        let lines: Vec<String> = trimmed.lines().map(str::to_string).collect();
        let (translated, source) = translate_many_with(provider, api_key, &lines, target).await?;
        return Ok(TranslationOutput {
            text: translated.join("\n").trim().to_string(),
            source_language: source,
            target_language: target.to_string(),
            chunks: lines.iter().filter(|line| !line.trim().is_empty()).count(),
            duration_ms: started.elapsed().as_millis(),
        });
    }
    let chunks = split_text(trimmed, provider.max_chunk());
    // A single short line goes through the same path as the per-line mode, so
    // a leading language label ("Deutsch: ...") is never translated either.
    if !trimmed.contains('\n') && chunks.len() == 1 {
        let (text, source) = translate_line(provider, api_key, trimmed, target).await?;
        return Ok(TranslationOutput {
            text: text.trim().to_string(),
            source_language: supported_language(&source).unwrap_or("auto").to_string(),
            target_language: target.to_string(),
            chunks: 1,
            duration_ms: started.elapsed().as_millis(),
        });
    }
    let mut translated = String::new();
    let mut detected = String::from("auto");

    for chunk in &chunks {
        if chunk.trim().is_empty() {
            translated.push_str(chunk);
            continue;
        }
        let (chunk_text, source) = request(provider, api_key, chunk, target, None).await?;
        if !source.is_empty()
            && !source.eq_ignore_ascii_case("auto")
            && supported_language(&source).is_none()
        {
            // Unsupported source language: keep the original chunk.
            translated.push_str(chunk);
            continue;
        }
        if detected == "auto" {
            if let Some(code) = supported_language(&source) {
                detected = code.to_string();
            }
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

/// Translate a list of OCR lines, keeping their order.
///
/// Every line is sent as its own request. Batching several lines into one
/// request makes the provider detect a single source language for the whole
/// batch — a German or Chinese line mixed with English then comes back
/// untranslated or garbled. One request per line gives each line its own
/// detection. A few requests run in parallel so the panel stays responsive;
/// the per-provider limit keeps the free endpoints from answering 429.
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

    let mut out: Vec<String> = lines.iter().map(|line| line.trim().to_string()).collect();
    let mut succeeded = 0usize;
    let mut first_error: Option<TranslateError> = None;
    if items.len() == 1 {
        let (text, source) = translate_line(provider, api_key, &items[0].1, target).await?;
        out[items[0].0] = text;
        let source = supported_language(&source).unwrap_or("auto").to_string();
        return Ok((out, source));
    }

    let concurrency = match provider {
        Provider::Google => 4,
        Provider::MyMemory => 2,
        Provider::DeepL | Provider::Yandex => 3,
    };
    let key = api_key.to_string();
    let target = target.to_string();
    let mut detected: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    while cursor < items.len() {
        let end = (cursor + concurrency).min(items.len());
        let mut tasks = tokio::task::JoinSet::new();
        for (index, line) in &items[cursor..end] {
            let index = *index;
            let line = line.clone();
            let key = key.clone();
            let target = target.clone();
            tasks.spawn(async move {
                let result = translate_line(provider, &key, &line, &target).await;
                (index, result)
            });
        }
        while let Some(joined) = tasks.join_next().await {
            let (index, result) =
                joined.map_err(|error| TranslateError::Task(error.to_string()))?;
            match result {
                Ok((text, source)) => {
                    out[index] = text;
                    succeeded += 1;
                    if let Some(code) = supported_language(&source) {
                        if !detected.iter().any(|known| known == code) {
                            detected.push(code.to_string());
                        }
                    }
                }
                // One line failing (rate limit, provider hiccup, a language
                // pair the service rejects) must not throw away the
                // translations of every other line. The failed line keeps its
                // original text; the error is only returned when nothing at
                // all could be translated.
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        cursor = end;
    }

    if succeeded == 0 {
        if let Some(error) = first_error {
            return Err(error);
        }
    }

    let source = if detected.is_empty() {
        "auto".to_string()
    } else {
        detected.join("+")
    };
    Ok((out, source))
}

async fn request(
    provider: Provider,
    api_key: &str,
    text: &str,
    target: &str,
    source: Option<&str>,
) -> Result<(String, String), TranslateError> {
    if provider.needs_key() && api_key.trim().is_empty() {
        return Err(TranslateError::MissingKey(provider.label()));
    }
    match provider {
        Provider::Google => request_best(text, target, source).await,
        Provider::MyMemory => request_mymemory(text, target, source).await,
        Provider::DeepL => request_deepl(text, target, api_key, source).await,
        Provider::Yandex => request_yandex(text, target, api_key, source).await,
    }
}

/// Language names in English and in their own script. A line that starts with
/// one of these names and a colon (`Deutsch: Der Bericht`) is a two-column
/// label: the name itself is never translated. Providers happily turn
/// "Deutsch:" into "Герман:" or even the target language's own name, which
/// garbles every language column in the screenshot.
const LANGUAGE_LABELS: &[&str] = &[
    // English names.
    "english",
    "russian",
    "ukrainian",
    "german",
    "french",
    "spanish",
    "italian",
    "portuguese",
    "polish",
    "turkish",
    "chinese",
    "japanese",
    "korean",
    // Cyrillic autonyms and Russian exonyms.
    "английский",
    "русский",
    "украинский",
    "українська",
    "немецкий",
    "французский",
    "испанский",
    "итальянский",
    "португальский",
    "польский",
    "турецкий",
    "китайский",
    "японский",
    "корейский",
    // German.
    "englisch",
    "russisch",
    "ukrainisch",
    "deutsch",
    "französisch",
    "spanisch",
    "italienisch",
    "portugiesisch",
    "polnisch",
    "türkisch",
    "chinesisch",
    "japanisch",
    "koreanisch",
    // French.
    "anglais",
    "russe",
    "ukrainien",
    "allemand",
    "français",
    "espagnol",
    "italien",
    "portugais",
    "polonais",
    "turc",
    "chinois",
    "japonais",
    "coréen",
    // Spanish.
    "inglés",
    "ruso",
    "ucraniano",
    "alemán",
    "francés",
    "español",
    "italiano",
    "portugués",
    "polaco",
    "turco",
    "chino",
    "japonés",
    "coreano",
    // Italian.
    "inglese",
    "russo",
    "tedesco",
    "francese",
    "spagnolo",
    "portoghese",
    "polacco",
    "cinese",
    "giapponese",
    // Portuguese.
    "inglês",
    "alemão",
    "francês",
    "espanhol",
    "português",
    "polonês",
    "chinês",
    "japonês",
    // Polish.
    "angielski",
    "rosyjski",
    "ukraiński",
    "niemiecki",
    "francuski",
    "hiszpański",
    "włoski",
    "portugalski",
    "polski",
    "turecki",
    "chiński",
    "japoński",
    "koreański",
    // Turkish.
    "ingilizce",
    "almanca",
    "fransızca",
    "ispanyolca",
    "italyanca",
    "portekizce",
    "lehçe",
    "türkçe",
    "çince",
    "japonca",
    "korece",
    "rusça",
    // Chinese.
    "中文",
    "汉语",
    "漢語",
    "简体中文",
    "繁體中文",
    "中国语",
    "中國語",
    "英语",
    "英語",
    "俄语",
    "俄語",
    "日语",
    "日語",
    "韩语",
    "韓語",
    "德语",
    "德語",
    "法语",
    "法語",
    "西班牙语",
    "西班牙語",
    "意大利语",
    "意大利語",
    "葡萄牙语",
    "葡萄牙語",
    "波兰语",
    "波蘭語",
    "土耳其语",
    "土耳其語",
    "乌克兰语",
    "烏克蘭語",
    // Japanese.
    "日本語",
    "中国語",
    "ロシア語",
    "韓国語",
    "ドイツ語",
    "フランス語",
    "スペイン語",
    "イタリア語",
    "ポルトガル語",
    "ポーランド語",
    "トルコ語",
    "ウクライナ語",
    // Korean.
    "한국어",
    "조선어",
    "영어",
    "러시아어",
    "중국어",
    "일본어",
    "독일어",
    "프랑스어",
    "스페인어",
    "이탈리아어",
    "포르투갈어",
    "폴란드어",
    "터키어",
    "우크라이나어",
];

/// Normalise a language name for comparison: lowercase letters only, so
/// "Deutsch", "DEUTSCH:" and Turkish "İngilizce" (dotted capital I) all match.
fn label_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphabetic())
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphabetic())
        .collect()
}

/// Split `English: The report is ready.` into the label (`English:`) and the
/// body. Only real language names count as labels, so an ordinary sentence
/// with a colon is left untouched and translated as a whole.
fn split_language_label(line: &str) -> Option<(&str, &str)> {
    let start = line.trim_start();
    let mut chars = 0usize;
    let mut colon = None;
    for (index, ch) in start.char_indices() {
        match ch {
            ':' | '：' => {
                colon = Some(index + ch.len_utf8());
                break;
            }
            ',' | '.' | '!' | '?' | ';' => return None,
            _ => {}
        }
        chars += 1;
        if chars > 24 {
            return None;
        }
    }
    let colon = colon?;
    let prefix = start[..colon].trim_end();
    let label = prefix.trim_end_matches([':', '：']).trim();
    // "English (US)" and "Deutsch*" are still the same language name.
    let label = match label.split_once('(') {
        Some((head, tail)) if tail.ends_with(')') && !head.trim().is_empty() => head.trim(),
        _ => label,
    };
    let label = label.trim_end_matches(['*', '•', '-', '—']).trim();
    if label.is_empty() {
        return None;
    }
    if !LANGUAGE_LABELS
        .iter()
        .any(|known| label_key(known) == label_key(label))
    {
        return None;
    }
    Some((prefix, start[colon..].trim()))
}

/// Translate one line, telling the provider its source language when the
/// offline detector (whatlang + script analysis) is confident. An explicit
/// source avoids the provider guessing wrong on short or mixed-language lines.
async fn translate_line(
    provider: Provider,
    api_key: &str,
    line: &str,
    target: &str,
) -> Result<(String, String), TranslateError> {
    // A language name in front of a colon is a label, not content. Keep it
    // exactly as written and translate only the text behind it.
    if let Some((prefix, body)) = split_language_label(line) {
        if body.trim().is_empty() {
            return Ok((line.to_string(), "auto".to_string()));
        }
        let (translated, source) = translate_body(provider, api_key, body, target).await?;
        if translated.trim() == body.trim() {
            return Ok((line.to_string(), source));
        }
        // Chinese and Japanese write the colon as `：` with no space after it.
        if prefix.ends_with('：') {
            return Ok((format!("{prefix}{translated}"), source));
        }
        return Ok((format!("{prefix} {translated}"), source));
    }
    translate_body(provider, api_key, line, target).await
}

/// Translate the content of one line without interpreting language labels.
async fn translate_body(
    provider: Provider,
    api_key: &str,
    line: &str,
    target: &str,
) -> Result<(String, String), TranslateError> {
    let detected = detect_source(line);
    if let Some(source) = detected {
        if same_language(source, target) {
            return Ok((line.to_string(), source.to_string()));
        }
    }
    // Languages that are not offered in the app menu are never translated:
    // the line is returned exactly as recognised. This keeps the promise that
    // ScreenGlass only handles the languages listed in its menu instead of
    // producing half-guessed translations for everything else.
    if outside_menu(line) {
        return Ok((line.to_string(), "auto".to_string()));
    }
    let (text, source) = request(provider, api_key, line, target, detected).await?;
    // The provider is the final judge: if it says the source is a language the
    // app does not offer, keep the original line instead of a translation.
    if !source.is_empty()
        && !source.eq_ignore_ascii_case("auto")
        && supported_language(&source).is_none()
    {
        return Ok((line.to_string(), "auto".to_string()));
    }
    Ok((text, source))
}

/// True when the line is clearly written in a language that the app does not
/// offer. Short, mixed or uncertain lines return `false`, so they still go to
/// the provider (which may detect one of the supported languages).
pub fn outside_menu(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 4 {
        return false;
    }
    // Scripts that no menu language uses. A line dominated by one of them is
    // not translated even if `whatlang` happens to guess a nearby language.
    let mut unsupported_script = 0usize;
    let mut supported_script = 0usize;
    for c in text.chars() {
        let u = c as u32;
        match u {
            // Greek, Hebrew, Arabic, Syriac, Thaana, Devanagari and the other
            // Indic scripts, Thai, Lao, Tibetan, Myanmar, Georgian, Armenian.
            0x0370..=0x03FF
            | 0x0590..=0x05FF
            | 0x0600..=0x06FF
            | 0x0700..=0x074F
            | 0x0750..=0x077F
            | 0x0780..=0x07BF
            | 0x0900..=0x0DFF
            | 0x0E00..=0x0E7F
            | 0x0E80..=0x0EFF
            | 0x0F00..=0x0FFF
            | 0x1000..=0x109F
            | 0x10A0..=0x10FF
            | 0x1200..=0x137F
            | 0x13A0..=0x13FF
            | 0x1400..=0x167F
            | 0x1780..=0x17FF
            | 0x1800..=0x18AF
            | 0x1E00..=0x1EFF => unsupported_script += 1,
            _ if c.is_alphabetic() => supported_script += 1,
            _ => {}
        }
    }
    if unsupported_script * 3 >= letters {
        return true;
    }
    if supported_script == 0 {
        return false;
    }
    // Latin/Cyrillic lines can still be Dutch, Swedish, Czech and so on. Trust
    // the offline detector only when it is confident and the code is outside
    // the menu.
    if letters >= 8 {
        if let Some(info) = whatlang::detect(text) {
            if info.confidence() >= 0.35 && whatlang_code(info.lang().code()).is_none() {
                return true;
            }
        }
    }
    false
}

fn same_language(a: &str, b: &str) -> bool {
    let a = a.to_lowercase();
    let b = b.to_lowercase();
    if a.starts_with("zh") || b.starts_with("zh") {
        a == b
    } else {
        a.split(['-', '_']).next() == b.split(['-', '_']).next()
    }
}

/// Only languages offered in the app menu are reported as the detected source.
/// Providers may return `bg`, `ca`, `nl` and so on; those are not supported by
/// the UI, so they are collapsed to `auto` instead of being shown.
fn supported_language(code: &str) -> Option<&'static str> {
    let base = code
        .trim()
        .to_lowercase()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_string();
    Some(match base.as_str() {
        "en" | "eng" => "en",
        "ru" | "rus" => "ru",
        "uk" | "ukr" => "uk",
        "de" | "deu" => "de",
        "fr" | "fra" => "fr",
        "es" | "spa" => "es",
        "it" | "ita" => "it",
        "pt" | "por" => "pt",
        "pl" | "pol" => "pl",
        "tr" | "tur" => "tr",
        "zh" | "cmn" | "zho" => "zh-CN",
        "ja" | "jpn" => "ja",
        "ko" | "kor" => "ko",
        _ => return None,
    })
}

/// Offline source-language detection for one line. Returns a translation code
/// (`en`, `ru`, `zh-CN`, ...) only when the evidence is clear; mixed lines
/// return `None` so the provider decides itself.
pub fn detect_source(text: &str) -> Option<&'static str> {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 3 {
        return None;
    }

    // Script shares: used to reject mixed lines and to identify non-Latin text.
    let mut cyrillic = 0usize;
    let mut han = 0usize;
    let mut kana = 0usize;
    let mut hangul = 0usize;
    let mut latin = 0usize;
    for c in text.chars() {
        let u = c as u32;
        match u {
            0x0400..=0x052F => cyrillic += 1,
            0x3040..=0x30FF => kana += 1,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF => han += 1,
            0x1100..=0x11FF | 0xAC00..=0xD7AF => hangul += 1,
            _ if c.is_ascii_alphabetic() => latin += 1,
            _ => {}
        }
    }
    let total = cyrillic + han + kana + hangul + latin;
    if total == 0 {
        return None;
    }
    let dominant = cyrillic.max(han).max(kana).max(hangul).max(latin);
    if dominant * 4 < total * 3 {
        // Mixed script line (e.g. "3. Español — про еду"): let the service detect.
        return None;
    }

    if letters >= 8 {
        if let Some(info) = whatlang::detect(text) {
            // Confidence is lower on single short sentences, so 0.35 is the
            // bar; below that the line is left to the provider.
            if info.confidence() >= 0.35 {
                if let Some(code) = whatlang_code(info.lang().code()) {
                    return Some(code);
                }
            }
        }
    }

    // Short or uncertain lines: a clear non-Latin script is enough.
    if hangul * 4 >= total * 3 {
        return Some("ko");
    }
    if kana > 0 && (kana + han) * 4 >= total * 3 {
        return Some("ja");
    }
    if han * 4 >= total * 3 {
        return Some("zh-CN");
    }
    if cyrillic * 4 >= total * 3 {
        if text
            .chars()
            .any(|c| matches!(c, 'і' | 'ї' | 'є' | 'ґ' | 'І' | 'Ї' | 'Є' | 'Ґ'))
        {
            return Some("uk");
        }
        return Some("ru");
    }
    None
}

fn whatlang_code(code: &str) -> Option<&'static str> {
    // Only languages offered in the app menu are ever reported as detected.
    Some(match code {
        "eng" => "en",
        "rus" => "ru",
        "ukr" => "uk",
        "deu" => "de",
        "fra" => "fr",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "pol" => "pl",
        "tur" => "tr",
        "cmn" => "zh-CN",
        "jpn" => "ja",
        "kor" => "ko",
        _ => return None,
    })
}

async fn request_google(
    text: &str,
    target: &str,
    source: Option<&str>,
) -> Result<(String, String), TranslateError> {
    let source = source.unwrap_or("auto");
    let response = client()
        .get(ENDPOINT)
        .query(&[
            ("client", "gtx"),
            ("sl", source),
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

async fn request_clients5(
    text: &str,
    target: &str,
    source: Option<&str>,
) -> Result<(String, String), TranslateError> {
    let source = source.unwrap_or("auto");
    let response = client()
        .get(FALLBACK_ENDPOINT)
        .query(&[
            ("client", "dict-chrome-ex"),
            ("sl", source),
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
async fn request_best(
    text: &str,
    target: &str,
    source: Option<&str>,
) -> Result<(String, String), TranslateError> {
    match request_google(text, target, source).await {
        Ok(result) => Ok(result),
        Err(primary) => match request_clients5(text, target, source).await {
            Ok(result) => Ok(result),
            Err(TranslateError::RateLimited) => Err(TranslateError::RateLimited),
            Err(_) => Err(primary),
        },
    }
}

/// Parse the `clients5` payload: `[["text","en"]]` or `[["a","en"],["b","en"]]`.
pub fn parse_clients5(json: &Value) -> Result<(String, String), TranslateError> {
    let first = json.get(0).ok_or(TranslateError::Parse)?;
    let nested = first.get(0).map(|value| value.is_array()).unwrap_or(false);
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

async fn request_mymemory(
    text: &str,
    target: &str,
    source: Option<&str>,
) -> Result<(String, String), TranslateError> {
    let source = source.unwrap_or("autodetect");
    let langpair = format!("{source}|{target}");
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
    source: Option<&str>,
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
    let mut form: Vec<(&str, String)> = vec![("text", text.to_string()), ("target_lang", lang)];
    if let Some(source) = source {
        form.push(("source_lang", deepl_source(source)));
    }
    let response = client()
        .post(endpoint)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("DeepL-Auth-Key {key}"),
        )
        .form(&form)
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
    source: Option<&str>,
) -> Result<(String, String), TranslateError> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(TranslateError::MissingKey("Yandex"));
    }
    let lang = match source {
        Some(source) => format!("{}-{}", yandex_lang(source), yandex_lang(target)),
        None => yandex_lang(target),
    };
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

/// DeepL expects plain source codes (`EN`, `PT`, `ZH`, `RU`, ...).
fn deepl_source(source: &str) -> String {
    match source.to_lowercase().as_str() {
        "en" | "en-us" | "en-gb" => "EN".to_string(),
        "pt" | "pt-pt" | "pt-br" => "PT".to_string(),
        "zh" | "zh-cn" | "zh-tw" => "ZH".to_string(),
        other => other.split('-').next().unwrap_or(other).to_uppercase(),
    }
}

fn yandex_lang(target: &str) -> String {
    match target.to_lowercase().as_str() {
        "zh-cn" | "zh-tw" | "zh" => "zh".to_string(),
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
    fn detects_source_language_offline() {
        assert_eq!(
            detect_source("Сегодня утром шёл дождь, но к обеду небо прояснилось."),
            Some("ru")
        );
        assert_eq!(
            detect_source("Artificial intelligence is changing the way we work."),
            Some("en")
        );
        assert_eq!(
            detect_source("La paella es un plato tradicional de Valencia."),
            Some("es")
        );
        assert_eq!(
            detect_source("Paris est la capitale de la France."),
            Some("fr")
        );
        assert_eq!(detect_source("Привет"), Some("ru"));
        assert_eq!(detect_source("你好世界"), Some("zh-CN"));
        // Mixed lines are left to the provider.
        assert_eq!(detect_source("3. Español — про еду"), None);
    }

    #[test]
    fn recognises_languages_outside_the_menu() {
        assert!(outside_menu(
            "De kat zit op de mat en kijkt naar de vogels."
        ));
        assert!(outside_menu(
            "Αυτό είναι ένα ελληνικό κείμενο που δεν μεταφράζεται."
        ));
        assert!(outside_menu("هذا نص عربي لا يوجد في قائمة اللغات."));
        assert!(outside_menu("זהו טקסט עברי שאינו מופיע ברשימת השפות."));
        assert!(outside_menu("นี่คือข้อความภาษาไทยที่ไม่อยู่ในรายการภาษา"));
        assert!(outside_menu(
            "Umělá inteligence mění způsob, jakým pracujeme."
        ));
        // Every menu language must keep working.
        for text in [
            "Artificial intelligence is changing the way we work.",
            "Сегодня утром шёл дождь, но к обеду небо прояснилось.",
            "Сьогодні вранці йшов дощ, але до обіду небо прояснилося.",
            "Künstliche Intelligenz verändert die Art und Weise, wie wir arbeiten.",
            "L'intelligence artificielle change notre façon de travailler.",
            "La inteligencia artificial está cambiando nuestra forma de trabajar.",
            "L'intelligenza artificiale sta cambiando il nostro modo di lavorare.",
            "A inteligência artificial está a mudar a forma como trabalhamos.",
            "Sztuczna inteligencja zmienia sposób, w jaki pracujemy.",
            "Yapay zeka çalışma şeklimizi değiştiriyor.",
            "人工智能正在改变我们的工作方式。",
            "人工知能は私たちの働き方を変えています。",
            "인공지능은 우리가 일하는 방식을 바꾸고 있습니다.",
        ] {
            assert!(!outside_menu(text), "menu language was skipped: {text}");
        }
    }

    #[tokio::test]
    async fn unsupported_language_is_returned_unchanged() {
        let line = "Αυτό είναι ένα ελληνικό κείμενο που δεν μεταφράζεται.";
        let (text, source) = translate_line(Provider::Google, "", line, "ru")
            .await
            .unwrap();
        assert_eq!(text, line);
        assert_eq!(source, "auto");
    }

    #[test]
    fn keeps_language_labels_out_of_translation() {
        assert_eq!(
            split_language_label("English: The report is ready for review."),
            Some(("English:", "The report is ready for review."))
        );
        assert_eq!(
            split_language_label("Deutsch: Der Bericht ist bereit zur Prüfung."),
            Some(("Deutsch:", "Der Bericht ist bereit zur Prüfung."))
        );
        assert_eq!(
            split_language_label("中文：报告已准备好审核。"),
            Some(("中文：", "报告已准备好审核。"))
        );
        assert_eq!(
            split_language_label("한국어: 보고서 검토 준비가 완료되었습니다."),
            Some(("한국어:", "보고서 검토 준비가 완료되었습니다."))
        );
        assert_eq!(
            split_language_label("Türkçe: Rapor incelemeye hazır."),
            Some(("Türkçe:", "Rapor incelemeye hazır."))
        );
        // Ordinal list items and ordinary sentences are not labels.
        assert_eq!(split_language_label("12. Español — про еду"), None);
        assert_eq!(split_language_label("Note: this is not a language."), None);
        assert_eq!(split_language_label("Hello: this is a sentence."), None);
        assert_eq!(
            split_language_label("Русский: Отчёт готов."),
            Some(("Русский:", "Отчёт готов."))
        );
    }

    #[tokio::test]
    async fn label_only_line_is_not_translated() {
        let (text, source) = translate_line(Provider::Google, "", "Deutsch:", "ru")
            .await
            .unwrap();
        assert_eq!(text, "Deutsch:");
        assert_eq!(source, "auto");
    }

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
