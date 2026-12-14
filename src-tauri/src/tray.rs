//! System tray icon and the glass panel window.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

use crate::settings::Settings;
use crate::state::AppState;

pub const TRAY_ID: &str = "screenglass-tray";
pub const PANEL_LABEL: &str = "panel";

pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("pl", "Polski"),
    ("tr", "Türkçe"),
    ("zh-CN", "中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
];

fn build_menu(app: &AppHandle, settings: &Settings) -> tauri::Result<Menu<tauri::Wry>> {
    let capture = MenuItem::with_id(
        app,
        "capture",
        "Take screenshot",
        true,
        Some(settings.hotkey.as_str()),
    )?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let hotkey = MenuItem::with_id(app, "hotkey", "Change hotkey", true, None::<&str>)?;

    let mut language_items: Vec<CheckMenuItem<tauri::Wry>> = Vec::new();
    for (code, label) in LANGUAGES {
        let checked = settings.translate_target.eq_ignore_ascii_case(code);
        language_items.push(CheckMenuItem::with_id(
            app,
            format!("lang:{code}"),
            *label,
            true,
            checked,
            None::<&str>,
        )?);
    }
    let language_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = language_items
        .iter()
        .map(|item| item as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
        .collect();
    let language_menu = Submenu::with_items(app, "Translation language", true, &language_refs)?;

    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Launch at login",
        crate::platform::autostart_supported(),
        settings.autostart,
        None::<&str>,
    )?;

    let quit = MenuItem::with_id(app, "quit", "Quit ScreenGlass", true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &capture,
            &settings_item,
            &hotkey,
            &language_menu,
            &autostart,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<AppState>().settings.lock().unwrap().clone();
    let menu = build_menu(app, &settings)?;

    let icon = app
        .default_window_icon()
        .cloned()
        .or_else(|| tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png")).ok())
        .ok_or_else(|| tauri::Error::AssetNotFound("tray icon".into()))?;

    #[allow(unused_mut)]
    let mut builder = TrayIconBuilder::with_id(TRAY_ID).icon(icon.clone());
    // Template images follow the macOS menu bar appearance; other platforms
    // keep the light glass tile with the blue corner-bracket mark.
    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_templated(icon);
    }

    builder
        .tooltip("ScreenGlass — Alt+Q to capture")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle().clone();
                let settings = app.state::<AppState>().settings.lock().unwrap().clone();
                if settings.panel_on_left_click {
                    toggle_panel(&app);
                } else {
                    crate::overlay::open(&app);
                }
            }
        })
        .build(app)?;

    Ok(())
}

/// Refresh the native menu after settings changed (language, hotkey, autostart).
pub fn rebuild(app: &AppHandle) {
    let settings = app.state::<AppState>().settings.lock().unwrap().clone();
    if let Ok(menu) = build_menu(app, &settings) {
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            let _ = tray.set_menu(Some(menu));
            let _ = tray.set_tooltip(Some(format!(
                "ScreenGlass — {} to capture",
                settings.hotkey
            )));
        }
    }
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "capture" => crate::overlay::open(app),
        "settings" => show_panel(app, "settings"),
        "hotkey" => show_panel(app, "hotkey"),
        "autostart" => toggle_autostart(app),
        "quit" => crate::quit(app),
        other if other.starts_with("lang:") => {
            let code = other.trim_start_matches("lang:").to_string();
            let state = app.state::<AppState>();
            let mut settings = state.settings.lock().unwrap();
            settings.translate_target = code;
            let snapshot = settings.clone();
            drop(settings);
            if crate::settings::save(app, &snapshot).is_ok() {
                rebuild(app);
                let _ = app.emit_to(PANEL_LABEL, "settings-changed", snapshot);
            }
        }
        _ => {}
    }
}

fn toggle_autostart(app: &AppHandle) {
    let state = app.state::<AppState>();
    let current = state.settings.lock().unwrap().autostart;
    if crate::autostart::set(!current).is_ok() {
        let snapshot = {
            let mut settings = state.settings.lock().unwrap();
            settings.autostart = !current;
            settings.clone()
        };
        let _ = crate::settings::save(app, &snapshot);
        rebuild(app);
        let _ = app.emit_to(PANEL_LABEL, "settings-changed", snapshot);
        if let Some(window) = app.get_webview_window(PANEL_LABEL) {
            let _ = window.emit("refresh", ());
        }
    }
}

/// Show the panel window anchored to the cursor, clamped to the monitor.
pub fn show_panel(app: &AppHandle, view: &str) {
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let size = window.outer_size().unwrap_or(tauri::PhysicalSize::new(
        (420.0 * scale) as u32,
        (620.0 * scale) as u32,
    ));

    let cursor = window
        .cursor_position()
        .unwrap_or(PhysicalPosition::new(0.0, 0.0));

    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());

    let mut x = cursor.x as i32 - size.width as i32 + (18.0 * scale) as i32;
    let mut y = cursor.y as i32 - size.height as i32 - (10.0 * scale) as i32;

    if let Some(monitor) = monitor {
        let mpos = monitor.position();
        let msize = monitor.size();
        let margin = (8.0 * scale) as i32;
        let min_x = mpos.x + margin;
        let min_y = mpos.y + margin;
        let max_x = (mpos.x + msize.width as i32 - size.width as i32 - margin).max(min_x);
        let max_y = (mpos.y + msize.height as i32 - size.height as i32 - margin).max(min_y);
        x = x.clamp(min_x, max_x);
        y = y.clamp(min_y, max_y);
    }

    let _ = window.set_position(PhysicalPosition::new(x, y));
    let _ = window.show();
    // Windows 11 re-rounds a window when it is shown; reassert the square shape
    // so the opaque glass base reaches every corner.
    crate::platform::square_window_corners(&window);
    let _ = window.set_focus();
    if let Some(state) = app.try_state::<crate::state::AppState>() {
        *state
            .panel_shown_at
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
    }
    let _ = app.emit_to(PANEL_LABEL, "panel:view", view);
}

pub fn hide_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        let _ = window.hide();
    }
}

pub fn toggle_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        let visible = window.is_visible().unwrap_or(false);
        if visible {
            let _ = window.hide();
        } else {
            show_panel(app, "tray");
        }
    }
}
