//! macOS backend: ScreenCaptureKit/CoreGraphics capture (through `xcap`),
//! Apple Vision text recognition, and a per-user LaunchAgent for autostart.

use std::ffi::{c_void, CStr};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use image::RgbaImage;
use objc::rc::autoreleasepool;
use objc::runtime::{Class, Object};
use objc::{msg_send, sel, sel_impl};

use super::{OcrLanguage, PermissionStatus, PlatformOcr, SessionDetails};
use crate::core::ocr::OcrError;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

pub fn screen_permission() -> PermissionStatus {
    let granted = unsafe { CGPreflightScreenCaptureAccess() };
    PermissionStatus {
        granted,
        permanently_blocked: false,
        can_request: !granted,
        hint: if granted {
            String::new()
        } else {
            "Open System Settings РІвЂ вЂ™ Privacy & Security РІвЂ вЂ™ Screen Recording, enable ScreenGlass and restart the app.".to_string()
        },
    }
}

pub fn request_screen_permission() -> Result<(), String> {
    let granted = unsafe { CGRequestScreenCaptureAccess() };
    if granted {
        Ok(())
    } else {
        Err(screen_permission().hint)
    }
}

pub fn capture_backend_label() -> String {
    "ScreenCaptureKit / CoreGraphics (xcap)".to_string()
}

pub fn ocr_engine_name() -> String {
    "Apple Vision (VNRecognizeTextRequest)".to_string()
}

pub fn session_details() -> SessionDetails {
    SessionDetails {
        session_type: "macos".to_string(),
        display_server: "Quartz / WindowServer".to_string(),
        portal_available: false,
        pipewire_available: false,
        x11_available: false,
        note: "Capture runs through ScreenCaptureKit; Retina scaling and multiple displays are handled.".to_string(),
    }
}

pub fn hotkey_support() -> (bool, String) {
    (
        true,
        "The global hotkey is registered through Carbon RegisterEventHotKey (Tauri global-shortcut); no Accessibility permission is required.".to_string(),
    )
}

pub fn extra_notes() -> Vec<String> {
    vec![
        "Screen Recording permission is granted once and requires an app restart.".to_string(),
        "This build is not signed with an Apple Developer ID: on first launch use Open from the context menu or Privacy & Security.".to_string(),
    ]
}

pub fn permission_hint(_detail: &str) -> String {
    screen_permission().hint
}

pub fn map_capture_error(detail: &str) -> Option<String> {
    let lower = detail.to_lowercase();
    if lower.contains("permission")
        || lower.contains("not authorized")
        || lower.contains("denied")
        || lower.contains("tcc")
    {
        Some(screen_permission().hint)
    } else {
        None
    }
}

pub fn os_version() -> String {
    Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .map(|out| format!("macOS {}", String::from_utf8_lossy(&out.stdout).trim()))
        .unwrap_or_else(|| "macOS".to_string())
}

// ---------------------------------------------------------------- autostart

const LAUNCH_AGENT: &str = "com.screenglass.app.plist";

fn launch_agent_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join("Library/LaunchAgents").join(LAUNCH_AGENT))
}

pub fn autostart_supported() -> bool {
    true
}

pub fn autostart_enabled() -> bool {
    launch_agent_path().map(|p| p.exists()).unwrap_or(false)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let path = launch_agent_path().ok_or_else(|| "Could not locate the home folder".to_string())?;
    if !enabled {
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("Could not remove the LaunchAgent: {e}"))?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| format!("Could not create the LaunchAgents folder: {e}"))?;
    }
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.screenglass.app</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>--tray</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#,
        exe.display()
    );
    fs::write(&path, plist).map_err(|e| format!("Could not write the LaunchAgent: {e}"))?;
    Ok(())
}

// --------------------------------------------------------------------- OCR

