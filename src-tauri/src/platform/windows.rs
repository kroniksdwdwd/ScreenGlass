//! Windows backend: DXGI desktop duplication (through `xcap`), Windows.Media.Ocr
//! for text recognition, registry Run key for autostart.

use std::process::Command;

use image::RgbaImage;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;

use super::{PermissionStatus, PlatformOcr, SessionDetails};
use crate::core::ocr::OcrError;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "ScreenGlass";

/// Windows desktop apps are always allowed to read the desktop.
pub fn screen_permission() -> PermissionStatus {
    PermissionStatus {
        granted: true,
        permanently_blocked: false,
        can_request: false,
        hint: String::new(),
    }
}

pub fn request_screen_permission() -> Result<(), String> {
    Ok(())
}

pub fn capture_backend_label() -> String {
    "DXGI Desktop Duplication (xcap)".to_string()
}

pub fn ocr_engine_name() -> String {
    "Windows.Media.Ocr".to_string()
}

pub fn session_details() -> SessionDetails {
    SessionDetails {
        session_type: "windows".to_string(),
        display_server: "Windows Desktop Window Manager".to_string(),
        portal_available: false,
        pipewire_available: false,
        x11_available: false,
        note:
            "Capture runs through DXGI Output Duplication; DPI and multiple displays are handled."
                .to_string(),
    }
}

pub fn hotkey_support() -> (bool, String) {
    (
        true,
        "The global hotkey is registered through RegisterHotKey (Tauri global-shortcut)."
            .to_string(),
    )
}

pub fn extra_notes() -> Vec<String> {
    vec![
        "Screen capture on Windows needs no extra permissions.".to_string(),
        "If the app runs as administrator, normal processes cannot send it hotkeys вЂ” run ScreenGlass with the same privileges.".to_string(),
    ]
}

pub fn permission_hint(_detail: &str) -> String {
    "Screen capture is unavailable: a secure desktop (UAC or lock screen) is probably active. Close the system dialog and try again.".to_string()
}

pub fn map_capture_error(detail: &str) -> Option<String> {
    let lower = detail.to_lowercase();
    if lower.contains("access is denied") || lower.contains("0x80070005") {
        Some(permission_hint(detail))
    } else {
        None
    }
}

pub fn os_version() -> String {
    let mut command = Command::new("cmd");
    command.args(["/C", "ver"]);
    hide_console(&mut command);
    match command.output() {
        Ok(out) => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Err(_) => "Windows".to_string(),
    }
}

// ---------------------------------------------------------------- autostart

pub fn autostart_supported() -> bool {
    true
}

