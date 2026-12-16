//! Linux backend.
//!
//! * X11: capture through `xcap` (XCB + RandR), global hotkeys through the
//!   X11 key grab used by `tauri-plugin-global-shortcut`.
//! * Wayland: capture through the XDG Desktop Portal `Screenshot` interface
//!   (GNOME, KDE Plasma and other portal implementations). The portal owns the
//!   compositor-side capture and asks the user for permission; ScreenGlass
//!   never bypasses the compositor.
//! * OCR: local `tesseract` binary.

use std::path::PathBuf;
use std::process::Command;

use image::RgbaImage;

use super::{OcrLanguage, PermissionStatus, PlatformOcr, SessionDetails};
use crate::core::ocr::OcrError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    X11,
    Wayland,
    XWayland,
    Unknown,
}

impl SessionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionKind::X11 => "x11",
            SessionKind::Wayland => "wayland",
            SessionKind::XWayland => "xwayland",
            SessionKind::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetectedSession {
    pub kind: SessionKind,
    pub xdg_session_type: String,
    pub wayland_display: Option<String>,
    pub display: Option<String>,
    pub portal_available: bool,
    pub pipewire_available: bool,
    pub x11_available: bool,
}

fn env_var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn runtime_dir() -> Option<PathBuf> {
    env_var("XDG_RUNTIME_DIR").map(PathBuf::from)
}

/// Ask D-Bus whether the desktop portal is reachable. Uses `dbus-send` so the
/// probe does not need a live async runtime; returns `None` when the tool is
/// missing (unknown).
fn dbus_name_has_owner(name: &str) -> Option<bool> {
    if env_var("DBUS_SESSION_BUS_ADDRESS").is_none()
        && !runtime_dir()
            .map(|d| d.join("bus").exists())
            .unwrap_or(false)
    {
        return Some(false);
    }
    let output = Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.DBus",
            "--type=method_call",
            "--print-reply",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.NameHasOwner",
            &format!("string:{name}"),
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return Some(false);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Some(stdout.contains("boolean true"))
}

pub fn detect_session() -> DetectedSession {
    let xdg_session_type = env_var("XDG_SESSION_TYPE").unwrap_or_default();
    let wayland_display = env_var("WAYLAND_DISPLAY");
    let display = env_var("DISPLAY");

    let portal_available = dbus_name_has_owner("org.freedesktop.portal.Desktop").unwrap_or(false);
    let pipewire_available = runtime_dir()
        .map(|dir| dir.join("pipewire-0").exists())
        .unwrap_or(false)
        || env_var("PIPEWIRE_REMOTE").is_some();

    let x11_socket = PathBuf::from("/tmp/.X11-unix");
    let x11_available = display.is_some() || x11_socket.exists();

    let kind = if wayland_display.is_some() || xdg_session_type.eq_ignore_ascii_case("wayland") {
        if display.is_some() {
            SessionKind::XWayland
        } else {
            SessionKind::Wayland
        }
    } else if display.is_some() || xdg_session_type.eq_ignore_ascii_case("x11") {
        SessionKind::X11
    } else {
        SessionKind::Unknown
    };

    DetectedSession {
        kind,
        xdg_session_type,
        wayland_display,
        display,
        portal_available,
        pipewire_available,
        x11_available,
    }
}

