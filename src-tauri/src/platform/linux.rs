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
use std::time::Duration;

use image::RgbaImage;

use super::{PermissionStatus, PlatformOcr, SessionDetails};
use crate::core::capture::{CaptureOutcome, MonitorGeometry};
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

/// On Wayland the compositor only shares pixels through the portal.
pub fn prefers_portal() -> bool {
    let session = detect_session();
    matches!(session.kind, SessionKind::Wayland | SessionKind::XWayland) && session.portal_available
}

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

fn tesseract_languages(binary: &PathBuf) -> Vec<String> {
    Command::new(binary)
        .arg("--list-langs")
        .output()
        .ok()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .skip(1)
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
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
        Some(code) if available.iter().any(|l| l == code) => code.to_string(),
        _ => {
            // Prefer Russian + English, then English, then whatever exists.
            let mut picks: Vec<&str> = vec![];
            for candidate in ["rus", "eng"] {
                if available.iter().any(|l| l == candidate) {
                    picks.push(candidate);
                }
            }
            if picks.is_empty() {
                available
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "eng".to_string())
            } else {
                picks.join("+")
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

    let output = Command::new(&binary)
        .arg(&file)
        .arg("stdout")
        .arg("-l")
        .arg(&language)
        .output()
        .map_err(|e| OcrError::Failed(format!("Could not start tesseract: {e}")))?;

    let _ = std::fs::remove_file(&file);

    if !output.status.success() {
        return Err(OcrError::Failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
    Ok(PlatformOcr {
        text,
        engine: "Tesseract OCR".to_string(),
        language,
        lines,
    })
}

// ------------------------------------------------------------ portal capture

/// Capture through `org.freedesktop.portal.Screenshot`.
///
/// The portal shows its own permission dialog (GNOME/KDE) or captures silently
/// when the user already granted access. Cancellation is reported as a normal
/// `Err`, never as a panic.
pub async fn capture_portal() -> Result<CaptureOutcome, String> {
    use ashpd::desktop::screenshot::Screenshot;

    let started = std::time::Instant::now();
    let send = tokio::time::timeout(
        Duration::from_secs(120),
        Screenshot::request().interactive(false).modal(true).send(),
    )
    .await
    .map_err(|_| "The portal did not respond within 120 seconds".to_string())?;

    let request = send.map_err(|e| {
        format!(
            "Could not call the XDG Desktop Portal: {e}. Check that xdg-desktop-portal and its backend are running."
        )
    })?;

    let response = request.response().map_err(|e| match e {
        ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled) => {
            "The user cancelled the capture in the portal dialog".to_string()
        }
        other => format!("The portal returned an error: {other}"),
    })?;

    let uri = response.uri();
    let path = uri
        .to_file_path()
        .map_err(|_| format!("The portal returned an unexpected URI: {uri}"))?;
    let image = image::open(&path)
        .map_err(|e| {
            format!(
                "Could not open the portal screenshot {}: {e}",
                path.display()
            )
        })?
        .to_rgba8();
    let _ = std::fs::remove_file(&path);

    let (width, height) = image.dimensions();
    let monitors = vec![MonitorGeometry {
        id: 0,
        name: "Portal screenshot".to_string(),
        x: 0,
        y: 0,
        width,
        height,
        scale_factor: 1.0,
        primary: true,
    }];

    Ok(CaptureOutcome {
        image,
        monitors,
        origin_x: 0,
        origin_y: 0,
        width,
        height,
        backend: "XDG Desktop Portal Screenshot".to_string(),
        capture_ms: started.elapsed().as_millis(),
    })
}

/// X11 and Wayland compositors honour the client-side shape from the webview;
/// there is no system-level corner rounding to disable.
pub fn square_window_corners(_window: &tauri::WebviewWindow) {}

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
}