pub fn autostart_enabled() -> bool {
    let mut command = Command::new("reg");
    command.args(["query", RUN_KEY, "/v", RUN_VALUE]);
    hide_console(&mut command);
    command
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let mut command = Command::new("reg");
    hide_console(&mut command);
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        command.args([
            "add",
            RUN_KEY,
            "/v",
            RUN_VALUE,
            "/t",
            "REG_SZ",
            "/d",
            &format!("\"{}\"", exe.display()),
            "/f",
        ]);
    } else {
        command.args(["delete", RUN_KEY, "/v", RUN_VALUE, "/f"]);
    }
    let output = command
        .output()
        .map_err(|e| format!("Could not change autostart: {e}"))?;
    if enabled && !output.status.success() {
        return Err(format!(
            "Could not enable autostart: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
}

// --------------------------------------------------------------------- OCR

pub fn ocr_recognize(img: &RgbaImage, lang: Option<&str>) -> Result<PlatformOcr, OcrError> {
    // The OCR engine has a maximum input size; keep large captures sane.
    let source_w = img.width() as f32;
    let source_h = img.height() as f32;
    let img = crate::core::drawing::resize_max(img, 4000, 4000);
    let scale_x = source_w / img.width() as f32;
    let scale_y = source_h / img.height() as f32;
    let (width, height) = (img.width() as i32, img.height() as i32);
    if width < 2 || height < 2 {
        return Err(OcrError::Empty);
    }

    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );

        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for pixel in img.pixels() {
            bgra.push(pixel[2]);
            bgra.push(pixel[1]);
            bgra.push(pixel[0]);
            bgra.push(pixel[3]);
        }

        let buffer = CryptographicBuffer::CreateFromByteArray(&bgra)
            .map_err(|e| OcrError::Failed(e.message()))?;
        let bitmap =
            SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, width, height)
                .map_err(|e| OcrError::Failed(e.message()))?;

        let (engine, language) = create_engine(lang)?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| OcrError::Failed(e.message()))?
            .join()
            .map_err(|e| OcrError::Failed(e.message()))?;

        let text = result
            .Text()
            .map(|value| value.to_string())
            .unwrap_or_default();

        let mut regions = Vec::new();
        let mut lines = 0usize;
        if let Ok(collection) = result.Lines() {
            let count = collection.Size().unwrap_or(0);
            lines = count as usize;
            for index in 0..count {
                let Ok(line) = collection.GetAt(index) else {
                    continue;
                };
                let line_text = line
                    .Text()
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                let mut min_x = f32::MAX;
                let mut min_y = f32::MAX;
                let mut max_x = f32::MIN;
                let mut max_y = f32::MIN;
                if let Ok(words) = line.Words() {
                    for word_index in 0..words.Size().unwrap_or(0) {
                        let Ok(word) = words.GetAt(word_index) else {
                            continue;
                        };
                        if let Ok(rect) = word.BoundingRect() {
                            min_x = min_x.min(rect.X);
                            min_y = min_y.min(rect.Y);
                            max_x = max_x.max(rect.X + rect.Width);
                            max_y = max_y.max(rect.Y + rect.Height);
                        }
                    }
                }
                if !line_text.trim().is_empty() && max_x > min_x && max_y > min_y {
                    regions.push(crate::platform::OcrRegion {
                        text: line_text.trim().to_string(),
                        x: min_x * scale_x,
                        y: min_y * scale_y,
                        width: (max_x - min_x) * scale_x,
                        height: (max_y - min_y) * scale_y,
                    });
                }
            }
        }

        Ok(PlatformOcr {
            text,
            engine: "Windows.Media.Ocr".to_string(),
            language,
            lines,
            regions,
        })
    }
}

fn create_engine(lang: Option<&str>) -> Result<(OcrEngine, String), OcrError> {
    if let Some(code) = lang
        .map(str::trim)
        .filter(|code| !code.is_empty() && *code != "auto")
    {
        let language = Language::CreateLanguage(&windows::core::HSTRING::from(code))
            .map_err(|e| OcrError::Failed(e.message()))?;
        if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
            return Ok((engine, code.to_string()));
        }
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| {
        OcrError::Unavailable(format!(
            "No OCR language pack is installed on this Windows system ({}). Add a language in Settings в†’ Time & language.",
            e.message()
        ))
    })?;
    let language = engine
        .RecognizerLanguage()
        .and_then(|l| l.LanguageTag())
        .map(|tag| tag.to_string())
        .unwrap_or_else(|_| "auto".to_string());
    Ok((engine, language))
}

/// Windows 11 rounds every top-level window, which cuts the square corners of
/// our opaque panel and shows the desktop through the cut-out. The webview
/// paints its own 20 px radius, so the system rounding is switched off.
pub fn square_window_corners(window: &tauri::WebviewWindow) {
    use std::ffi::c_void;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWINDOWATTRIBUTE, DWM_WINDOW_CORNER_PREFERENCE,
    };

    let Ok(handle) = window.hwnd() else {
        return;
    };
    let hwnd = windows::Win32::Foundation::HWND(handle.0);
    let preference = DWM_WINDOW_CORNER_PREFERENCE(1); // DWMWCP_DONOTROUND
    let size = std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32;
    let attribute = DWMWINDOWATTRIBUTE(33); // DWMWA_WINDOW_CORNER_PREFERENCE
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            attribute,
            &preference as *const _ as *const c_void,
            size,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_reports_permission_granted() {
        assert!(screen_permission().granted);
    }

    #[test]
    fn access_denied_maps_to_hint() {
        assert!(map_capture_error("Access is denied. (0x80070005)").is_some());
        assert!(map_capture_error("some transient error").is_none());
    }
}