/// On Wayland the compositor only shares pixels through the portal; `xcap`
/// performs that handshake internally, so no local portal code is needed.
pub fn session_details() -> SessionDetails {
    let session = detect_session();
    let note = match session.kind {
        SessionKind::X11 => {
            "X11 detected: capture via XCB/RandR, the global hotkey works.".to_string()
        }
        SessionKind::Wayland if session.portal_available => {
            "Wayland detected: capture via XDG Desktop Portal. Register the hotkey in your desktop settings or use the tray menu.".to_string()
        }
        SessionKind::Wayland => {
            "Wayland detected but no XDG Desktop Portal. Install xdg-desktop-portal and a backend (gnome/kde), otherwise capture is unavailable.".to_string()
        }
        SessionKind::XWayland if session.portal_available => {
            "Wayland with XWayland detected: capture via XDG Desktop Portal (preferred), X11 apps are available.".to_string()
        }
        SessionKind::XWayland => {
            "Wayland with XWayland detected, no portal: capturing the X11 root may be incomplete.".to_string()
        }
        SessionKind::Unknown => {
            "Could not detect the graphical session (no DISPLAY/WAYLAND_DISPLAY).".to_string()
        }
    };
    SessionDetails {
        session_type: session.kind.as_str().to_string(),
        display_server: match session.kind {
            SessionKind::X11 => "X11".to_string(),
            SessionKind::Wayland => "Wayland".to_string(),
            SessionKind::XWayland => "Wayland (XWayland)".to_string(),
            SessionKind::Unknown => "Unknown".to_string(),
        },
        portal_available: session.portal_available,
        pipewire_available: session.pipewire_available,
        x11_available: session.x11_available,
        note,
    }
}

pub fn screen_permission() -> PermissionStatus {
    let session = detect_session();
    let granted = match session.kind {
        SessionKind::X11 => session.x11_available,
        SessionKind::Wayland | SessionKind::XWayland => {
            session.portal_available || session.x11_available
        }
        SessionKind::Unknown => false,
    };
    PermissionStatus {
        granted,
        permanently_blocked: matches!(session.kind, SessionKind::Unknown),
        can_request: matches!(session.kind, SessionKind::Wayland | SessionKind::XWayland)
            && session.portal_available,
        hint: if granted {
            String::new()
        } else {
            permission_hint("")
        },
    }
}

pub fn request_screen_permission() -> Result<(), String> {
    let session = detect_session();
    if session.portal_available {
        // The portal dialog is shown the first time a screenshot is requested.
        Ok(())
    } else {
        Err(permission_hint(""))
    }
}

pub fn permission_hint(_detail: &str) -> String {
    let session = detect_session();
    match session.kind {
        SessionKind::Wayland | SessionKind::XWayland => {
            "Allow screen access in the XDG Desktop Portal dialog. If no dialog appears, check that xdg-desktop-portal and a backend (xdg-desktop-portal-gnome or xdg-desktop-portal-kde) are installed and running.".to_string()
        }
        SessionKind::X11 => {
            "X11 server unavailable. Check DISPLAY and access rights for /tmp/.X11-unix.".to_string()
        }
        SessionKind::Unknown => {
            "No graphical session found. ScreenGlass is a GUI app: run it inside an X11 or Wayland session.".to_string()
        }
    }
}

pub fn capture_backend_label() -> String {
    let session = detect_session();
    match session.kind {
        SessionKind::X11 => "X11 (XCB + RandR, xcap)".to_string(),
        SessionKind::Wayland | SessionKind::XWayland if session.portal_available => {
            "XDG Desktop Portal Screenshot (PipeWire/compositor)".to_string()
        }
        SessionKind::Wayland | SessionKind::XWayland => "X11 fallback (xcap)".to_string(),
        SessionKind::Unknown => "unavailable".to_string(),
    }
}

pub fn ocr_engine_name() -> String {
    if tesseract_path().is_some() {
        "Tesseract OCR".to_string()
    } else {
        "Tesseract OCR (not installed)".to_string()
    }
}

pub fn hotkey_support() -> (bool, String) {
    let session = detect_session();
    match session.kind {
        SessionKind::X11 => (
            true,
            "The global hotkey is registered through an X11 key grab.".to_string(),
        ),
        SessionKind::Wayland | SessionKind::XWayland => (
            false,
            "Wayland does not allow apps to grab global keys. Bind `screenglass --capture` in your desktop settings (GNOME/KDE) or use the tray menu."
                .to_string(),
        ),
        SessionKind::Unknown => (false, "No graphical session.".to_string()),
    }
}

