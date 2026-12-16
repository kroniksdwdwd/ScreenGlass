//! System tray icon and the glass panel window.

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::settings::Settings;
use crate::state::AppState;

pub const TRAY_ID: &str = "screenglass-tray";
pub const PANEL_LABEL: &str = "panel";

/// Short grace period after hiding the panel before its WebView2 is torn down,
/// so the last IPC call (for example "Capture" → start_capture) can finish.
const PANEL_DESTROY_DELAY: Duration = Duration::from_millis(150);
/// Same, after a native folder dialog closes: the hidden panel still has to
/// store the chosen folder before its webview can be released.
const PANEL_UNPIN_DELAY: Duration = Duration::from_millis(900);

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

/// Create the panel window on first use. The webview is only kept alive while
/// the panel is open (plus a short grace period), so ScreenGlass idles with no
/// WebView2 renderer processes.
fn ensure_panel(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        return Some(window);
    }
    let window = WebviewWindowBuilder::new(app, PANEL_LABEL, WebviewUrl::App("index.html".into()))
        .title("ScreenGlass")
        .inner_size(420.0, 620.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .fullscreen(false)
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
    crate::platform::round_window_corners(&window);
    Some(window)
}

/// Show the panel window anchored to the cursor, clamped to the monitor.
pub fn show_panel(app: &AppHandle, view: &str) {
    let state = app.state::<AppState>();
    *state.panel_view.lock().unwrap_or_else(|e| e.into_inner()) = view.to_string();
    state.panel_generation.fetch_add(1, Ordering::SeqCst);
    let already_loaded = app.get_webview_window(PANEL_LABEL).is_some();
    let Some(window) = ensure_panel(app) else {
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
    // Keep the native Windows 11 rounding after the window is shown again.
    crate::platform::round_window_corners(&window);
    let _ = window.set_focus();
    if let Some(state) = app.try_state::<crate::state::AppState>() {
        *state
            .panel_shown_at
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
    }
    // A freshly created window reads the view from state on boot; a warm one
    // gets it through this event.
    if already_loaded {
        let _ = app.emit_to(PANEL_LABEL, "panel:view", view);
    }
}

pub fn hide_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        let _ = window.hide();
        destroy_when_hidden(app, PANEL_DESTROY_DELAY);
    }
}

/// Destroy the hidden panel window so its WebView2 processes release memory.
/// Runs on a helper thread so the webview is never torn down from inside one
/// of its own event or invoke handlers. Bails out if the panel was shown again
/// or is still waiting on a native dialog.
pub fn destroy_when_hidden(app: &AppHandle, delay: Duration) {
    // Linux and macOS keep their preloaded hidden windows: WebKit there is
    // light enough and creating windows on demand is not worth the change.
    if !cfg!(target_os = "windows") {
        return;
    }
    let state = app.state::<AppState>();
    let generation = state.panel_generation.fetch_add(1, Ordering::SeqCst) + 1;
    if state.panel_busy.load(Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        let state = app.state::<AppState>();
        if state.panel_generation.load(Ordering::SeqCst) != generation {
            return;
        }
        if state.panel_busy.load(Ordering::SeqCst) {
            return;
        }
        if let Some(window) = app.get_webview_window(PANEL_LABEL) {
            if !window.is_visible().unwrap_or(false) {
                let _ = window.destroy();
            }
        }
    });
}

/// Keep the panel webview alive while a native dialog (folder picker) is open:
/// the window hides on blur, but the page still has to receive the picker
/// result and save the settings.
pub fn set_panel_busy(app: &AppHandle, busy: bool) {
    let state = app.state::<AppState>();
    state.panel_busy.store(busy, Ordering::SeqCst);
    if !busy {
        destroy_when_hidden(app, PANEL_UNPIN_DELAY);
    }
}

pub fn toggle_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        if window.is_visible().unwrap_or(false) {
            hide_panel(app);
            return;
        }
    }
    show_panel(app, "tray");
}
