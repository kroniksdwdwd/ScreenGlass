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
    /// True when the local engine returned text but the image contains whole
    /// text bands it could not read (usually a missing language pack). The
    /// overlay then retries with the bundled offline engine.
    #[serde(default)]
    pub partial: bool,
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

/// One recognised line from any OCR engine pass. Windows can run several
/// language engines over the same image; these are merged back into one
/// ordered result.
#[derive(Debug, Clone)]
pub struct OcrLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub language: String,
    /// Word boxes from the engine. They let the merge pick the best reading of
    /// each word instead of the whole line: a Cyrillic engine reads Latin with
    /// lookalike letters, a Latin engine cannot read Cyrillic at all, so the
    /// correct text is a mix of both.
    pub words: Vec<OcrWord>,
}

#[derive(Debug, Clone)]
pub struct OcrWord {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

fn line_score(line: &OcrLine) -> usize {
    let letters = line
        .text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .count();
    let script = dominant_script(&line.text);
    let purity = script_purity(&line.text, script);
    let script_matches = script
        .map(|script| {
            language_scripts(&line.language)
                .iter()
                .any(|known| *known == script)
        })
        .unwrap_or(false);
    let non_latin = matches!(script, Some(script) if script != Script::Latin);
    let engine = base_code(&line.language);

    let mut score = letters;
    // Words written in the engine's own non-Latin script are the strongest
    // evidence: only an engine that knows Cyrillic/Chinese/... can produce them.
    // Mixed lines ("English — про технологии") are scored by these words, not
    // by the whole line, so the Russian pass wins even though the line also
    // contains Latin text.
    let evidence = native_evidence(&line.text, &engine);
    if evidence > 0 {
        score += 2000 + evidence * 20;
    } else if script_matches && non_latin && purity >= 0.9 {
        // Short native lines (a single word) are below the detector's reliable
        // length; a pure non-Latin script still beats lookalike Latin output.
        score += 1800;
    } else if script_matches && !non_latin {
        let confidence = whatlang_confidence(&line.text, &engine).unwrap_or(0.0);
        score += if confidence >= 0.5 { 1500 } else { 500 };
    }
    score
}

/// Count letters that form runs of at least three characters in the engine's
/// own non-Latin script. Only an engine that knows the script can produce such
/// runs, so they are strong evidence even inside an otherwise Latin line.
/// Short lookalike fragments ("Не" from "Hello") never qualify.
fn native_evidence(text: &str, engine_base: &str) -> usize {
    let scripts = language_scripts(engine_base);
    if scripts.iter().all(|script| *script == Script::Latin) {
        return 0;
    }
    let mut evidence = 0usize;
    let mut run = String::new();
    let mut run_script: Option<Script> = None;

    fn flush(
        run: &mut String,
        run_script: &mut Option<Script>,
        scripts: &[Script],
        evidence: &mut usize,
    ) {
        if let Some(script) = *run_script {
            let length = run.chars().count();
            if script != Script::Latin && scripts.contains(&script) && length >= 3 {
                *evidence += length;
            }
        }
        run.clear();
        *run_script = None;
    }

    for c in text.chars() {
        match script_of_char(c) {
            Some(script) => {
                if run_script == Some(script) {
                    run.push(c);
                } else {
                    flush(&mut run, &mut run_script, scripts, &mut evidence);
                    run.push(c);
                    run_script = Some(script);
                }
            }
            None => {
                flush(&mut run, &mut run_script, scripts, &mut evidence);
            }
        }
    }
    flush(&mut run, &mut run_script, scripts, &mut evidence);
    evidence
}

/// Confident probability that `text` is written in `engine`'s base language.
fn whatlang_confidence(text: &str, engine_base: &str) -> Option<f64> {
    let info = whatlang::detect(text)?;
    if base_code(info.lang().code()) == engine_base {
        Some(info.confidence())
    } else {
        None
    }
}

/// Normalise OCR language tags (`ru-RU`, `zh-Hans`, `chi_sim`, whatlang ISO
/// 639-3 codes) to a short language code.
fn base_code(tag: &str) -> String {
    let lower = tag.trim().to_lowercase();
    // Tesseract uses underscore codes (`chi_sim`), so check those before
    // splitting a BCP-47 tag on `-`/`_`.
    let base = match lower.as_str() {
        "chi_sim" | "chi_tra" => lower.as_str(),
        _ => lower.split(['-', '_']).next().unwrap_or(""),
    };
    let mapped = match base {
        "chi_sim" | "chi_tra" | "cmn" | "zho" => "zh",
        "jpn" => "ja",
        "kor" => "ko",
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
        "nld" | "dut" => "nl",
        "swe" => "sv",
        "dan" => "da",
        "fin" => "fi",
        "ces" | "cze" => "cs",
        "hun" => "hu",
        "ron" | "rum" => "ro",
        "bul" => "bg",
        "ell" | "gre" => "el",
        "hrv" => "hr",
        "slv" => "sl",
        "tha" => "th",
        "vie" => "vi",
        "ara" | "arb" => "ar",
        "heb" | "iw" => "he",
        other => other,
    };
    mapped.to_string()
}

/// Map any engine tag (`en-US`, `zh-Hans`, `chi_sim`, whatlang ISO codes) to
/// the language code used by the app menu. Languages that are not in the menu
/// are not reported as detected at all.
pub fn canonical_language(tag: &str) -> Option<&'static str> {
    Some(match base_code(tag).as_str() {
        "en" => "en",
        "ru" => "ru",
        "uk" => "uk",
        "de" => "de",
        "fr" => "fr",
        "es" => "es",
        "it" => "it",
        "pt" => "pt",
        "pl" => "pl",
        "tr" => "tr",
        "zh" => "zh-CN",
        "ja" => "ja",
        "ko" => "ko",
        _ => return None,
    })
}