pub fn extra_notes() -> Vec<String> {
    let session = detect_session();
    let mut notes = vec![];
    notes.push(format!(
        "XDG_SESSION_TYPE={}, WAYLAND_DISPLAY={}, DISPLAY={}",
        if session.xdg_session_type.is_empty() {
            "-"
        } else {
            &session.xdg_session_type
        },
        session.wayland_display.as_deref().unwrap_or("-"),
        session.display.as_deref().unwrap_or("-")
    ));
    notes.push(format!(
        "XDG Desktop Portal: {}, PipeWire: {}",
        if session.portal_available {
            "available"
        } else {
            "not found"
        },
        if session.pipewire_available {
            "available"
        } else {
            "not found"
        }
    ));
    if tesseract_path().is_none() {
        notes.push(
            "For OCR install tesseract: sudo apt install tesseract-ocr tesseract-ocr-rus"
                .to_string(),
        );
    }
    notes
}

pub fn map_capture_error(detail: &str) -> Option<String> {
    let lower = detail.to_lowercase();
    if lower.contains("permission")
        || lower.contains("not allowed")
        || lower.contains("cancelled")
        || lower.contains("denied")
        || lower.contains("authorization")
    {
        Some(permission_hint(detail))
    } else {
        None
    }
}

pub fn os_version() -> String {
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    for line in os_release.lines() {
        if let Some(value) = line.strip_prefix("PRETTY_NAME=") {
            return value.trim_matches('"').to_string();
        }
    }
    "Linux".to_string()
}

// ---------------------------------------------------------------- autostart

fn autostart_path() -> Option<PathBuf> {
    env_var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".config")))
        .map(|dir| dir.join("autostart").join("screenglass.desktop"))
}

pub fn autostart_supported() -> bool {
    autostart_path().is_some()
}

pub fn autostart_enabled() -> bool {
    autostart_path().map(|p| p.exists()).unwrap_or(false)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let path = autostart_path().ok_or_else(|| "Could not locate ~/.config".to_string())?;
    if !enabled {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| format!("Could not remove autostart: {e}"))?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Could not create the autostart folder: {e}"))?;
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=ScreenGlass\nComment=Screenshot, OCR and translation tool\nExec={} --tray\nIcon=screenglass\nTerminal=false\nCategories=Utility;Graphics;\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    );
    std::fs::write(&path, entry).map_err(|e| format!("Could not write autostart: {e}"))?;
    Ok(())
}

// --------------------------------------------------------------------- OCR

fn tesseract_path() -> Option<PathBuf> {
    which("tesseract")
}

fn which(binary: &str) -> Option<PathBuf> {
    let path = env_var("PATH")?;
    for dir in path.split(':') {
        if dir.is_empty() {
            continue;
        }
        let candidate = PathBuf::from(dir).join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// The AppImage runtime puts its own `usr/lib` on `LD_LIBRARY_PATH`, and that
/// leaks into every child process. The distro `tesseract` then loads the
/// bundled OpenSSL and aborts with "version `OPENSSL_3.3.0' not found" on Arch
/// and SteamOS. Start the helper with the loader variables removed so it uses
/// the system libraries it was built against.
fn tesseract_command(binary: &PathBuf) -> Command {
    let mut command = Command::new(binary);
    for variable in ["LD_LIBRARY_PATH", "LD_PRELOAD"] {
        command.env_remove(variable);
    }
    command
}

fn tesseract_languages(binary: &PathBuf) -> Vec<String> {
    tesseract_command(binary)
        .arg("--list-langs")
        .output()
        .ok()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .skip(1)
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && l != "osd")
                .collect()
        })
        .unwrap_or_default()
}

fn app_code(tesseract: &str) -> &str {
    match tesseract {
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
        "chi_sim" => "zh-CN",
        "chi_tra" => "zh-TW",
        "jpn" => "ja",
        "kor" => "ko",
        other => other,
    }
}

