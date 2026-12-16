# Platform support

Everything in this table is what the code actually does. Where a platform cannot
support a feature, the app says so instead of pretending.

## Capture

| Platform | Backend | Notes |
| --- | --- | --- |
| Windows | DXGI Desktop Duplication via `xcap` | Per-monitor capture, stitched into the virtual desktop. DPI aware. |
| macOS | ScreenCaptureKit via `xcap` | Retina handled: monitor origins are scaled to physical pixels before stitching. Needs the Screen Recording permission. |
| Linux X11 | XCB/RandR via `xcap` | Works on any X11 session. |
| Linux Wayland | XDG Desktop Portal + PipeWire | The portal shows its own confirmation dialog. Requires `xdg-desktop-portal` and a backend. Falls back to X11 when only XWayland is available. |

The backend is chosen automatically — there is no manual backend switch.

## Global hotkey

| Platform | Support |
| --- | --- |
| Windows | Yes, `RegisterHotKey` through the Tauri global-shortcut plugin. |
| macOS | Yes, Carbon `RegisterEventHotKey`. No Accessibility permission needed. |
| Linux X11 | Yes, X11 key grab. |
| Linux Wayland | **Not possible.** Wayland does not let applications grab global keys. Bind `screenglass --capture` in GNOME/KDE keyboard settings, or use the tray menu. |

Combinations need a modifier (Alt, Ctrl, Shift or Super). Single keys are accepted for `F1`–`F24`,
`Delete`, `Insert`, `Home`, `End`, `Page Up/Down`, `Print Screen`, `Scroll Lock`, `Pause`, the
arrows and media/volume keys; letters and digits still need a modifier. A single-key hotkey is
grabbed system-wide, so while it is bound the key reaches ScreenGlass instead of the focused
application.

## OCR

| Platform | Engine |
| --- | --- |
| Windows | Windows.Media.Ocr (installed language packs), bundled Tesseract fills missing languages |
| macOS | Apple Vision (`VNRecognizeTextRequest`), bundled Tesseract as fallback |
| Linux | Tesseract (`tesseract-ocr`); the bundled offline engine is used when it is not installed |

## Autostart

| Platform | Mechanism |
| --- | --- |
| Windows | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `ScreenGlass` |
| macOS | `~/Library/LaunchAgents/com.screenglass.app.plist` |
| Linux | `~/.config/autostart/screenglass.desktop` |

No shell scripts or helper binaries are involved.

## Permissions

| Platform | Requirement |
| --- | --- |
| Windows | None for capture (a secure desktop such as UAC prompts cannot be captured). |
| macOS | Screen Recording for capture; macOS requires an app restart after granting. |
| Linux | Portal dialog approval for Wayland capture. |

## Known limits

- Wayland: no global hotkey, and the portal decides which monitor or region is
  shared.
- macOS: unsigned builds need a manual Gatekeeper confirmation.
- Windows: windows owned by elevated processes cannot be captured by a
  non-elevated ScreenGlass instance.
