# ScreenGlass 0.1.0

A fast, cross-platform screenshot tool with region capture, annotations, on-device OCR and
translation that lands right on top of the original text.

One shared frontend (HTML/CSS/vanilla JS + Canvas) runs on Windows, macOS and Linux; capture,
OCR and file handling are native Rust backends behind the same Tauri command surface.

## Highlights

- **Global hotkey `Alt + Q`** opens a full-screen overlay from any app.
- **Region selection** with handles, moving, keyboard nudge and annotation tools: pen, arrow,
  text, five colours, adjustable thickness, undo/redo.
- **Blur any sensitive area** before saving or copying.
- **On-device OCR** — Windows.Media.Ocr on Windows, Apple Vision on macOS, Tesseract on Linux.
  The screenshot never leaves your machine.
- **Translation in place** — every recognised line is translated separately and painted over
  the line it came from, Google-Translate style, on a translucent blurred plate. The side panel
  keeps the original text next to the translation.
- **Target language is respected** — picked in the panel, applied immediately in the overlay.
  Language names are always written in their own language (English, Русский, Українська, Deutsch,
  Français, Español, Italiano, Português, Polski, Türkçe, 中文, 日本語, 한국어).
- **Glass panel in the tray** — light glassmorphism, pixel fonts, square window corners disabled
  so the rounded panel has real transparent corners, drag it by the header, hide it with the
  “—” button. Settings: hotkey, OCR language, translation language, autostart, save folder.
- **Export** — copy image, copy recognised text, save PNG to `Pictures/ScreenGlass`, or share via
  the system share dialog.

## Install

### macOS 10.15+ (unsigned build)

1. Download `1-macOS-arm64-…` (Apple silicon) or `1-macOS-x86_64-…` (Intel): `.dmg` to install,
   `.zip`/`Portable.tar.gz` to run without installing.
2. The build is **not notarised** — on first launch use right click → **Open**, or
   `xattr -dr com.apple.quarantine /Applications/ScreenGlass.app`.
3. Allow **Screen Recording** (and **Accessibility** for the hotkey) in System Settings →
   Privacy & Security.

### Linux x64

- `2-Linux-x64-ScreenGlass-0.1.0.deb` — Debian/Ubuntu: `sudo apt install ./2-Linux-x64-…deb`
- `2-Linux-x64-ScreenGlass-0.1.0.rpm` — Fedora/RHEL: `sudo rpm -i 2-Linux-x64-…rpm`
- `2-Linux-x64-ScreenGlass-0.1.0.AppImage` — any distro: `chmod +x` and run
- `2-Linux-x64-ScreenGlass-Portable.tar.gz` — plain binary

Runtime dependencies: WebKitGTK 4.1, GTK 3, and for OCR `tesseract-ocr` plus the wanted language
packs (for example `tesseract-ocr-rus`). Wayland capture goes through the XDG desktop portal
(PipeWire); the portal dialog must be confirmed on every capture. Global hotkeys are limited on
Wayland — if they are unavailable the app says so and keeps working from the tray.

### Windows 10/11 x64

- `3-Windows-x64-ScreenGlass-0.1.0-Setup.exe` — per-user NSIS installer
- `3-Windows-x64-ScreenGlass-Portable.zip` — unzip and run `screenglass.exe`

## Verify your download

`SHA256SUMS.txt` lists every asset:

```bash
sha256sum -c SHA256SUMS.txt          # Linux
shasum -a 256 -c SHA256SUMS.txt      # macOS
Get-FileHash <file> -Algorithm SHA256  # Windows PowerShell
```

## Known limits in 0.1.0

- macOS and Linux builds are compiled and tested in CI but have not been smoke-tested on real
  hardware by the maintainer yet. Please report anything odd in Issues.
- Apple Vision does not expose per-line boxes through the current bindings, so on macOS the
  translation is drawn on one plate over the selection instead of line by line.
- Translation uses the public `translate.googleapis.com` endpoint and needs network access; only
  the recognised text is sent.
- Code signing is not configured: Windows SmartScreen and macOS Gatekeeper will ask for
  confirmation.

**Full changelog:** https://github.com/kroniksdwdwd/ScreenGlass/commits/v0.1.0