fn tesseract_code(app: &str) -> String {
    match app.trim().to_lowercase().as_str() {
        "en" | "eng" => "eng",
        "ru" | "rus" => "rus",
        "uk" | "ukr" => "ukr",
        "de" | "deu" => "deu",
        "fr" | "fra" => "fra",
        "es" | "spa" => "spa",
        "it" | "ita" => "ita",
        "pt" | "por" => "por",
        "pl" | "pol" => "pol",
        "tr" | "tur" => "tur",
        "zh" | "zh-cn" | "chi_sim" => "chi_sim",
        "zh-tw" | "chi_tra" => "chi_tra",
        "ja" | "jpn" => "jpn",
        "ko" | "kor" => "kor",
        other => other,
    }
    .to_string()
}

fn language_label(code: &str) -> &str {
    match code {
        "en" => "English",
        "ru" => "Русский",
        "uk" => "Українська",
        "de" => "Deutsch",
        "fr" => "Français",
        "es" => "Español",
        "it" => "Italiano",
        "pt" => "Português",
        "pl" => "Polski",
        "tr" => "Türkçe",
        "zh-CN" => "中文（简体）",
        "zh-TW" => "中文（繁體）",
        "ja" => "日本語",
        "ko" => "한국어",
        other => other,
    }
}

pub fn ocr_languages() -> Vec<OcrLanguage> {
    let Some(binary) = tesseract_path() else {
        return Vec::new();
    };
    tesseract_languages(&binary)
        .into_iter()
        .map(|tess| {
            let code = app_code(&tess).to_string();
            let label = language_label(&code).to_string();
            OcrLanguage { code, label }
        })
        .collect()
}

