//! Tauri commands: the single API surface used by the overlay and the panel.
//! The exact same command set is available on Windows, macOS and Linux.

use std::path::PathBuf;

use image::RgbaImage;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::core::{clipboard, drawing, ocr, ocr_web, storage, translation};
use crate::platform::EnvironmentReport;
use crate::settings::Settings;
use crate::state::{AppInfo, AppState};
use crate::{autostart, overlay, shortcuts, tray};

#[derive(Debug, Clone, Serialize)]
pub struct SavedImage {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub format: String,
    pub duration_ms: u128,
    pub clipboard_ok: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClipboardCheck {
    pub ok: bool,
    pub kind: String,
    pub preview: String,
    pub detail: String,
}

fn decode(data_url: &str) -> Result<RgbaImage, String> {
    drawing::decode_data_url(data_url).map_err(|e| e.to_string())
}

fn beautified(image: RgbaImage, enabled: bool) -> RgbaImage {
    if !enabled {
        return image;
    }
    // Only the corners change: the frame, padding and shadow are gone.
    let radius = (image.width().min(image.height()) / 18).clamp(10, 48);
    drawing::beautify(&image, radius)
}

// ------------------------------------------------------------------ info

#[tauri::command]
pub fn app_info() -> AppInfo {
    crate::state::app_info()
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let current = state.settings.lock().unwrap().clone();
    let mut next = settings;
    next.normalize();

    if next.hotkey != current.hotkey {
        let canonical = shortcuts::validate(&next.hotkey)?;
        next.hotkey = canonical;
        shortcuts::apply(&app, &next.hotkey)?;
    }

    if next.autostart != current.autostart {
        autostart::set(next.autostart)?;
    }

    crate::settings::save(&app, &next)?;
    *state.settings.lock().unwrap() = next.clone();
    tray::rebuild(&app);
    Ok(next)
}

#[tauri::command]
pub fn set_hotkey(
    app: AppHandle,
    state: State<'_, AppState>,
    accelerator: String,
) -> Result<Settings, String> {
    let canonical = shortcuts::validate(&accelerator)?;
    shortcuts::apply(&app, &canonical)?;
    let snapshot = {
        let mut settings = state.settings.lock().unwrap();
        settings.hotkey = canonical;
        settings.clone()
    };
    crate::settings::save(&app, &snapshot)?;
    let _ = app.emit("settings-changed", &snapshot);
    tray::rebuild(&app);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_translation_language(
    app: AppHandle,
    state: State<'_, AppState>,
    language: String,
) -> Result<Settings, String> {
    let snapshot = {
        let mut settings = state.settings.lock().unwrap();
        settings.translate_target = language;
        settings.normalize();
        settings.clone()
    };
    state.translation_cache.lock().unwrap().clear();
    crate::settings::save(&app, &snapshot)?;
    let _ = app.emit("settings-changed", &snapshot);
    tray::rebuild(&app);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_translation_provider(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: String,
    api_key: Option<String>,
) -> Result<Settings, String> {
    let snapshot = {
        let mut settings = state.settings.lock().unwrap();
        settings.translate_provider = provider;
        if let Some(key) = api_key {
            settings.translate_api_key = key;
        }
        settings.normalize();
        settings.clone()
    };
    // Cached translations belong to the previous provider.
    state.translation_cache.lock().unwrap().clear();
    crate::settings::save(&app, &snapshot)?;
    let _ = app.emit("settings-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_autostart(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<Settings, String> {
    autostart::set(enabled)?;
    let snapshot = {
        let mut settings = state.settings.lock().unwrap();
        settings.autostart = enabled;
        settings.clone()
    };
    crate::settings::save(&app, &snapshot)?;
    let _ = app.emit("settings-changed", &snapshot);
    tray::rebuild(&app);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_environment(state: State<'_, AppState>) -> EnvironmentReport {
    let report = crate::platform::environment();
    *state.environment.lock().unwrap() = Some(report.clone());
    report
}

#[tauri::command]
pub fn save_directory(app: AppHandle, state: State<'_, AppState>) -> String {
    let settings = state.settings.lock().unwrap().clone();
    storage::save_dir(&app, &settings).display().to_string()
}

#[tauri::command]
pub fn request_screen_permission() -> Result<(), String> {
    crate::platform::request_screen_permission()
}

// --------------------------------------------------------------- overlay

#[tauri::command]
pub fn start_capture(app: AppHandle) -> Result<(), String> {
    overlay::open(&app);
    Ok(())
}

#[tauri::command]
pub fn get_capture_payload(app: AppHandle) -> Option<overlay::CapturePayload> {
    overlay::payload(&app)
}

#[tauri::command]
pub fn close_overlay(app: AppHandle) {
    overlay::close(&app);
}

#[tauri::command]
pub fn show_panel(app: AppHandle, view: Option<String>) {
    tray::show_panel(&app, view.as_deref().unwrap_or("tray"));
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    tray::hide_panel(&app);
}

#[tauri::command]
pub fn panel_view(state: State<'_, AppState>) -> String {
    state
        .panel_view
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[tauri::command]
pub fn panel_pin(app: AppHandle, pinned: bool) {
    tray::set_panel_busy(&app, pinned);
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    crate::quit(&app);
}

// ----------------------------------------------------------------- export

#[tauri::command]
pub async fn save_image(
    app: AppHandle,
    state: State<'_, AppState>,
    data_url: String,
    beautify: Option<bool>,
) -> Result<SavedImage, String> {
    let started = std::time::Instant::now();
    let settings = state.settings.lock().unwrap().clone();
    let image = decode(&data_url)?;
    let rounded = beautify.unwrap_or(settings.beautify);
    let image = beautified(image, rounded);
    let (width, height) = image.dimensions();
    // Rounded corners are transparent, which JPEG cannot store: a rounded
    // export is always a PNG.
    let path = storage::save_capture(&app, &settings, &image, rounded)?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

    let mut clipboard_ok = None;
    if settings.copy_after_save {
        clipboard_ok = Some(clipboard::copy_image(&image).is_ok());
    }

    Ok(SavedImage {
        path: path.display().to_string(),
        width,
        height,
        bytes,
        format: if rounded || settings.image_format != "jpeg" {
            "png".to_string()
        } else {
            "jpeg".to_string()
        },
        duration_ms: started.elapsed().as_millis(),
        clipboard_ok,
    })
}

#[tauri::command]
pub fn copy_image(data_url: String) -> Result<ClipboardCheck, String> {
    let image = decode(&data_url)?;
    let (width, height) = image.dimensions();
    clipboard::copy_image(&image)?;
    let back = clipboard::read_image_size();
    let (ok, detail) = match back {
        Ok((w, h)) => (
            w as u32 == width && h as u32 == height,
            format!("Clipboard holds a {w}Г—{h} image"),
        ),
        Err(err) => (false, err),
    };
    Ok(ClipboardCheck {
        ok,
        kind: "image".to_string(),
        preview: format!("{width}Г—{height}"),
        detail,
    })
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<ClipboardCheck, String> {
    clipboard::copy_text(&text)?;
    let back = clipboard::read_text().unwrap_or_default();
    let ok = back.trim() == text.trim();
    Ok(ClipboardCheck {
        ok,
        kind: "text".to_string(),
        preview: text.chars().take(80).collect(),
        detail: if ok {
            format!("Copied {} characters", text.chars().count())
        } else {
            "Clipboard returned different text".to_string()
        },
    })
}

#[tauri::command]
pub fn read_clipboard() -> Result<ClipboardCheck, String> {
    match clipboard::read_text() {
        Ok(text) => Ok(ClipboardCheck {
            ok: true,
            kind: "text".to_string(),
            preview: text.chars().take(80).collect(),
            detail: format!("{} characters", text.chars().count()),
        }),
        Err(text_err) => match clipboard::read_image_size() {
            Ok((w, h)) => Ok(ClipboardCheck {
                ok: true,
                kind: "image".to_string(),
                preview: format!("{w}Г—{h}"),
                detail: format!("Clipboard holds a {w}Г—{h} image"),
            }),
            Err(_) => Err(text_err),
        },
    }
}

#[tauri::command]
pub async fn share_image(
    app: AppHandle,
    state: State<'_, AppState>,
    data_url: String,
    beautify: Option<bool>,
) -> Result<String, String> {
    let settings = state.settings.lock().unwrap().clone();
    let image = decode(&data_url)?;
    let image = beautified(image, beautify.unwrap_or(settings.beautify));
    let path = storage::save_temp_png(&app, &image)?;
    reveal_path_internal(&path);
    Ok(path.display().to_string())
}

#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    reveal_path_internal(&PathBuf::from(path));
    Ok(())
}

fn reveal_path_internal(path: &PathBuf) {
    if tauri_plugin_opener::reveal_item_in_dir(path).is_err() {
        if let Some(parent) = path.parent() {
            let _ = tauri_plugin_opener::open_path(parent, None::<&str>);
        }
    }
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

// ------------------------------------------------------------- OCR/translate

#[tauri::command]
pub fn ocr_languages() -> Vec<crate::platform::OcrLanguage> {
    crate::platform::ocr_languages()
}

/// Canonical language label for a block of text. Used by the bundled
/// Tesseract fallback, which runs in the webview and has no Rust OCR output.
/// Only languages offered in the app menu are returned (`zh-CN`, `ja`, `ko`,
/// ...); everything else collapses to `auto`.
#[tauri::command]
pub fn detect_text_language(text: String) -> String {
    ocr::language_of_text(&text)
}

#[tauri::command]
pub async fn run_ocr(
    state: State<'_, AppState>,
    data_url: String,
    language: Option<String>,
) -> Result<ocr::OcrOutput, String> {
    let settings = state.settings.lock().unwrap().clone();
    let language = language.unwrap_or_else(|| settings.ocr_language.clone());
    let image = decode(&data_url)?;
    let lang = if language == "auto" {
        None
    } else {
        Some(language.as_str())
    };
    let started = std::time::Instant::now();
    let local_image = image.clone();
    let lang_owned = lang.map(|s| s.to_string());
    let local = tauri::async_runtime::spawn_blocking(move || {
        ocr::recognize(&local_image, lang_owned.as_deref())
    })
    .await
    .map_err(|e| format!("OCR task failed: {e}"))?;

    let bands = match &local {
        Ok(output) => ocr::text_band_report(&image, &output.regions),
        Err(_) => ocr::BandReport::default(),
    };
    let partial = language == "auto"
        && bands.missed >= 2
        && bands.missed * 2 >= bands.total;

    // A local result that found text but skipped whole lines is returned right
    // away with `partial: true`. The overlay then retries with the bundled
    // offline Tesseract engine, so a missing CJK language pack never uploads
    // the screenshot. The online service is only used when the local engine
    // found no text at all or failed.
    let needs_retry = match &local {
        Ok(output) => output.text.trim().is_empty(),
        Err(ocr::OcrError::Empty) => false,
        Err(_) => true,
    };
    if partial || !needs_retry || !settings.ocr_web_fallback {
        return local
            .map(|mut output| {
                output.partial = partial;
                output
            })
            .map_err(|e| e.to_string());
    }

    // The local engine is always preferred: it is faster, offline and private.
    // The online fallback only handles "no text" or a hard failure.
    match ocr_web::recognize(&image, lang, &settings.ocr_api_key).await {
        Ok((lines, detected)) => Ok(web_ocr_output(
            lines,
            detected,
            started.elapsed().as_millis(),
        )),
        Err(web_error) => match local {
            // The local engine ran fine but saw no text; keep its empty result
            // so the overlay shows "No text found" instead of an error. Mark a
            // partial result so the overlay can retry with the bundled engine.
            Ok(mut output) => {
                output.partial = partial;
                Ok(output)
            }
            Err(local_error) => Err(format!("{local_error}. {web_error}")),
        },
    }
}

fn web_ocr_output(
    lines: Vec<ocr::OcrLine>,
    language: String,
    duration_ms: u128,
) -> ocr::OcrOutput {
    let text = lines
        .iter()
        .map(|line| line.text.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let regions = lines
        .into_iter()
        .filter(|line| line.width > 1.0 && line.height > 1.0)
        .map(|line| ocr::OcrRegion {
            text: line.text,
            x: line.x.max(0.0),
            y: line.y.max(0.0),
            width: line.width,
            height: line.height,
        })
        .collect::<Vec<_>>();
    ocr::OcrOutput {
        lines: text.lines().filter(|line| !line.trim().is_empty()).count(),
        text,
        engine: "ocr.space (online)".to_string(),
        language,
        regions,
        duration_ms,
        partial: false,
    }
}

#[tauri::command]
pub async fn translate_text(
    state: State<'_, AppState>,
    text: String,
    target: Option<String>,
) -> Result<translation::TranslationOutput, String> {
    let settings = state.settings.lock().unwrap().clone();
    let target = target.unwrap_or(settings.translate_target);
    let cleaned = text.trim().to_string();
    if cleaned.is_empty() {
        return Err("Nothing to translate".to_string());
    }

    {
        let cache = state.translation_cache.lock().unwrap();
        if let Some((_, value)) = cache
            .iter()
            .find(|((lang, src), _)| lang == &target && src == &cleaned)
        {
            return Ok(translation::TranslationOutput {
                text: value.clone(),
                source_language: "cache".to_string(),
                target_language: target,
                chunks: 0,
                duration_ms: 0,
            });
        }
    }

    let provider = translation::Provider::from_name(&settings.translate_provider);
    let output = translation::translate_with(
        provider,
        &settings.translate_api_key,
        &cleaned,
        &target,
    )
    .await
    .map_err(|e| e.to_string())?;

    {
        let mut cache = state.translation_cache.lock().unwrap();
        cache.push(((target.clone(), cleaned), output.text.clone()));
        if cache.len() > 32 {
            cache.remove(0);
        }
    }
    Ok(output)
}

#[derive(Debug, Clone, Serialize)]
pub struct LinesTranslation {
    pub lines: Vec<String>,
    pub text: String,
    pub source_language: String,
    pub target_language: String,
    pub provider: String,
    pub duration_ms: u128,
    /// Lines whose language is not offered in the app menu and were left as is.
    pub skipped: usize,
}

/// Translate every OCR line separately so the overlay can place each
/// translation over the original line (Google-Translate style).
#[tauri::command]
pub async fn translate_lines(
    state: State<'_, AppState>,
    lines: Vec<String>,
    target: Option<String>,
) -> Result<LinesTranslation, String> {
    let settings = state.settings.lock().unwrap().clone();
    let target = target.unwrap_or(settings.translate_target);
    if lines.iter().all(|line| line.trim().is_empty()) {
        return Err("Nothing to translate".to_string());
    }
    let provider = translation::Provider::from_name(&settings.translate_provider);
    let started = std::time::Instant::now();
    let mut translated = vec![String::new(); lines.len()];
    let mut pending: Vec<(usize, String)> = Vec::new();
    let mut skipped = 0usize;

    {
        let cache = state.translation_cache.lock().unwrap();
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            // A language outside the menu is never sent to the provider.
            if translation::outside_menu(trimmed) {
                translated[index] = trimmed.to_string();
                skipped += 1;
                continue;
            }
            match cache
                .iter()
                .find(|((lang, src), _)| lang == &target && src == trimmed)
            {
                Some((_, value)) => translated[index] = value.clone(),
                None => pending.push((index, trimmed.to_string())),
            }
        }
    }

    let mut detected = String::from("auto");
    if !pending.is_empty() {
        let texts: Vec<String> = pending.iter().map(|(_, text)| text.clone()).collect();
        let (values, source) = translation::translate_many_with(
            provider,
            &settings.translate_api_key,
            &texts,
            &target,
        )
        .await
        .map_err(|e| e.to_string())?;
        detected = source;
        let mut cache = state.translation_cache.lock().unwrap();
        for ((index, source), value) in pending.iter().zip(values) {
            translated[*index] = value.clone();
            cache.push(((target.clone(), source.clone()), value));
        }
        while cache.len() > 128 {
            cache.remove(0);
        }
    }

    if translated.iter().all(|line| line.is_empty()) {
        return Err("Nothing to translate".to_string());
    }
    Ok(LinesTranslation {
        text: translated.join("\n"),
        lines: translated,
        source_language: detected,
        target_language: target,
        provider: provider.name().to_string(),
        duration_ms: started.elapsed().as_millis(),
        skipped,
    })
}
