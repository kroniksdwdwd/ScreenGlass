//! Clipboard access built on `arboard` (Win32 / Cocoa / X11 / Wayland).

use arboard::{Clipboard, ImageData};
use image::RgbaImage;

pub fn copy_image(img: &RgbaImage) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(clipboard_error)?;
    let bytes = img.as_raw().clone();
    clipboard
        .set_image(ImageData {
            width: img.width() as usize,
            height: img.height() as usize,
            bytes: std::borrow::Cow::Owned(bytes),
        })
        .map_err(clipboard_error)?;
    Ok(())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(clipboard_error)?;
    clipboard
        .set_text(text.to_string())
        .map_err(clipboard_error)?;
    Ok(())
}

pub fn read_text() -> Result<String, String> {
    let mut clipboard = Clipboard::new().map_err(clipboard_error)?;
    clipboard.get_text().map_err(clipboard_error)
}

pub fn read_image_size() -> Result<(usize, usize), String> {
    let mut clipboard = Clipboard::new().map_err(clipboard_error)?;
    let image = clipboard.get_image().map_err(clipboard_error)?;
    Ok((image.width, image.height))
}

fn clipboard_error(err: arboard::Error) -> String {
    #[cfg(target_os = "linux")]
    {
        return format!(
            "Clipboard is unavailable ({err}). Make sure an X11 or Wayland session is running and xclip/wl-clipboard is installed."
        );
    }
    #[cfg(not(target_os = "linux"))]
    {
        format!("Clipboard is unavailable: {err}")
    }
}