/// Languages exposed by Vision on current macOS versions. The engine detects
/// the language itself; this list is only used for the settings picker and as
/// a fallback on macOS releases without `automaticallyDetectsLanguage`.
const VISION_LANGUAGES: &[(&str, &str)] = &[
    ("en-US", "English"),
    ("ru-RU", "Русский"),
    ("uk-UA", "Українська"),
    ("de-DE", "Deutsch"),
    ("fr-FR", "Français"),
    ("es-ES", "Español"),
    ("it-IT", "Italiano"),
    ("pt-BR", "Português"),
    ("pl-PL", "Polski"),
    ("tr-TR", "Türkçe"),
    ("zh-Hans", "中文（简体）"),
    ("zh-Hant", "中文（繁體）"),
    ("ja-JP", "日本語"),
    ("ko-KR", "한국어"),
];

pub fn ocr_languages() -> Vec<OcrLanguage> {
    VISION_LANGUAGES
        .iter()
        .map(|(code, label)| OcrLanguage {
            code: code.to_string(),
            label: label.to_string(),
        })
        .collect()
}

pub fn ocr_recognize(img: &RgbaImage, lang: Option<&str>) -> Result<PlatformOcr, OcrError> {
    let img = crate::core::drawing::resize_max(img, 4096, 4096);
    let mut png: Vec<u8> = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut png);
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .map_err(|e| OcrError::Failed(e.to_string()))?;
    }
    let language = lang
        .map(str::trim)
        .filter(|code| !code.is_empty() && *code != "auto")
        .map(|code| code.to_string());

    autoreleasepool(|| unsafe {
        let nsdata_class = Class::get("NSData")
            .ok_or_else(|| OcrError::Unavailable("NSData is unavailable".into()))?;
        let handler_class = Class::get("VNImageRequestHandler")
            .ok_or_else(|| OcrError::Unavailable("Apple Vision is unavailable".into()))?;
        let request_class = Class::get("VNRecognizeTextRequest")
            .ok_or_else(|| OcrError::Unavailable("Apple Vision is unavailable".into()))?;
        let array_class = Class::get("NSArray")
            .ok_or_else(|| OcrError::Unavailable("NSArray is unavailable".into()))?;
        let dictionary_class = Class::get("NSDictionary")
            .ok_or_else(|| OcrError::Unavailable("NSDictionary is unavailable".into()))?;

        let data: *mut Object = msg_send![
            nsdata_class,
            dataWithBytes: png.as_ptr() as *const c_void
            length: png.len() as u64
        ];
        if data.is_null() {
            return Err(OcrError::Failed("Could not create NSData".into()));
        }

        let request: *mut Object = msg_send![request_class, alloc];
        let request: *mut Object = msg_send![request, init];
        if request.is_null() {
            return Err(OcrError::Failed(
                "Could not create VNRecognizeTextRequest".into(),
            ));
        }
        // 0 = VNRequestTextRecognitionLevelAccurate, 1 = fast.
        let _: () = msg_send![request, setRecognitionLevel: 0i64];
        let _: () = msg_send![request, setUsesLanguageCorrection: true];

        let ns_string = |value: &str| -> Result<*mut Object, OcrError> {
            let c = std::ffi::CString::new(value)
                .map_err(|_| OcrError::Failed("Invalid language code".into()))?;
            let class = Class::get("NSString")
                .ok_or_else(|| OcrError::Unavailable("NSString is unavailable".into()))?;
            Ok(msg_send![class, stringWithUTF8String: c.as_ptr()])
        };

        if let Some(code) = language.as_ref() {
            let ns_lang = ns_string(code)?;
            let languages: *mut Object = msg_send![array_class, arrayWithObject: ns_lang];
            let _: () = msg_send![request, setRecognitionLanguages: languages];
        } else {
            // Auto: let Vision detect the language. On older systems pass the
            // broad language set so German, Chinese, Japanese etc. are still
            // recognised instead of falling back to English only.
            let auto_supported: bool =
                msg_send![request, respondsToSelector: sel!(setAutomaticallyDetectsLanguage:)];
            if auto_supported {
                let _: () = msg_send![request, setAutomaticallyDetectsLanguage: true];
            } else {
                let mutable_class = Class::get("NSMutableArray").ok_or_else(|| {
                    OcrError::Unavailable("NSMutableArray is unavailable".into())
                })?;
                let languages: *mut Object = msg_send![mutable_class, array];
                for (code, _) in VISION_LANGUAGES {
                    let ns_lang = ns_string(code)?;
                    let _: () = msg_send![languages, addObject: ns_lang];
                }
                let _: () = msg_send![request, setRecognitionLanguages: languages];
            }
        }

        let options: *mut Object = msg_send![dictionary_class, dictionary];
        let handler: *mut Object = msg_send![handler_class, alloc];
        let handler: *mut Object = msg_send![handler, initWithData: data options: options];
        if handler.is_null() {
            return Err(OcrError::Failed(
                "Could not create VNImageRequestHandler".into(),
            ));
        }

        let requests: *mut Object = msg_send![array_class, arrayWithObject: request];
        let mut error: *mut Object = std::ptr::null_mut();
        let ok: bool = msg_send![handler, performRequests: requests error: &mut error];
        if !ok {
            return Err(OcrError::Failed(describe_ns_error(error)));
        }

        let results: *mut Object = msg_send![request, results];
        if results.is_null() {
            return Ok(PlatformOcr {
                text: String::new(),
                engine: "Apple Vision".to_string(),
                language: language.unwrap_or_else(|| "auto".to_string()),
                lines: 0,
                regions: Vec::new(),
            });
        }
        let count: usize = msg_send![results, count];
        let mut lines: Vec<String> = Vec::with_capacity(count);
        for index in 0..count {
            let observation: *mut Object = msg_send![results, objectAtIndex: index];
            if observation.is_null() {
                continue;
            }
            let candidates: *mut Object = msg_send![observation, topCandidates: 1u64];
            if candidates.is_null() {
                continue;
            }
            let candidate_count: usize = msg_send![candidates, count];
            if candidate_count == 0 {
                continue;
            }
            let candidate: *mut Object = msg_send![candidates, objectAtIndex: 0usize];
            let text: *mut Object = msg_send![candidate, string];
            if text.is_null() {
                continue;
            }
            let utf8: *const std::ffi::c_char = msg_send![text, UTF8String];
            if utf8.is_null() {
                continue;
            }
            lines.push(CStr::from_ptr(utf8).to_string_lossy().into_owned());
        }

        let lines_count = lines.len();
        Ok(PlatformOcr {
            text: lines.join("\n"),
            engine: "Apple Vision".to_string(),
            language: language.unwrap_or_else(|| "auto".to_string()),
            lines: lines_count,
            // Vision returns normalised CGRect boxes that need a large-struct
            // msgSend; the overlay falls back to one plate over the selection.
            regions: Vec::new(),
        })
    })
}

unsafe fn describe_ns_error(error: *mut Object) -> String {
    if error.is_null() {
        return "Vision returned an error".to_string();
    }
    let description: *mut Object = msg_send![error, localizedDescription];
    if description.is_null() {
        return "Vision returned an error".to_string();
    }
    let utf8: *const std::ffi::c_char = msg_send![description, UTF8String];
    if utf8.is_null() {
        return "Vision returned an error".to_string();
    }
    CStr::from_ptr(utf8).to_string_lossy().into_owned()
}

/// macOS already rounds borderless windows through its own compositor and the
/// webview radius matches it, so nothing has to be changed here.
pub fn round_window_corners(_window: &tauri::WebviewWindow) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_autostart_path_is_stable() {
        if let Some(path) = launch_agent_path() {
            assert!(path
                .to_string_lossy()
                .ends_with("com.screenglass.app.plist"));
        }
    }
}
