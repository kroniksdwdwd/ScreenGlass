//! Saving screenshots to disk.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use image::RgbaImage;
use tauri::{AppHandle, Manager};

use crate::settings::Settings;

pub fn file_stamp() -> String {
    Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

pub fn default_save_dir(app: &AppHandle) -> PathBuf {
    if let Ok(pictures) = app.path().picture_dir() {
        return pictures.join("ScreenGlass");
    }
    dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ScreenGlass")
}

pub fn save_dir(app: &AppHandle, settings: &Settings) -> PathBuf {
    match settings.save_dir.as_ref().map(PathBuf::from) {
        Some(dir) if dir.is_dir() => dir,
        _ => default_save_dir(app),
    }
}

fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{stem}.{ext}"));
    let mut index = 1;
    while candidate.exists() {
        candidate = dir.join(format!("{stem}_{index}.{ext}"));
        index += 1;
    }
    candidate
}

pub fn save_capture(
    app: &AppHandle,
    settings: &Settings,
    image: &RgbaImage,
    png_only: bool,
) -> Result<PathBuf, String> {
    let dir = save_dir(app, settings);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not create folder {}: {e}", dir.display()))?;
    let (ext, format) = if settings.image_format == "jpeg" && !png_only {
        ("jpg", image::ImageFormat::Jpeg)
    } else {
        ("png", image::ImageFormat::Png)
    };
    let path = unique_path(&dir, &format!("ScreenGlass_{}", file_stamp()), ext);
    if format == image::ImageFormat::Jpeg {
        let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
        rgb.save_with_format(&path, format)
            .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    } else {
        image
            .save_with_format(&path, format)
            .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    }
    Ok(path)
}

pub fn save_temp_png(app: &AppHandle, image: &RgbaImage) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("share");
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create the temp folder: {e}"))?;
    // Keep only the last few shared images.
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        if files.len() > 8 {
            for old in &files[..files.len() - 8] {
                let _ = fs::remove_file(old);
            }
        }
    }
    let path = unique_path(&dir, &format!("ScreenGlass_{}", file_stamp()), "png");
    image
        .save_with_format(&path, image::ImageFormat::Png)
        .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_has_expected_shape() {
        let stamp = file_stamp();
        assert_eq!(stamp.len(), 19, "stamp: {stamp}");
        assert!(stamp.contains('_'));
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let dir = std::env::temp_dir().join(format!("screenglass-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let first = unique_path(&dir, "shot", "png");
        assert!(!first.exists());
        fs::write(&first, b"x").unwrap();
        let second = unique_path(&dir, "shot", "png");
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with("shot_1.png"));
        let _ = fs::remove_dir_all(&dir);
    }
}