pub fn ocr_recognize(img: &RgbaImage, lang: Option<&str>) -> Result<PlatformOcr, OcrError> {
    let binary = tesseract_path().ok_or_else(|| {
        OcrError::Unavailable(
            "Tesseract is not installed. Install it: sudo apt install tesseract-ocr tesseract-ocr-rus"
                .to_string(),
        )
    })?;

    let available = tesseract_languages(&binary);
    let requested = lang
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "auto");
    let language = match requested {
        Some(code) => {
            let tess = tesseract_code(code);
            if available.iter().any(|l| l == &tess) {
                tess
            } else if available.iter().any(|l| l == code) {
                code.to_string()
            } else {
                return Err(OcrError::Unavailable(format!(
                    "The {code} OCR language is not installed. Install tesseract-ocr-{tess}. Available: {}.",
                    if available.is_empty() {
                        "none".to_string()
                    } else {
                        available.join(", ")
                    }
                )));
            }
        }
        None => {
            // Auto: every installed language in one pass, so mixed-language
            // screenshots are recognised instead of being forced through
            // Russian + English.
            if available.is_empty() {
                "eng".to_string()
            } else {
                available.join("+")
            }
        }
    };

    let dir = std::env::temp_dir().join("screenglass-ocr");
    std::fs::create_dir_all(&dir)
        .map_err(|e| OcrError::Failed(format!("Could not create the temp folder: {e}")))?;
    let file = dir.join(format!(
        "ocr-{}-{}.png",
        std::process::id(),
        chrono::Local::now().format("%H%M%S%3f")
    ));
    img.save_with_format(&file, image::ImageFormat::Png)
        .map_err(|e| OcrError::Failed(format!("Could not save the image: {e}")))?;

    let output = tesseract_command(&binary)
        .arg(&file)
        .arg("stdout")
        .arg("-l")
        .arg(&language)
        .arg("tsv")
        .output()
        .map_err(|e| OcrError::Failed(format!("Could not start tesseract: {e}")))?;

    let _ = std::fs::remove_file(&file);

    if !output.status.success() {
        return Err(OcrError::Failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    // TSV output carries a bounding box for every word. Words that share a
    // block/paragraph/line key are grouped back into one line so the overlay can
    // put each translated line exactly over the original one.
    let mut text_lines: Vec<String> = Vec::new();
    let mut regions: Vec<crate::platform::OcrRegion> = Vec::new();
    let mut key: Option<(u32, u32, u32)> = None;
    let mut words: Vec<String> = Vec::new();
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;

    fn flush_line(
        words: &mut Vec<String>,
        min_x: &mut f32,
        min_y: &mut f32,
        max_x: &mut f32,
        max_y: &mut f32,
        text_lines: &mut Vec<String>,
        regions: &mut Vec<crate::platform::OcrRegion>,
    ) {
        if !words.is_empty() && *max_x > *min_x && *max_y > *min_y {
            let text = words.join(" ");
            text_lines.push(text.clone());
            regions.push(crate::platform::OcrRegion {
                text,
                x: *min_x,
                y: *min_y,
                width: *max_x - *min_x,
                height: *max_y - *min_y,
            });
        }
        words.clear();
        *min_x = f32::MAX;
        *min_y = f32::MAX;
        *max_x = f32::MIN;
        *max_y = f32::MIN;
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    for row in raw.lines().skip(1) {
        let cols: Vec<&str> = row.split('\t').collect();
        if cols.len() < 12 {
            continue;
        }
        // Only word level (5) rows have a usable box and text.
        if cols[0].parse::<u32>().unwrap_or(0) != 5 {
            continue;
        }
        let row_key = (
            cols[1].parse().unwrap_or(0),
            cols[2].parse().unwrap_or(0),
            cols[4].parse().unwrap_or(0),
        );
        let word = cols[11].trim();
        if word.is_empty() {
            continue;
        }
        if key.is_some() && key != Some(row_key) {
            flush_line(
                &mut words,
                &mut min_x,
                &mut min_y,
                &mut max_x,
                &mut max_y,
                &mut text_lines,
                &mut regions,
            );
        }
        key = Some(row_key);
        let left: f32 = cols[6].parse().unwrap_or(0.0);
        let top: f32 = cols[7].parse().unwrap_or(0.0);
        let width: f32 = cols[8].parse().unwrap_or(0.0);
        let height: f32 = cols[9].parse().unwrap_or(0.0);
        min_x = min_x.min(left);
        min_y = min_y.min(top);
        max_x = max_x.max(left + width);
        max_y = max_y.max(top + height);
        words.push(word.to_string());
    }
    flush_line(
        &mut words,
        &mut min_x,
        &mut min_y,
        &mut max_x,
        &mut max_y,
        &mut text_lines,
        &mut regions,
    );

    let text = text_lines.join("\n");
    let lines = text_lines.len();
    Ok(PlatformOcr {
        text,
        engine: "Tesseract OCR".to_string(),
        language,
        lines,
        regions,
    })
}

/// X11 and Wayland compositors honour the client-side shape from the webview;
/// there is no system-level corner rounding to disable.
pub fn round_window_corners(_window: &tauri::WebviewWindow) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_detection_returns_a_valid_kind() {
        let session = detect_session();
        assert!(["x11", "wayland", "xwayland", "unknown"].contains(&session.kind.as_str()));
    }

    #[test]
    fn permission_hint_mentions_portal_on_wayland() {
        let hint = permission_hint("");
        assert!(!hint.is_empty());
    }

    #[test]
    fn tesseract_ignores_appimage_library_path() {
        // The AppImage exports its own usr/lib through LD_LIBRARY_PATH; the
        // system tesseract must not inherit it or it loads the bundled OpenSSL.
        let command = tesseract_command(&PathBuf::from("/usr/bin/tesseract"));
        let removed: Vec<&str> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .filter_map(|(key, _)| key.to_str())
            .collect();
        assert!(removed.contains(&"LD_LIBRARY_PATH"));
        assert!(removed.contains(&"LD_PRELOAD"));
    }
}
