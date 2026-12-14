//! Global hotkey registration (Alt+Q by default).

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Human readable form of an accelerator: `alt+q` -> `Alt+Q`.
pub fn display_form(accelerator: &str) -> String {
    accelerator
        .split('+')
        .map(|part| {
            let part = part.trim();
            if part.chars().count() == 1 {
                part.to_uppercase()
            } else {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        })
        .filter(|part| !part.is_empty())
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
    if parts.len() < 2 {
        return Err("Add a modifier: Alt, Ctrl, Shift or Super".to_string());
    }
    let modifiers = [
        "alt", "ctrl", "control", "shift", "super", "meta", "cmd", "command",
    ];
    if !parts[..parts.len() - 1]
        .iter()
        .any(|part| modifiers.contains(part))
    {
        return Err(
            "The combination must include a modifier (Alt, Ctrl, Shift, Super)".to_string(),
        );
    }
    let _parsed: Shortcut = compact
        .parse()
        .map_err(|_| format!("The system does not support the combination \"{compact}\""))?;
    Ok(display_form(&compact))
}

/// Register (or re-register) the global shortcut.
pub fn apply(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let global = app.global_shortcut();
    let _ = global.unregister_all();

    let shortcut: Shortcut = accelerator
        .trim()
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
    fn validate_accepts_modifier_combo() {
        assert!(validate("alt+q").is_ok());
        assert!(validate("Alt+Q").is_ok());
        assert!(validate("Ctrl+Shift+S").is_ok());
    }

    #[test]
    fn validate_rejects_plain_key() {
        assert!(validate("q").is_err());
        assert!(validate("").is_err());
    }
}
