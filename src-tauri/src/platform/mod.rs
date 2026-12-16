//! Platform abstraction. The frontend never sees `cfg(target_os)`; every
//! platform module implements the same contract.

use serde::Serialize;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "linux")]
use linux as imp;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(target_os = "windows")]
use windows as imp;

#[derive(Debug, Clone, Serialize)]
pub struct OcrRegion {
    pub text: String,
    /// Bounding box in pixels of the image passed to `ocr_recognize`.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlatformOcr {
    pub text: String,
    pub engine: String,
    pub language: String,
    pub lines: usize,
    pub regions: Vec<OcrRegion>,
}

/// One OCR language that is actually available on this machine.
#[derive(Debug, Clone, Serialize)]
pub struct OcrLanguage {
    /// Value stored in settings (`ocr_language`).
    pub code: String,
    /// Human readable name shown in the panel.
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PermissionStatus {
    pub granted: bool,
    pub permanently_blocked: bool,
    pub can_request: bool,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionDetails {
    /// `windows`, `macos`, `x11`, `wayland`, `xwayland` or `unknown`.
    pub session_type: String,
    pub display_server: String,
    pub portal_available: bool,
    pub pipewire_available: bool,
    pub x11_available: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentReport {
    pub platform: String,
    pub arch: String,
    pub os_version: String,
    pub session: SessionDetails,
    pub capture_backend: String,
    pub ocr_engine: String,
    pub permissions: PermissionStatus,
    pub hotkey_supported: bool,
    pub hotkey_note: String,
    pub tray_supported: bool,
    pub autostart_supported: bool,
    pub notes: Vec<String>,
    pub probe_ms: u128,
}

pub fn platform_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unknown"
    }
}

pub fn architecture() -> &'static str {
    std::env::consts::ARCH
}

pub fn screen_permission() -> PermissionStatus {
    imp::screen_permission()
}

pub fn request_screen_permission() -> Result<(), String> {
    imp::request_screen_permission()
}

pub fn capture_backend_label() -> String {
    imp::capture_backend_label()
}

pub fn ocr_engine_name() -> String {
    imp::ocr_engine_name()
}

pub fn ocr_languages() -> Vec<OcrLanguage> {
    imp::ocr_languages()
}

pub fn ocr_recognize(
    img: &image::RgbaImage,
    lang: Option<&str>,
) -> Result<PlatformOcr, crate::core::ocr::OcrError> {
    imp::ocr_recognize(img, lang)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    imp::set_autostart(enabled)
}

pub fn autostart_enabled() -> bool {
    imp::autostart_enabled()
}

pub fn autostart_supported() -> bool {
    imp::autostart_supported()
}

pub fn session_details() -> SessionDetails {
    imp::session_details()
}

pub fn extra_notes() -> Vec<String> {
    imp::extra_notes()
}

pub fn hotkey_support() -> (bool, String) {
    imp::hotkey_support()
}

pub fn permission_hint(detail: &str) -> String {
    imp::permission_hint(detail)
}

pub fn map_capture_error(detail: &str) -> Option<String> {
    imp::map_capture_error(detail)
}

pub fn os_version() -> String {
    imp::os_version()
}

/// Applies the native OS corner rounding to the panel window (Windows 11).
/// Solid no-op elsewhere.
pub fn round_window_corners(window: &tauri::WebviewWindow) {
    imp::round_window_corners(window)
}

pub fn environment() -> EnvironmentReport {
    let started = std::time::Instant::now();
    let (hotkey_supported, hotkey_note) = hotkey_support();
    EnvironmentReport {
        platform: platform_name().to_string(),
        arch: architecture().to_string(),
        os_version: os_version(),
        session: session_details(),
        capture_backend: capture_backend_label(),
        ocr_engine: ocr_engine_name(),
        permissions: screen_permission(),
        hotkey_supported,
        hotkey_note,
        tray_supported: true,
        autostart_supported: autostart_supported(),
        notes: extra_notes(),
        probe_ms: started.elapsed().as_millis(),
    }
}
