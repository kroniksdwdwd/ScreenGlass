# ScreenGlass 0.1.1

In-place translation that behaves like Google Translate on images, a movable panel with real
transparent corners, and a new app icon. Same native Rust + Tauri core on Windows, macOS and Linux.

## What changed in 0.1.1

- **Choose your translation service.** New *Translation service* screen in the panel: Google
  Translate and MyMemory need no key; DeepL and Yandex take a free API key, stored only in the
  local settings file. Google now retries through a second endpoint instead of failing when the
  main one rate-limits, and the app shows a clear “rate-limited” message.
- **Line-by-line translation.** Every recognised line is translated separately and painted over
  the line it came from — blurred glass plate, auto-fitted font, side panel keeps the original.
  No more one big plate over the whole selection.
- **Live re-translation.** If you move or resize the selection after translating, ScreenGlass
  re-runs OCR and translation for the new region automatically; answers for the old region are
  discarded instead of being drawn in the wrong place.
- **Panel window controls.** Drag the panel by its header, hide it with the “—” button (it lives
  in the tray), and the rounded corners are now genuinely transparent — the desktop shows
  through, no black or grey corner blocks.
- **New icon.** The corner-bracket mark from the in-app logo is now the application, tray,
  installer and README icon on every platform. Pixel-art icon removed.
- **README** rebuilt: centred logo, badges, download/source buttons, fresh screenshots.
- **Releases** are ordered and named per platform: `1-macOS-*`, `2-Linux-*`, `3-Windows-*`, with
  `SHA256SUMS.txt` computed from the final published assets.

## Install

### macOS 10.15+ (unsigned)

Download `1-macOS-arm64-…` (Apple silicon) or `1-macOS-x86_64-…` (Intel): `.dmg` to install,
`.zip` / `Portable.tar.gz` to run without installing. The build is **not notarised** — right
click → **Open** on first launch, or
`xattr -dr com.apple.quarantine /Applications/ScreenGlass.app`. Allow Screen Recording (and
Accessibility for the hotkey) in System Settings → Privacy & Security.

### Linux x64

- `2-Linux-x64-ScreenGlass-0.1.1.deb` — Debian/Ubuntu: `sudo apt install ./…deb`
- `2-Linux-x64-ScreenGlass-0.1.1.rpm` — Fedora/RHEL: `sudo rpm -i …rpm`
- `2-Linux-x64-ScreenGlass-0.1.1.AppImage` — any distro: `chmod +x` and run
- `2-Linux-x64-ScreenGlass-Portable.tar.gz` — plain binary

Runtime: WebKitGTK 4.1, GTK 3; OCR needs `tesseract-ocr` plus language packs. Wayland capture
goes through the XDG desktop portal (PipeWire), and global hotkeys are limited on Wayland — the
app says so and stays usable from the tray.

### Windows 10/11 x64

- `3-Windows-x64-ScreenGlass-0.1.1-Setup.exe` — per-user NSIS installer
- `3-Windows-x64-ScreenGlass-Portable.zip` — unzip and run `screenglass.exe`

## Verify your download

`SHA256SUMS.txt` lists every asset:

```bash
sha256sum -c SHA256SUMS.txt            # Linux
shasum -a 256 -c SHA256SUMS.txt        # macOS
Get-FileHash <file> -Algorithm SHA256  # Windows PowerShell
```

## Known limits

- macOS and Linux builds are compiled and tested in CI but still need a smoke test on real
  hardware — reports go to Issues.
- Apple Vision does not expose per-line boxes through the current bindings, so on macOS the
  translation is drawn as one plate over the selection instead of line by line.
- Translation uses the public `translate.googleapis.com` endpoint and needs network access; only
  recognised text is sent.
- No code signing: Windows SmartScreen and macOS Gatekeeper will ask for confirmation.

**Full changelog:** https://github.com/kroniksdwdwd/ScreenGlass/commits/v0.1.1
