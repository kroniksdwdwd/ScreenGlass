# ScreenGlass 0.1.9

The bundled offline OCR engine now runs first, so Chinese, Japanese and Korean are read on every
machine — and a stuck recognition can no longer leave the overlay without a text panel.

## Changed

- **Offline OCR is the primary engine.** The bundled Tesseract build (all 13 menu languages) now
  runs before Windows.Media.Ocr / Apple Vision instead of after them. Windows OCR on a machine
  without the CJK language packs returns Latin noise for Asian lines (`01 LI`, `01 El LI Ch`), so
  it is now only used as a fallback when the bundled engine finds nothing.
- The "Trying the offline OCR engine…" notice is gone: the offline engine is simply the first
  attempt, not a retry.

## Fixed

- **Asian text no longer blocks the next capture.** A Tesseract worker that hung on a CJK line left
  the overlay busy forever — no OCR text panel and no translation for anything afterwards. The
  bundled engine now has a 45 second timeout, a stale busy state is cleared automatically, and the
  system engine takes over instead.
- **One failed line no longer cancels the whole translation.** When a per-line request was
  rejected (rate limit, provider hiccup), the entire batch failed and nothing was translated. Other
  lines are now translated normally; a line that still fails keeps its original text, and an error
  is only reported when no line could be translated at all.
- OCR language notes in Settings now describe the new order (offline first, system as fallback).

## Downloads

- **macOS** — `arm64` and `x86_64` builds as `.dmg`, `.zip` and `Portable.tar.gz`
- **Linux** — `.AppImage`, `.deb` and `.rpm`; OCR is bundled, no extra package needed
- **Windows** — `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset. Assets are ordered macOS → Linux → Windows.
