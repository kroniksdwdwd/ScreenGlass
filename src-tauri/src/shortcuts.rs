//! Global hotkey registration (Alt+Q by default). Combinations need a
//! modifier; a single key is only accepted for function and navigation keys,
//! where it cannot get in the way of typing.

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const MODIFIERS: [&str; 8] = [
    "alt", "ctrl", "control", "shift", "super", "meta", "cmd", "command",
];

/// Canonical spelling for keys that have a human readable name.
fn canonical_key(part: &str) -> Option<&'static str> {
    Some(match part.to_ascii_lowercase().as_str() {
        "delete" | "del" => "Delete",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "printscreen" | "prtsc" => "PrintScreen",
        "scrolllock" => "ScrollLock",
        "pause" | "pausebreak" => "Pause",
        "arrowup" | "up" => "Up",
        "arrowdown" | "down" => "Down",
        "arrowleft" | "left" => "Left",
        "arrowright" | "right" => "Right",
        "space" => "Space",
        "enter" => "Enter",
        "tab" => "Tab",
        "escape" | "esc" => "Esc",
        "backspace" => "Backspace",
        "capslock" => "CapsLock",
        "numlock" => "NumLock",
        "numpad0" | "num0" => "Num0",
        "numpad1" | "num1" => "Num1",
        "numpad2" | "num2" => "Num2",
        "numpad3" | "num3" => "Num3",
        "numpad4" | "num4" => "Num4",
        "numpad5" | "num5" => "Num5",
        "numpad6" | "num6" => "Num6",
        "numpad7" | "num7" => "Num7",
        "numpad8" | "num8" => "Num8",
        "numpad9" | "num9" => "Num9",
        "numpadadd" | "numadd" | "numpadplus" | "numplus" => "NumAdd",
        "numpadsubtract" | "numsubtract" => "NumSubtract",
        "numpadmultiply" | "nummultiply" => "NumMultiply",
        "numpaddivide" | "numdivide" => "NumDivide",
        "numpaddecimal" | "numdecimal" => "NumDecimal",
        "numpadenter" | "numenter" => "NumEnter",
        "numpadequal" | "numequal" => "NumEqual",
        "mediaplay" => "MediaPlay",
        "mediapause" => "MediaPause",
        "mediaplaypause" => "MediaPlayPause",
        "mediastop" => "MediaStop",
        "mediatracknext" => "MediaNext",
        "mediatrackprev" | "mediatrackprevious" => "MediaPrev",
        "audiovolumeup" | "volumeup" => "VolumeUp",
        "audiovolumedown" | "volumedown" => "VolumeDown",
        "audiovolumemute" | "volumemute" => "VolumeMute",
        _ => return None,
    })
}

fn is_function_key(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    match lower.strip_prefix('f') {
        Some(rest) => {
            !rest.is_empty() && rest.len() <= 2 && rest.chars().all(|c| c.is_ascii_digit())
        }
        None => false,
    }
}

/// Keys that are safe as a bare hotkey: they do not produce text, so pressing
/// them anywhere does not break typing.
fn is_single_key_allowed(part: &str) -> bool {
    if is_function_key(part) {
        return true;
    }
    matches!(
        canonical_key(part),
        Some(
            "Delete"
                | "Insert"
                | "Home"
                | "End"
                | "PageUp"
                | "PageDown"
                | "PrintScreen"
                | "ScrollLock"
                | "Pause"
                | "Up"
                | "Down"
                | "Left"
                | "Right"
                | "MediaPlay"
                | "MediaPause"
                | "MediaPlayPause"
                | "MediaStop"
                | "MediaNext"
                | "MediaPrev"
                | "VolumeUp"
                | "VolumeDown"
                | "VolumeMute"
        )
    )
}