/// Detected language for a block of recognised text, restricted to the
/// languages offered by the app. Mixed screenshots report every language that
/// was found, joined with `+` (`en+zh-CN`).
pub fn language_of_text(text: &str) -> String {
    let mut languages: Vec<&'static str> = Vec::new();
    for line in text.lines() {
        if let Some(code) = crate::core::translation::detect_source(line.trim()) {
            if let Some(code) = canonical_language(code) {
                if !languages.contains(&code) {
                    languages.push(code);
                }
            }
        }
    }
    if languages.is_empty() {
        "auto".to_string()
    } else {
        languages.join("+")
    }
}

fn script_purity(text: &str, script: Option<Script>) -> f32 {
    let Some(script) = script else {
        return 0.0;
    };
    let mut total = 0usize;
    let mut matching = 0usize;
    for c in text.chars() {
        if let Some(found) = script_of_char(c) {
            total += 1;
            if found == script {
                matching += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        matching as f32 / total as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Latin,
    Cyrillic,
    Greek,
    Han,
    Kana,
    Hangul,
    Arabic,
    Hebrew,
    Thai,
    Devanagari,
}

const SCRIPTS: [Script; 10] = [
    Script::Latin,
    Script::Cyrillic,
    Script::Greek,
    Script::Han,
    Script::Kana,
    Script::Hangul,
    Script::Arabic,
    Script::Hebrew,
    Script::Thai,
    Script::Devanagari,
];

fn script_of_char(c: char) -> Option<Script> {
    Some(match c as u32 {
        0x0041..=0x005A | 0x0061..=0x007A | 0x00C0..=0x024F | 0x1E00..=0x1EFF
        | 0x2C60..=0x2C7F | 0xA720..=0xA7FF => Script::Latin,
        0x0370..=0x03FF | 0x1F00..=0x1FFF => Script::Greek,
        0x0400..=0x052F => Script::Cyrillic,
        0x0590..=0x05FF => Script::Hebrew,
        0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => Script::Arabic,
        0x0900..=0x097F => Script::Devanagari,
        0x0E00..=0x0E7F => Script::Thai,
        0x3040..=0x30FF | 0x31F0..=0x31FF => Script::Kana,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => Script::Hangul,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF => Script::Han,
        _ => return None,
    })
}

fn dominant_script(text: &str) -> Option<Script> {
    let mut best: Option<Script> = None;
    let mut best_count = 0usize;
    for script in SCRIPTS {
        let count = text
            .chars()
            .filter(|c| script_of_char(*c) == Some(script))
            .count();
        if count > best_count {
            best = Some(script);
            best_count = count;
        }
    }
    best
}

/// Scripts a language can produce. `auto`/unknown tags return an empty list so
/// they never get the trust bonus.
fn language_scripts(tag: &str) -> &'static [Script] {
    const LATIN: &[Script] = &[Script::Latin];
    const CYRILLIC: &[Script] = &[Script::Cyrillic];
    const HAN: &[Script] = &[Script::Han];
    const JAPANESE: &[Script] = &[Script::Han, Script::Kana];
    const HANGUL: &[Script] = &[Script::Hangul];
    const ARABIC: &[Script] = &[Script::Arabic];
    const HEBREW: &[Script] = &[Script::Hebrew];
    const GREEK: &[Script] = &[Script::Greek];
    const THAI: &[Script] = &[Script::Thai];
    const DEVANAGARI: &[Script] = &[Script::Devanagari];

    let base = tag
        .split(['-', '_'])
        .next()
        .unwrap_or(tag)
        .to_lowercase();
    match base.as_str() {
        "en" | "eng" | "de" | "deu" | "fr" | "fra" | "es" | "spa" | "it" | "ita" | "pt"
        | "por" | "pl" | "pol" | "tr" | "tur" | "nl" | "sv" | "da" | "nb" | "fi" | "cs" | "sk"
        | "hu" | "ro" | "hr" | "sl" | "lt" | "lv" | "et" | "id" | "ms" | "vi" | "az" | "uz"
        | "ca" | "gl" | "eu" | "sq" | "cy" | "ga" | "is" | "mt" | "af" | "sw" => LATIN,
        "ru" | "rus" | "uk" | "ukr" | "bg" | "sr" | "mk" | "be" | "kk" | "ky" | "mn" | "tg" => {
            CYRILLIC
        }
        "zh" | "chi_sim" | "chi_tra" => HAN,
        "ja" | "jpn" => JAPANESE,
        "ko" | "kor" => HANGUL,
        "ar" | "fa" | "ur" | "ps" => ARABIC,
        "he" | "iw" | "yi" => HEBREW,
        "el" => GREEK,
        "th" => THAI,
        "hi" | "mr" | "ne" | "sa" => DEVANAGARI,
        _ => &[],
    }
}

/// Intersection over the smaller box. Lines from different engines have
/// slightly different boxes, so a plain IoU would miss duplicates.
fn overlap_ratio(a: &OcrLine, b: &OcrLine) -> f32 {
    box_overlap(
        (a.x, a.y, a.width, a.height),
        (b.x, b.y, b.width, b.height),
    )
}

fn box_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> f32 {
    let left = a.0.max(b.0);
    let top = a.1.max(b.1);
    let right = (a.0 + a.2).min(b.0 + b.2);
    let bottom = (a.1 + a.3).min(b.1 + b.3);
    if right <= left || bottom <= top {
        return 0.0;
    }
    let intersection = (right - left) * (bottom - top);
    let smaller = (a.2 * a.3).min(b.2 * b.3);
    if smaller <= 0.0 {
        0.0
    } else {
        intersection / smaller
    }
}

fn script_share(text: &str, script: Script) -> f32 {
    let mut total = 0usize;
    let mut matching = 0usize;
    for c in text.chars() {
        if let Some(found) = script_of_char(c) {
            total += 1;
            if found == script {
                matching += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        matching as f32 / total as f32
    }
}

/// Merge line candidates from every language pass.
///
/// Overlapping boxes are the same visual line. When the passes also report
/// word boxes (Windows), the line is rebuilt word by word: each word is taken
/// from the pass that reads its script best. A line like
/// `3. Español — про еду` therefore keeps the Spanish title from the Spanish
/// pass (accents intact) and the Russian tail from the Russian pass, instead of
/// letting one engine rewrite the whole line.
pub fn merge_language_lines(mut lines: Vec<OcrLine>) -> (Vec<OcrLine>, String) {
    lines.retain(|line| !line.text.trim().is_empty() && line.width > 1.0 && line.height > 1.0);
    lines.sort_by(|a, b| {
        line_score(b)
            .cmp(&line_score(a))
            .then_with(|| b.text.chars().count().cmp(&a.text.chars().count()))
    });

    let mut clusters: Vec<Vec<OcrLine>> = Vec::new();
    for line in lines {
        let mut placed = false;
        for cluster in clusters.iter_mut() {
            if cluster
                .iter()
                .any(|member| overlap_ratio(&line, member) > 0.55)
            {
                cluster.push(line.clone());
                placed = true;
                break;
            }
        }
        if !placed {
            clusters.push(vec![line]);
        }
    }

    let mut kept: Vec<OcrLine> = clusters.into_iter().map(merge_cluster).collect();
    kept.sort_by(|a, b| {
        let ay = (a.y / 8.0).round() as i64;
        let by = (b.y / 8.0).round() as i64;
        ay.cmp(&by)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut languages: Vec<String> = Vec::new();
    for line in &kept {
        for part in line.language.split('+') {
            let Some(language) = canonical_language(part) else {
                continue;
            };
            if !languages.iter().any(|l| l == language) {
                languages.push(language.to_string());
            }
        }
    }
    let language = match languages.len() {
        0 => "auto".to_string(),
        1 => languages.remove(0),
        _ => languages.join("+"),
    };
    (kept, language)
}

fn merge_cluster(mut members: Vec<OcrLine>) -> OcrLine {
    let best = members.remove(0);
    if members.is_empty() {
        return best;
    }
    let mut all = vec![best.clone()];
    all.append(&mut members);
    if all.iter().any(|member| member.words.is_empty()) {
        // No word boxes (tests, other platforms): keep the highest-scoring line.
        return best;
    }

    struct Slot {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        rank: (u8, i64, i64, i64, i64),
        member: usize,
        word: OcrWord,
    }

    let mut slots: Vec<Slot> = Vec::new();
    for (member_index, member) in all.iter().enumerate() {
        for word in &member.words {
            if word.text.trim().is_empty() || word.width <= 0.0 || word.height <= 0.0 {
                continue;
            }
            let rank = word_rank(word, member);
            let slot = slots.iter_mut().find(|slot| {
                box_overlap(
                    (slot.x, slot.y, slot.width, slot.height),
                    (word.x, word.y, word.width, word.height),
                ) > 0.35
            });
            match slot {
                Some(slot) => {
                    if rank > slot.rank {
                        slot.rank = rank;
                        slot.member = member_index;
                        slot.word = word.clone();
                        slot.x = word.x;
                        slot.y = word.y;
                        slot.width = word.width;
                        slot.height = word.height;
                    }
                }
                None => slots.push(Slot {
                    rank,
                    member: member_index,
                    word: word.clone(),
                    x: word.x,
                    y: word.y,
                    width: word.width,
                    height: word.height,
                }),
            }
        }
    }

    if slots.is_empty() {
        return best;
    }
    slots.sort_by(|a, b| {
        a.x.partial_cmp(&b.x)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut text = String::new();
    let mut chosen_words: Vec<OcrWord> = Vec::new();
    let mut languages: Vec<String> = Vec::new();
    for slot in &slots {
        let token = slot.word.text.trim();
        if text.is_empty() {
            text.push_str(token);
        } else if needs_space(&text, token) {
            text.push(' ');
            text.push_str(token);
        } else {
            text.push_str(token);
        }
        if let Some(language) = canonical_language(&all[slot.member].language) {
            if !languages.iter().any(|l| l == language) {
                languages.push(language.to_string());
            }
        }
        chosen_words.push(slot.word.clone());
    }

    let left = all.iter().map(|member| member.x).fold(f32::MAX, f32::min);
    let top = all.iter().map(|member| member.y).fold(f32::MAX, f32::min);
    let right = all
        .iter()
        .map(|member| member.x + member.width)
        .fold(f32::MIN, f32::max);
    let bottom = all
        .iter()
        .map(|member| member.y + member.height)
        .fold(f32::MIN, f32::max);

    OcrLine {
        text,
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
        language: if languages.is_empty() {
            best.language.clone()
        } else {
            languages.join("+")
        },
        words: chosen_words,
    }
}

/// Rank a word inside its line. Category 2 is a word in the engine's own
/// non-Latin script from a line that genuinely contains it; category 1 is Latin
/// text from a mostly-Latin line (a Cyrillic engine still reads Latin, but with
/// lookalike mistakes); category 0 is punctuation or an unreliable reading.
fn word_rank(word: &OcrWord, member: &OcrLine) -> (u8, i64, i64, i64, i64) {
    let script = dominant_script(&word.text);
    let purity = (script_purity(&word.text, script) * 1000.0) as i64;
    let length = word.text.chars().count() as i64;
    let anomaly = case_anomaly(&word.text) as i64;
    match script {
        Some(script) if script != Script::Latin => {
            let share = script_share(&member.text, script);
            if share >= 0.2 {
                (2, -anomaly, (share * 1000.0) as i64, purity, length)
            } else {
                (0, -anomaly, 0, purity, length)
            }
        }
        Some(_) => {
            let share = script_share(&member.text, Script::Latin);
            if share >= 0.3 {
                (1, -anomaly, (share * 1000.0) as i64, purity, length)
            } else {
                (0, -anomaly, 0, purity, length)
            }
        }
        None => (0, 0, 0, 0, length),
    }
}

/// Uppercase letters surrounded by lowercase ones ("paeIIa", "carefuI") are a
/// classic OCR l/I confusion, not real words.
fn case_anomaly(text: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut count = 0;
    for (index, c) in chars.iter().enumerate() {
        if !c.is_uppercase() {
            continue;
        }
        let previous_lower = index > 0 && chars[index - 1].is_lowercase();
        let next_lower = index + 1 < chars.len() && chars[index + 1].is_lowercase();
        if previous_lower || next_lower {
            count += 1;
        }
    }
    count
}

fn is_cjk_char(c: char) -> bool {
    matches!(
        script_of_char(c),
        Some(Script::Han | Script::Kana | Script::Hangul)
    )
}

fn needs_space(previous: &str, next: &str) -> bool {
    if next.starts_with(|c: char| {
        matches!(
            c,
            '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '}' | '%' | '»' | '”' | '…'
        )
    }) {
        return false;
    }
    if previous.ends_with(['(', '[', '{', '«', '“']) {
        return false;
    }
    let previous_cjk = previous.chars().last().map(is_cjk_char).unwrap_or(false);
    let next_cjk = next.chars().next().map(is_cjk_char).unwrap_or(false);
    !(previous_cjk && next_cjk)
}

/// Result of the text-band projection: how many text rows the image seems to
/// contain, and how many of them no recognised line covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BandReport {
    pub total: usize,
    pub missed: usize,
}

/// Count text bands in the image that no recognised line covers.
///
/// The Windows engine only sees the language packs that are installed. If the
/// screenshot contains Chinese but the machine only has English and Russian,
/// the engine silently skips those lines and still returns the Latin/Cyrillic
/// ones, so a plain "is the result empty?" check never notices. A projection
/// profile finds horizontal text rows; lines that no OCR box covers are
/// missing text. The caller can then retry through the fallback.
pub fn text_band_report(img: &RgbaImage, regions: &[OcrRegion]) -> BandReport {
    if regions.is_empty() || img.width() < 16 || img.height() < 16 {
        return BandReport::default();
    }
    let scaled = drawing::resize_max(img, 900, 900);
    let sw = scaled.width() as usize;
    let sh = scaled.height() as usize;
    if sw < 16 || sh < 16 {
        return BandReport::default();
    }

    let mut ink = vec![0usize; sh];
    for (y, row) in ink.iter_mut().enumerate() {
        let mut histogram = [0usize; 256];
        for x in 0..sw {
            let pixel = scaled.get_pixel(x as u32, y as u32);
            let luma = (pixel[0] as usize * 299 + pixel[1] as usize * 587 + pixel[2] as usize * 114)
                / 1000;
            histogram[luma.min(255)] += 1;
        }
        let mut accumulated = 0usize;
        let mut median = 0usize;
        for (value, count) in histogram.iter().enumerate() {
            accumulated += *count;
            if accumulated * 2 >= sw {
                median = value;
                break;
            }
        }
        for x in 0..sw {
            let pixel = scaled.get_pixel(x as u32, y as u32);
            let luma = (pixel[0] as isize * 299 + pixel[1] as isize * 587 + pixel[2] as isize * 114)
                / 1000;
            if (luma - median as isize).abs() > 48 {
                *row += 1;
            }
        }
    }

    let threshold = (sw / 100).max(3);
    let mut bands: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for (y, count) in ink.iter().enumerate() {
        if *count >= threshold {
            if start.is_none() {
                start = Some(y);
            }
        } else if let Some(top) = start.take() {
            bands.push((top, y));
        }
    }
    if let Some(top) = start {
        bands.push((top, sh));
    }
    // Merge tiny gaps inside one line of text.
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (top, bottom) in bands {
        if let Some(last) = merged.last_mut() {
            if top.saturating_sub(last.1) <= 2 {
                last.1 = bottom;
                continue;
            }
        }
        merged.push((top, bottom));
    }

    let min_height = (sh / 250).max(2);
    let max_height = (sh / 2).max(min_height);
    let bands: Vec<(usize, usize)> = merged
        .into_iter()
        .filter(|(top, bottom)| {
            let height = bottom - top;
            height >= min_height && height <= max_height
        })
        .collect();
    if bands.is_empty() {
        return BandReport::default();
    }

    let img_height = img.height() as f32;
    let sh_f = sh as f32;
    let total = bands.len();
    let mut missed = 0usize;
    for (top, bottom) in bands {
        let band_top = top as f32;
        let band_bottom = bottom as f32;
        let band_height = band_bottom - band_top;
        let covered = regions.iter().any(|region| {
            if region.width <= 1.0 || region.height <= 1.0 {
                return false;
            }
            let region_top = region.y / img_height * sh_f;
            let region_bottom = (region.y + region.height) / img_height * sh_f;
            let overlap = region_bottom.min(band_bottom) - region_top.max(band_top);
            overlap >= band_height * 0.3
        });
        if !covered {
            missed += 1;
        }
    }
    BandReport { total, missed }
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
        partial: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: f32, y: f32, w: f32, h: f32, language: &str) -> OcrLine {
        OcrLine {
            text: text.to_string(),
            x,
            y,
            width: w,
            height: h,
            language: language.to_string(),
            words: Vec::new(),
        }
    }

    /// Build a line with one word box per space-separated token, laid out left
    /// to right so the merge can align words between engines.
    fn worded(text: &str, x: f32, y: f32, h: f32, language: &str) -> OcrLine {
        let mut words = Vec::new();
        let mut cursor = x;
        for token in text.split_whitespace() {
            let width = token.chars().count() as f32 * 9.0;
            words.push(OcrWord {
                text: token.to_string(),
                x: cursor,
                y,
                width,
                height: h,
            });
            cursor += width + 9.0;
        }
        let width = (cursor - x - 9.0).max(1.0);
        OcrLine {
            text: text.to_string(),
            x,
            y,
            width,
            height: h,
            language: language.to_string(),
            words,
        }
    }

    #[test]
    fn maps_only_menu_languages() {
        assert_eq!(canonical_language("en-US"), Some("en"));
        assert_eq!(canonical_language("zh-Hans"), Some("zh-CN"));
        assert_eq!(canonical_language("chi_sim"), Some("zh-CN"));
        assert_eq!(canonical_language("ja-JP"), Some("ja"));
        assert_eq!(canonical_language("ko-KR"), Some("ko"));
        assert_eq!(canonical_language("nl-NL"), None);
        assert_eq!(canonical_language("bg"), None);
    }

    #[test]
    fn detects_the_language_of_recognised_text() {
        assert_eq!(language_of_text("你好世界"), "zh-CN");
        assert_eq!(
            language_of_text("Сегодня утром шёл дождь, но к обеду небо прояснилось."),
            "ru"
        );
        assert_eq!(
            language_of_text("Artificial intelligence is changing the way we work."),
            "en"
        );
    }

    #[test]
    fn finds_text_bands_that_ocr_skipped() {
        let mut img = RgbaImage::from_pixel(300, 200, image::Rgba([255, 255, 255, 255]));
        for y in 20..40 {
            for x in 20..280 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        for y in 120..140 {
            for x in 20..280 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        let first_line = OcrRegion {
            text: "first".to_string(),
            x: 10.0,
            y: 20.0,
            width: 290.0,
            height: 20.0,
        };
        assert_eq!(text_band_report(&img, &[first_line]).missed, 1);
        let both = vec![
            OcrRegion {
                text: "first".to_string(),
                x: 10.0,
                y: 20.0,
                width: 290.0,
                height: 20.0,
            },
            OcrRegion {
                text: "second".to_string(),
                x: 10.0,
                y: 120.0,
                width: 290.0,
                height: 20.0,
            },
        ];
        assert_eq!(text_band_report(&img, &both).missed, 0);
        assert_eq!(text_band_report(&img, &both).total, 2);
    }

    #[test]
    fn merges_words_from_the_engine_that_reads_each_script() {
        let merged = merge_language_lines(vec![
            worded("3. Espanol — npo eay", 10.0, 10.0, 20.0, "en-US"),
            worded("3. Espa601 — про еду", 10.0, 10.0, 20.0, "ru-RU"),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert_eq!(merged.0[0].text, "3. Espanol — про еду");
    }

    #[test]
    fn keeps_clean_latin_words_from_the_latin_pass() {
        let merged = merge_language_lines(vec![
            worded(
                "La paella es un plato tradicional. Готовится на большой сковороде.",
                10.0,
                10.0,
                20.0,
                "ru-RU",
            ),
            worded(
                "La paeIIa es ип plato tradicional. Gotovitsya na bolshoy skovorode.",
                10.0,
                10.0,
                20.0,
                "es-ES",
            ),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert!(merged.0[0].text.contains("paella"));
        assert!(merged.0[0].text.contains("Готовится"));
    }

    #[test]
    fn keeps_one_candidate_per_visual_line() {
        let merged = merge_language_lines(vec![
            line("Hello", 10.0, 10.0, 80.0, 18.0, "en-US"),
            line("Неllо", 11.0, 11.0, 79.0, 17.0, "ru-RU"),
            line("Привет", 10.0, 40.0, 90.0, 18.0, "ru-RU"),
        ]);
        assert_eq!(merged.0.len(), 2);
        assert_eq!(merged.0[0].text, "Hello");
        assert_eq!(merged.0[1].text, "Привет");
        assert_eq!(merged.1, "en+ru");
    }

    #[test]
    fn orders_lines_by_position() {
        let merged = merge_language_lines(vec![
            line("second", 10.0, 40.0, 60.0, 16.0, "en-US"),
            line("first", 12.0, 10.0, 50.0, 16.0, "en-US"),
        ]);
        assert_eq!(merged.0[0].text, "first");
        assert_eq!(merged.0[1].text, "second");
        assert_eq!(merged.1, "en");
    }

    #[test]
    fn prefers_the_pass_with_more_letters() {
        let merged = merge_language_lines(vec![
            line("l", 10.0, 10.0, 70.0, 20.0, "en-US"),
            line("Привет, мир", 10.0, 10.0, 70.0, 20.0, "ru-RU"),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert_eq!(merged.0[0].text, "Привет, мир");
        assert_eq!(merged.1, "ru");
    }

    #[test]
    fn russian_pass_beats_latin_lookalikes() {
        // The English engine maps Cyrillic onto lookalike Latin letters; the
        // Russian line is not longer, but it is genuinely Cyrillic.
        let merged = merge_language_lines(vec![
            line(
                "CeroAH9 YTPOM l.uan AOXAb, HO K 06eay He6o npokcHnocb.",
                10.0,
                10.0,
                420.0,
                22.0,
                "en-US",
            ),
            line(
                "Сегодня утром шёл дождь, но к обеду небо прояснилось.",
                10.0,
                10.0,
                420.0,
                22.0,
                "ru-RU",
            ),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert!(merged.0[0].text.starts_with("Сегодня"));
        assert_eq!(merged.1, "ru");
    }

    #[test]
    fn mixed_line_prefers_the_engine_that_reads_cyrillic() {
        // The English pass turns the Russian tail into Latin lookalikes, the
        // Russian pass reads the whole line. Evidence from the Cyrillic words
        // must win even though the line also contains Latin text.
        let merged = merge_language_lines(vec![
            line(
                "2. English — npo TexHonorL4L4",
                10.0,
                10.0,
                300.0,
                20.0,
                "en-US",
            ),
            line(
                "2. English — про технологии",
                10.0,
                10.0,
                300.0,
                20.0,
                "ru-RU",
            ),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert_eq!(merged.0[0].text, "2. English — про технологии");
        assert_eq!(merged.1, "ru");
    }

    #[test]
    fn mixed_spanish_russian_line_keeps_the_russian_tail() {
        let merged = merge_language_lines(vec![
            line(
                "La paella es un plato tradicional. Gotovitsya na bolshoy skovorode.",
                10.0,
                10.0,
                420.0,
                20.0,
                "es-ES",
            ),
            line(
                "La paella es un plato tradicional. Готовится на большой сковороде.",
                10.0,
                10.0,
                420.0,
                20.0,
                "ru-RU",
            ),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert!(merged.0[0].text.contains("Готовится"));
    }

    #[test]
    fn prefers_the_pass_that_matches_its_script() {
        // An English pass often turns Chinese text into a longer Latin string;
        // the Chinese pass must still win.
        let merged = merge_language_lines(vec![
            line("TRAFFIC LIGHT", 10.0, 10.0, 90.0, 20.0, "en-US"),
            line("你好世界", 10.0, 10.0, 90.0, 20.0, "zh-Hans"),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert_eq!(merged.0[0].text, "你好世界");
        assert_eq!(merged.1, "zh-CN");
    }

    #[test]
    fn japanese_pass_wins_over_chinese_pass_for_kana() {
        let merged = merge_language_lines(vec![
            line("こんにちは世界", 10.0, 10.0, 90.0, 20.0, "ja-JP"),
            line("二んにちは世界", 10.0, 10.0, 90.0, 20.0, "zh-Hans"),
        ]);
        assert_eq!(merged.0.len(), 1);
        assert_eq!(merged.0[0].text, "こんにちは世界");
        assert_eq!(merged.1, "ja");
    }
}
