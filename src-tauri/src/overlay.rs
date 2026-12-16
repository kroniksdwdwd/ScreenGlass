//! Opening / closing the fullscreen capture overlay.

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::core::capture::MonitorGeometry;
use crate::core::drawing;
use crate::state::{AppState, CaptureSession};
use crate::tray;

pub const OVERLAY_LABEL: &str = "overlay";

#[derive(Debug, Clone, Serialize)]
pub struct CapturePayload {
    pub width: u32,
    pub height: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub monitors: Vec<MonitorGeometry>,
    pub image: String,
    pub backend: String,
    pub capture_ms: u128,
}

/// Capture the desktop and show the overlay on top of it.
pub fn open(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app
            .state::<AppState>()
            .overlay_open
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            // Overlay is already open; just focus it.
            if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
                let _ = window.set_focus();
            }
            return;
        }

        tray::hide_panel(&app);

        match crate::core::capture::capture_virtual_desktop_async().await {
            Ok(outcome) => {
                let data_url = match drawing::encode_png_data_url(&outcome.image) {
                    Ok(url) => url,
                    Err(err) => {
                        fail(&app, format!("Could not prepare the image: {err}"));
                        return;
                    }
                };
                let payload = CapturePayload {
                    width: outcome.width,
                    height: outcome.height,
                    origin_x: outcome.origin_x,
                    origin_y: outcome.origin_y,
                    monitors: outcome.monitors.clone(),
                    image: data_url.clone(),
                    backend: outcome.backend.clone(),
                    capture_ms: outcome.capture_ms,
                };

                {
                    let state = app.state::<AppState>();
                    let mut slot = state.capture.lock().unwrap();
                    *slot = Some(CaptureSession {
                        monitors: outcome.monitors,
                        origin_x: outcome.origin_x,
                        origin_y: outcome.origin_y,
                        width: outcome.width,
                        height: outcome.height,
                        png_data_url: data_url,
                        capture_ms: outcome.capture_ms,
                        backend: outcome.backend,
                    });
                }

                if let Some(window) = ensure_overlay(
                    &app,
                    outcome.width,
                    outcome.height,
                    outcome.origin_x,
                    outcome.origin_y,
                ) {
                    let _ = window
                        .set_position(PhysicalPosition::new(outcome.origin_x, outcome.origin_y));
                    let _ = window.set_size(PhysicalSize::new(outcome.width, outcome.height));
                    let _ = window.set_always_on_top(true);
                    let _ = window.show();
                    let _ = window.set_focus();
                    // The overlay page reads the stored capture payload on boot,
                    // so it does not matter whether this event arrives before the
                    // freshly created webview has attached its listener.
                    let _ = app.emit_to(OVERLAY_LABEL, "capture-ready", payload);
                } else {
                    fail(&app, "Could not open the capture overlay".into());
                }
            }
            Err(err) => fail(&app, err.to_string()),
        }
    });
}

/// Create the capture overlay on demand, already sized to the virtual desktop.
/// The window (and its WebView2 processes) are destroyed again by `close`.
fn ensure_overlay(
    app: &AppHandle,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
) -> Option<WebviewWindow> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        return Some(window);
    }
    let window =
        WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("overlay.html".into()))
            .title("ScreenGlass Overlay")
            .inner_size(width as f64, height as f64)
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .visible(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .focused(true)
            .build()
            .ok()?;
    #[cfg(target_os = "macos")]
    {
        let _ = window.set_visible_on_all_workspaces(true);
    }
    let _ = window.set_position(PhysicalPosition::new(x, y));
    let _ = window.set_size(PhysicalSize::new(width, height));
    Some(window)
}

fn fail(app: &AppHandle, message: String) {
    log::error!("capture failed: {message}");
    app.state::<AppState>()
        .overlay_open
        .store(false, std::sync::atomic::Ordering::SeqCst);
    destroy(app);
    tray::show_panel(app, "tray");
    let _ = app.emit_to(tray::PANEL_LABEL, "capture-error", message);
}

/// Destroy the overlay window so its WebView2 memory is released (Windows).
/// On Linux and macOS the preloaded overlay is simply hidden, as before.
fn destroy(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        if cfg!(target_os = "windows") {
            let _ = window.destroy();
        } else {
            let _ = window.hide();
        }
    }
}

pub fn close(app: &AppHandle) {
    destroy(app);
    let state = app.state::<AppState>();
    state
        .overlay_open
        .store(false, std::sync::atomic::Ordering::SeqCst);
    {
        let mut slot = state.capture.lock().unwrap_or_else(|e| e.into_inner());
        *slot = None;
    }
}

pub fn payload(app: &AppHandle) -> Option<CapturePayload> {
    let state = app.state::<AppState>();
    let slot = state.capture.lock().ok()?;
    let session = slot.as_ref()?;
    Some(CapturePayload {
        width: session.width,
        height: session.height,
        origin_x: session.origin_x,
        origin_y: session.origin_y,
        monitors: session.monitors.clone(),
        image: session.png_data_url.clone(),
        backend: session.backend.clone(),
        capture_ms: session.capture_ms,
    })
}

/// Keep the preloaded windows sane on startup (Linux and macOS; on Windows
/// the windows are created on demand and do not exist yet).
#[cfg(not(target_os = "windows"))]
pub fn prepare_windows(app: &AppHandle) {
    for label in [tray::PANEL_LABEL, OVERLAY_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.hide();
            let _ = window.set_always_on_top(true);
            #[cfg(target_os = "macos")]
            {
                let _ = window.set_visible_on_all_workspaces(true);
            }
        }
    }
}
