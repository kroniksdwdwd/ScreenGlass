use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Instant;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::core::capture::MonitorGeometry;
use crate::settings::Settings;

/// A captured virtual-desktop snapshot that is currently being annotated
/// inside the overlay window.
pub struct CaptureSession {
    pub image: RgbaImage,
    pub monitors: Vec<MonitorGeometry>,
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub png_data_url: String,
    pub captured_at: Instant,
    pub capture_ms: u128,
    pub backend: String,
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub capture: Mutex<Option<CaptureSession>>,
    pub overlay_open: AtomicBool,
    /// Small translation cache: (target_language + source text) -> translated text.
    pub translation_cache: Mutex<Vec<((String, String), String)>>,
    /// Last environment probe, cached so the settings panel opens instantly.
    pub environment: Mutex<Option<crate::platform::EnvironmentReport>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            settings: Mutex::new(Settings::default()),
            capture: Mutex::new(None),
            overlay_open: AtomicBool::new(false),
            translation_cache: Mutex::new(Vec::new()),
            environment: Mutex::new(None),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub identifier: String,
    pub platform: String,
    pub arch: String,
    pub tauri_version: String,
}

pub fn app_info() -> AppInfo {
    AppInfo {
        name: "ScreenGlass".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        identifier: "com.screenglass.app".into(),
        platform: crate::platform::platform_name().into(),
        arch: crate::platform::architecture().into(),
        tauri_version: tauri::VERSION.into(),
    }
}
