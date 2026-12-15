# ScreenGlass 0.1.5

Print Screen now works as the capture hotkey, and the translation window can switch languages.

## Added

- **Language picker in the translation window.** A button to the right of *Hide on image* opens
  the full language list upward. Picking a language saves it and re-translates the current region
  right away, both in the panel and on the image.

## Fixed

- **The recorder accepts Print Screen.** Chromium on Windows does not send a `keydown` event for
  Print Screen, so the key never became the candidate. The recorder now listens for `keyup` as
  well, and the same fix covers Pause.
- **"Use Print Screen" shortcut.** A small link under the recorder sets the key directly. This
  also helps on Windows 11 when *Settings → Accessibility → Keyboard → Use the Print screen key
  to open Snipping Tool* is enabled and the system opens the snipping overlay instead of passing
  the key to the window.

Everything else is unchanged from 0.1.4, including single-key hotkeys, the Linux OCR fix and the
Windows corner fix.

## Downloads

- **macOS** — `arm64` and `x86_64` builds as `.dmg`, `.zip` and `.app.tar.gz`
- **Linux** — `.AppImage`, `.deb` and `.rpm`; OCR needs the system `tesseract-ocr`
- **Windows** — `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset.
