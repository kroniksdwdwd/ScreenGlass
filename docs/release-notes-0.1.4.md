# ScreenGlass 0.1.4

Bind single keys as the capture hotkey: `Print Screen`, `Delete`, `Home`, `F8` and friends.

## Added

- **Single-key hotkeys.** The hotkey editor no longer insists on a modifier. Function keys
  (`F1`–`F24`), `Delete`, `Insert`, `Home`, `End`, `Page Up`, `Page Down`, `Print Screen`,
  `Scroll Lock`, `Pause`, the arrow keys and media/volume keys can be bound on their own.
  Combinations with Alt, Ctrl, Shift or Super still work for every key, and letters and digits
  still need a modifier so they cannot break typing.

  A single-key hotkey is grabbed system-wide: while it is bound, the key reaches ScreenGlass
  instead of the focused application. That is what makes `Print Screen` useful, and it is worth
  remembering before binding `Home` or `Delete`.

## Changed

- The recorder names keys properly (`Print Screen`, `Page Up`, `Num Add`, `Media Next`,
  `Volume Up`) and shows a clear reason when a bare letter or digit is rejected.

Everything else is unchanged from 0.1.3, including the Linux OCR fix and the Windows corner fix.

## Downloads

- **macOS** — `arm64` and `x86_64` builds as `.dmg`, `.zip` and `.app.tar.gz`
- **Linux** — `.AppImage`, `.deb` and `.rpm`; OCR needs the system `tesseract-ocr`
- **Windows** — `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset.
