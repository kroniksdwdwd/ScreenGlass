//! Virtual-desktop capture.
//!
//! ScreenGlass captures every monitor separately (through `xcap` on Windows,
//! macOS and X11) and stitches the results into one image that matches the
//! physical layout of the desktop. On Wayland the capture is delegated to the
//! XDG Desktop Portal (see [`crate::platform::linux`]) because a compositor
//! does not allow raw framebuffer reads.

use image::{Rgba, RgbaImage};
use serde::Serialize;

use crate::platform;

#[derive(Debug, Clone, Serialize)]
pub struct MonitorGeometry {
    pub id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
    pub primary: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("No displays available")]
    NoDisplays,
    #[error("The system denied screen capture: {0}")]
    Permission(String),
    #[error("Screen capture failed: {0}")]
    Backend(String),
}

pub struct CaptureOutcome {
    pub image: RgbaImage,
    pub monitors: Vec<MonitorGeometry>,
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub backend: String,
    pub capture_ms: u128,
}

/// Capture the whole desktop. `xcap` is blocking, so the work is moved to a
/// blocking worker when called from an async context.
pub async fn capture_virtual_desktop_async() -> Result<CaptureOutcome, CaptureError> {
    #[cfg(target_os = "linux")]
    {
        if platform::linux::prefers_portal() {
            match platform::linux::capture_portal().await {
                Ok(outcome) => return Ok(outcome),
                Err(err) => {
                    log::warn!("portal capture failed, falling back to X11/xcap: {err}");
                }
            }
        }
    }

    tauri::async_runtime::spawn_blocking(capture_virtual_desktop)
        .await
        .map_err(|e| CaptureError::Backend(format!("capture task failed: {e}")))?
}

/// Blocking capture used both from [`capture_virtual_desktop_async`] and tests.
pub fn capture_virtual_desktop() -> Result<CaptureOutcome, CaptureError> {
    if !platform::screen_permission().granted {
        return Err(CaptureError::Permission(platform::screen_permission().hint));
    }

    let started = std::time::Instant::now();
    let monitors =
        xcap::Monitor::all().map_err(|e| match platform::map_capture_error(&e.to_string()) {
            Some(msg) => CaptureError::Permission(msg),
            None => CaptureError::Backend(e.to_string()),
        })?;
    if monitors.is_empty() {
        return Err(CaptureError::NoDisplays);
    }

    let mut geometry: Vec<MonitorGeometry> = Vec::new();
    let mut shots: Vec<RgbaImage> = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    for monitor in &monitors {
        let scale = monitor.scale_factor().unwrap_or(1.0).max(0.5);
        let raw_x = monitor.x().unwrap_or(0);
        let raw_y = monitor.y().unwrap_or(0);
        // macOS reports monitor origins in points; the captured bitmap is in
        // physical pixels, so the origin has to be scaled to match.
        #[cfg(target_os = "macos")]
        let (x, y) = (
            (raw_x as f32 * scale).round() as i32,
            (raw_y as f32 * scale).round() as i32,
        );
        #[cfg(not(target_os = "macos"))]
        let (x, y) = (raw_x, raw_y);

        match monitor.capture_image() {
            Ok(image) => {
                geometry.push(MonitorGeometry {
                    id: monitor.id().unwrap_or(0),
                    name: monitor
                        .friendly_name()
                        .or_else(|_| monitor.name())
                        .unwrap_or_else(|_| "Display".to_string()),
                    x,
                    y,
                    width: image.width(),
                    height: image.height(),
                    scale_factor: scale,
                    primary: monitor.is_primary().unwrap_or(false),
                });
                shots.push(image);
            }
            Err(err) => failures.push(err.to_string()),
        }
    }

    if shots.is_empty() {
        let detail = failures.join("; ");
        return Err(CaptureError::Permission(platform::permission_hint(&detail)));
    }

    let min_x = geometry.iter().map(|m| m.x).min().unwrap_or(0);
    let min_y = geometry.iter().map(|m| m.y).min().unwrap_or(0);
    let max_x = geometry
        .iter()
        .map(|m| m.x + m.width as i32)
        .max()
        .unwrap_or(0);
    let max_y = geometry
        .iter()
        .map(|m| m.y + m.height as i32)
        .max()
        .unwrap_or(0);
    let width = (max_x - min_x).max(1) as u32;
    let height = (max_y - min_y).max(1) as u32;

    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([12, 13, 17, 255]));
    for (geom, shot) in geometry.iter().zip(shots.iter()) {
        let ox = (geom.x - min_x) as i64;
        let oy = (geom.y - min_y) as i64;
        blit(&mut canvas, shot, ox, oy);
    }

    Ok(CaptureOutcome {
        image: canvas,
        monitors: geometry,
        origin_x: min_x,
        origin_y: min_y,
        width,
        height,
        backend: platform::capture_backend_label(),
        capture_ms: started.elapsed().as_millis(),
    })
}

/// Copy `src` onto `dst` at the given offset, clipping to the destination.
pub fn blit(dst: &mut RgbaImage, src: &RgbaImage, ox: i64, oy: i64) {
    let (dw, dh) = (dst.width() as i64, dst.height() as i64);
    for sy in 0..src.height() as i64 {
        let dy = oy + sy;
        if dy < 0 || dy >= dh {
            continue;
        }
        let sx_start = (-ox).max(0);
        let sx_end = (dw - ox).min(src.width() as i64);
        if sx_start >= sx_end {
            continue;
        }
        for sx in sx_start..sx_end {
            let px = *src.get_pixel(sx as u32, sy as u32);
            dst.put_pixel((ox + sx) as u32, dy as u32, px);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blit_places_image_at_offset() {
        let mut dst = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]));
        let src = RgbaImage::from_pixel(3, 3, Rgba([255, 0, 0, 255]));
        blit(&mut dst, &src, 2, 4);
        assert_eq!(*dst.get_pixel(2, 4), Rgba([255, 0, 0, 255]));
        assert_eq!(*dst.get_pixel(4, 6), Rgba([255, 0, 0, 255]));
        assert_eq!(*dst.get_pixel(1, 4), Rgba([0, 0, 0, 255]));
        assert_eq!(*dst.get_pixel(5, 4), Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn blit_clips_negative_offsets() {
        let mut dst = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
        let src = RgbaImage::from_pixel(3, 3, Rgba([0, 255, 0, 255]));
        blit(&mut dst, &src, -2, -2);
        assert_eq!(*dst.get_pixel(0, 0), Rgba([0, 255, 0, 255]));
        assert_eq!(*dst.get_pixel(1, 1), Rgba([0, 0, 0, 255]));
        assert_eq!(*dst.get_pixel(2, 2), Rgba([0, 0, 0, 255]));
    }
}
