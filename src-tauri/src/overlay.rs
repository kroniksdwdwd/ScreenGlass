//! Opening / closing the fullscreen capture overlay.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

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
        if app.state::<AppState>().overlay_open.swap(true, std::sync::atomic::Ordering::SeqCst) {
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
                        image: outcome.image,
                        monitors: outcome.monitors,
                        origin_x: outcome.origin_x,
                        origin_y: outcome.origin_y,
                        width: outcome.width,
                        height: outcome.height,
                        png_data_url: data_url,
                        captured_at: std::time::Instant::now(),
                        capture_ms: outcome.capture_ms,
                        backend: outcome.backend,
                    });
                }

                if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
                    let _ = window.set_position(PhysicalPosition::new(
                        outcome.origin_x,
                        outcome.origin_y,
                    ));
                    let _ = window.set_size(PhysicalSize::new(outcome.width, outcome.height));
                    let _ = window.set_always_on_top(true);
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                let _ = app.emit_to(OVERLAY_LABEL, "capture-ready", payload);
            }
            Err(err) => fail(&app, err.to_string()),
        }
    });
}

fn fail(app: &AppHandle, message: String) {
    log::error!("capture failed: {message}");
    app.state::<AppState>()
        .overlay_open
        .store(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = window.hide();
    }
    tray::show_panel(app, "tray");
    let _ = app.emit_to(tray::PANEL_LABEL, "capture-error", message);
}

pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = window.hide();
    }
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

/// Keep windows sane on startup: hide both, remember always-on-top.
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
