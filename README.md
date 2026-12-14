# ScreenGlass

Fast cross-platform screenshot, OCR and translation desktop application built with Rust and Tauri v2.

One shared frontend (HTML5 / CSS3 / vanilla JS / Canvas / SVG) runs on Windows, macOS and Linux.
Screenshots are captured natively per platform, annotations stay in the canvas (WYSIWYG), and only
the final crop is encoded, recognised and saved in Rust.

[![CI](https://github.com/kroniksdwdwd/ScreenGlass/actions/workflows/ci.yml/badge.svg)](https://github.com/kroniksdwdwd/ScreenGlass/actions/workflows/ci.yml)
[![Code quality](https://github.com/kroniksdwdwd/ScreenGlass/actions/workflows/code-quality.yml/badge.svg)](https://github.com/kroniksdwdwd/ScreenGlass/actions/workflows/code-quality.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

![ScreenGlass panel](docs/screenshots/panel.png)

| Selection overlay | OCR + in-place translation |
| --- | --- |
| ![Selection overlay](docs/screenshots/overlay.png) | ![OCR and translation](docs/screenshots/translation.png) |

## Features

- **Global hotkey** `Alt + Q` opens the overlay from any application.
- **Full-screen transparent overlay** with region selection, resizable handles and keyboard nudging.
- **Annotations**: pen, arrow, text, five colours, adjustable stroke width, undo/redo.
- **OCR** of the selected region — Windows.Media.Ocr, Apple Vision, or Tesseract on Linux.
- **Translation** of the recognised text (Google translate endpoint, 13 target languages).
- **Copy** the annotated image, the recognised text or its translation to the clipboard.
- **Save** as PNG/JPEG into `Pictures/ScreenGlass` with an optional beautified glass frame.
- **Tray menu** and a matching glass panel: capture, settings, hotkey, translation language, autostart, quit.
- **Autostart at login** implemented natively on all three platforms (no shell wrappers).
- Single shared UI, identical on Windows, macOS and Linux.

## Install

| Platform | Artifact |
| --- | --- |
| Windows 10/11 | `ScreenGlass-Setup.exe` (NSIS) or `ScreenGlass-Portable.zip` |
| macOS 11+ | `ScreenGlass.dmg`, `ScreenGlass-macOS.zip`, `ScreenGlass-macOS-Portable.tar.gz` |
| Linux | `ScreenGlass_0.1.0_amd64.deb`, `.rpm`, `ScreenGlass_0.1.0_amd64.AppImage`, `ScreenGlass-Linux-Portable.tar.gz` |

Every release ships a `SHA256SUMS.txt`. See [docs/INSTALLATION.md](docs/INSTALLATION.md) and
[docs/MACOS_INSTALLATION.md](docs/MACOS_INSTALLATION.md) (Gatekeeper, quarantine, Screen Recording).

## Build from source

```bash
npm install
npm run tauri dev          # development
npm run tauri build        # production bundles
```

Requirements and per-OS packages are documented in [docs/BUILDING.md](docs/BUILDING.md).
Linux additionally needs X11/Wayland development headers:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libxcb1-dev libxrandr-dev libdbus-1-dev libpipewire-0.3-dev \
  libwayland-dev libegl-dev libclang-dev pkg-config
```

## Platform support

| Area | Windows | macOS | Linux (X11) | Linux (Wayland) |
| --- | --- | --- | --- | --- |
| Capture | DXGI Desktop Duplication (`xcap`) | ScreenCaptureKit (`xcap`) | XCB/RandR (`xcap`) | XDG Desktop Portal + PipeWire |
| Global hotkey | `RegisterHotKey` | Carbon `RegisterEventHotKey` | X11 key grab | Not available — bind `screenglass --capture` |
| OCR | Windows.Media.Ocr | Apple Vision | Tesseract | Tesseract |
| Autostart | `HKCU\...\Run` | LaunchAgent | `~/.config/autostart` | `~/.config/autostart` |

Wayland does not allow applications to grab global keys. ScreenGlass states this instead of pretending
otherwise: use your desktop's keyboard settings to bind `screenglass --capture`, or start a capture from
the tray menu. Details in [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md).

## Command line

| Flag | Action |
| --- | --- |
| *(none)* | Show the tray panel |
| `--capture`, `-c`, `capture` | Start a capture immediately |
| `--panel`, `-p` | Show the panel |
| `--settings` | Open the settings view |
| `--hotkey` | Open the hotkey editor |
| `--tray` | Start minimised, tray only |

A second launch forwards its arguments to the running instance.

## Privacy

OCR runs locally on your machine. Translation sends *only the recognised text* of the selected region to
`translate.googleapis.com`; the screenshot itself is never uploaded. Settings are stored in the Tauri
config directory, screenshots in `Pictures/ScreenGlass`.

## QA

Measured results, screenshots and known issues live in [qa/TEST_REPORT.md](qa/TEST_REPORT.md),
[qa/BUGS.md](qa/BUGS.md) and [qa/performance-report.md](qa/performance-report.md).

## License

MIT — see [LICENSE](LICENSE). Bundled pixel fonts (Pixelify Sans, Silkscreen) are licensed under the
SIL Open Font License 1.1; their licenses are in `src/assets/fonts/`.
