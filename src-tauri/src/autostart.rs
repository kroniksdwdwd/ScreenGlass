//! Autostart ("Launch at login") on all three platforms.

use crate::platform;

pub fn available() -> bool {
    platform::autostart_supported()
}

pub fn is_enabled() -> bool {
    platform::autostart_enabled()
}

/// Toggle autostart and verify the change actually happened.
pub fn set(enabled: bool) -> Result<(), String> {
    platform::set_autostart(enabled)?;
    if platform::autostart_enabled() != enabled {
        return Err("The system did not apply the autostart change".to_string());
    }
    Ok(())
}