/// Human readable form of an accelerator: `alt+q` -> `Alt+Q`, `printscreen`
/// -> `PrintScreen`.
pub fn display_form(accelerator: &str) -> String {
    accelerator
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let lower = part.to_ascii_lowercase();
            if MODIFIERS.contains(&lower.as_str()) {
                return match lower.as_str() {
                    "alt" => "Alt",
                    "shift" => "Shift",
                    "super" | "meta" | "cmd" | "command" => "Super",
                    _ => "Ctrl",
                }
                .to_string();
            }
            if let Some(name) = canonical_key(part) {
                return name.to_string();
            }
            if is_function_key(part) {
                return lower.to_ascii_uppercase();
            }
            if part.chars().count() == 1 {
                return part.to_uppercase();
            }
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Validate a user supplied accelerator and return its canonical form.
pub fn validate(accelerator: &str) -> Result<String, String> {
    let compact: String = accelerator.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err("Empty key combination".to_string());
    }
    let lower = compact.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('+').collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err("Incomplete key combination".to_string());
    }
    if parts.len() == 1 {
        if !is_single_key_allowed(parts[0]) {
            return Err(
                "A single key must be F1-F24, Delete, Insert, Home, End, Page Up/Down, \
                 Print Screen, Scroll Lock, Pause, an arrow or a media key. Add a modifier \
                 for letters and digits."
                    .to_string(),
            );
        }
    } else if !parts[..parts.len() - 1]
        .iter()
        .any(|part| MODIFIERS.contains(part))
    {
        return Err("A combination needs a modifier: Alt, Ctrl, Shift or Super".to_string());
    }
    // Spell aliases the way the shortcut parser expects them (`del` -> `Delete`,
    // `arrowup` -> `Up`, `numadd` -> `NumAdd`).
    let normalized = parts
        .iter()
        .map(|part| canonical_key(part).unwrap_or(part).to_string())
        .collect::<Vec<_>>()
        .join("+");
    let _parsed: Shortcut = normalized
        .parse()
        .map_err(|_| format!("The system does not support the combination \"{compact}\""))?;
    Ok(display_form(&normalized))
}

/// Register (or re-register) the global shortcut.
pub fn apply(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let global = app.global_shortcut();
    let _ = global.unregister_all();

    let normalized = accelerator
        .split('+')
        .map(|part| {
            let part = part.trim();
            canonical_key(part).unwrap_or(part).to_string()
        })
        .collect::<Vec<_>>()
        .join("+");
    let shortcut: Shortcut = normalized
        .to_lowercase()
        .parse()
        .map_err(|_| format!("Invalid combination: {accelerator}"))?;

    let handle = app.clone();
    global
        .on_shortcut(shortcut, move |_app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                crate::overlay::open(&handle);
            }
        })
        .map_err(|e| {
            format!("Could not register {accelerator}: {e}. Another app may already use it.")
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_form_is_capitalized() {
        assert_eq!(display_form("alt+q"), "Alt+Q");
        assert_eq!(display_form("ctrl+shift+5"), "Ctrl+Shift+5");
    }

    #[test]
    fn display_form_names_special_keys() {
        assert_eq!(display_form("printscreen"), "PrintScreen");
        assert_eq!(display_form("pageup"), "PageUp");
        assert_eq!(display_form("arrowdown"), "Down");
        assert_eq!(display_form("numadd"), "NumAdd");
        assert_eq!(display_form("f8"), "F8");
    }

    #[test]
    fn validate_accepts_modifier_combo() {
        assert!(validate("alt+q").is_ok());
        assert!(validate("Alt+Q").is_ok());
        assert!(validate("Ctrl+Shift+S").is_ok());
        assert!(validate("Ctrl+PrintScreen").is_ok());
    }

    #[test]
    fn validate_accepts_single_navigation_key() {
        for key in [
            "Delete",
            "del",
            "Home",
            "End",
            "Insert",
            "PageUp",
            "PageDown",
            "PrintScreen",
            "ScrollLock",
            "Pause",
            "Up",
            "F8",
            "f12",
        ] {
            assert!(validate(key).is_ok(), "expected {key} to be accepted");
        }
        assert_eq!(validate("printscreen").unwrap(), "PrintScreen");
        assert_eq!(validate("delete").unwrap(), "Delete");
    }

    #[test]
    fn validate_rejects_typing_keys_without_modifier() {
        assert!(validate("q").is_err());
        assert!(validate("5").is_err());
        assert!(validate("space").is_err());
        assert!(validate("enter").is_err());
        assert!(validate("").is_err());
        assert!(validate("ctrl+").is_err());
    }

    #[test]
    fn allowed_single_keys_parse_as_shortcuts() {
        for key in [
            "Delete",
            "Insert",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "PrintScreen",
            "ScrollLock",
            "Pause",
            "Up",
            "Down",
            "Left",
            "Right",
            "F8",
            "MediaPlayPause",
            "VolumeUp",
        ] {
            let normalized = validate(key).unwrap_or_else(|e| panic!("{key}: {e}"));
            let _: Shortcut = normalized
                .to_lowercase()
                .parse()
                .unwrap_or_else(|_| panic!("{key} does not parse"));
        }
    }
}
