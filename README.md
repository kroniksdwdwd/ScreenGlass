<div align="center">
  <img src="docs/logo.png" width="128" alt="ScreenGlass logo" />

  <h1>ScreenGlass</h1>

  <p>
    <b>Your screen. Your text. No uploads.</b><br />
    A native cross-platform screenshot tool with region capture, annotations, on-device OCR and
    translation that lands right on top of the original words, built with Rust and Tauri&nbsp;v2.
  </p>

  ![release](https://img.shields.io/github/v/release/mreclick/ScreenGlass?label=release&color=2ea043)
  ![license](https://img.shields.io/badge/license-MIT-blue)
  ![platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-3b7ded)
  ![language](https://img.shields.io/badge/language-Rust-orange)
  ![telemetry](https://img.shields.io/badge/telemetry-none-brightgreen)

  <br /><br />

  <a href="https://github.com/mreclick/ScreenGlass/releases/latest">
    <img src="https://img.shields.io/github/v/release/mreclick/ScreenGlass?style=for-the-badge&label=DOWNLOAD&color=3b7ded" alt="Download the latest ScreenGlass release" />
  </a>
  &nbsp;
  <a href="https://github.com/mreclick/ScreenGlass">
    <img src="https://img.shields.io/badge/SOURCE-GitHub-24292f?style=for-the-badge&logo=github&logoColor=white" alt="Source code" />
  </a>
  &nbsp;
  <a href="https://mreclick.github.io/ScreenGlass/">
    <img src="https://img.shields.io/badge/WEBSITE-3b7ded?style=for-the-badge&logo=googlechrome&logoColor=white" alt="Open the ScreenGlass website" />
  </a>

  <br /><br />

  <sub>Free to use · Open source · No telemetry · Windows 10/11 · macOS · Linux</sub>
</div>

---

ScreenGlass is a small native capture tool for people who live in screenshots: press `Alt + Q`,
drag a region, and everything you need is already there — annotation tools, OCR of the selected
area, and a translation painted over the original text like Google Translate does for images.

The same frontend (HTML5 / CSS3 / vanilla JS / Canvas / SVG) runs everywhere; capture, OCR and file
handling are native Rust backends behind one identical Tauri command surface per platform.
Screenshots never leave your machine — OCR is local, and translation uploads only the recognised
text.

| Selection overlay | OCR + in-place translation |
| --- | --- |
| ![Selection overlay](docs/screenshots/overlay.png) | ![OCR and translation](docs/screenshots/translation.png) |

## Features

- **Global hotkey** `Alt + Q` opens the overlay from any application. Any combination works, and
  single keys such as `Print Screen`, `Delete`, `Home` or `F8` can be bound as well.
- **Full-screen transparent overlay** with region selection, resizable handles and keyboard nudging.
- **Annotations**: pen, arrow, text, five colours, adjustable stroke width, undo/redo.
- **Blur** sensitive parts before saving or sharing.
- **OCR** of the selected region — Windows.Media.Ocr, Apple Vision or the bundled Tesseract build
  that covers all 13 menu languages offline. The screenshot is never uploaded.
- **Translation in place** — each recognised line is translated separately and drawn over the line
  it came from on a translucent blurred plate, while the side panel keeps the original.
- **Translation services**: Google Translate and MyMemory work out of the box; DeepL and Yandex
  take a free API key, stored only on your machine.
- **13 target languages**, names always written in their own language (English, Русский,
  Українська, Deutsch, Français, Español, Italiano, Português, Polski, Türkçe, 中文, 日本語, 한국어).
  Language names in the source text (`Deutsch: …`) are never translated.
- **Translation font** — pixel, system, or the bundled Terraria (Andy Bold) face; CJK always keeps
  Noto Sans.
- **Copy** the annotated image, the recognised text or its translation to the clipboard.
- **Save** as PNG/JPEG anywhere you like (the folder is pickable in settings), optionally with
  rounded transparent corners.
- **Glass tray panel**: capture, settings, hotkey, translation language, autostart, quit. Drag it by
  the header, hide it with the “—” button, real transparent corners.
- **Autostart at login** implemented natively on all three platforms (no shell wrappers).
- Single shared UI, identical on Windows, macOS and Linux.

## Download

| Platform | Artifact |
| --- | --- |
| Windows 10/11 x64 | `3-Windows-x64-ScreenGlass-<version>-Setup.exe` (per-user NSIS) or `3-Windows-x64-ScreenGlass-Portable.zip` |
| macOS 10.15+ | `1-macOS-arm64-…` / `1-macOS-x86_64-…` — `.dmg`, `.zip`, `Portable.tar.gz` |
| Linux x64 | `2-Linux-x64-ScreenGlass-<version>.deb`, `.rpm`, `.AppImage`, `Portable.tar.gz` — OCR is bundled |

Every release ships a `SHA256SUMS.txt`. See [docs/INSTALLATION.md](docs/INSTALLATION.md) and
[docs/MACOS_INSTALLATION.md](docs/MACOS_INSTALLATION.md) (Gatekeeper, quarantine, Screen Recording).

Downloads, screenshots, the VirusTotal report and the contact form are also available on the
website: **[mreclick.github.io/ScreenGlass](https://mreclick.github.io/ScreenGlass/)**.

## Build from source

```bash
npm install
npm run dev            # development (tauri dev)
npm run build          # production bundles
npm run test:frontend  # frontend contract tests
cargo test --manifest-path src-tauri/Cargo.toml --all-targets
```

Requirements and per-OS packages are documented in [docs/BUILDING.md](docs/BUILDING.md).
Linux additionally needs X11/Wayland development headers:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libxcb1-dev libxrandr-dev libdbus-1-dev libpipewire-0.3-dev \
  libwayland-dev libegl-dev libgbm-dev libdrm-dev libclang-dev pkg-config
```

The app icon is generated from the corner-bracket mark by `qa/scripts/make-icon.ps1` and applied with
`npx tauri icon qa/assets/icon-source.png`.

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

OCR runs locally on your machine. Translation sends *only the recognised text* of the selected region
to the service you picked in the panel (Google by default, or MyMemory / DeepL / Yandex); the
screenshot itself is never uploaded. Settings, including an optional API key, are stored in the Tauri
config directory, screenshots in `Pictures/ScreenGlass`.

## Status

Windows is tested on real hardware (Windows 11 25H2). macOS and Linux builds are compiled and tested in
CI on every push, but have not been smoke-tested on real hardware yet — reports are welcome in Issues.
macOS builds are unsigned; Windows SmartScreen and Gatekeeper will ask for confirmation.

## QA

Measured results, screenshots and known issues live in [qa/TEST_REPORT.md](qa/TEST_REPORT.md),
[qa/BUGS.md](qa/BUGS.md) and [qa/performance-report.md](qa/performance-report.md).

## License

MIT — see [LICENSE](LICENSE). Bundled pixel fonts (Pixelify Sans, Silkscreen) are licensed under the
SIL Open Font License 1.1; their licenses are in `src/assets/fonts/`.
Made with AI(Claude Code, OpenCode, DeepSeek Harness)*
