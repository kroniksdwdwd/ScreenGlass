# Changelog

All notable changes to ScreenGlass are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.10] - 2026-12-16

### Fixed

- **Idle memory usage on Windows.** The settings panel and the capture overlay used
  to be created hidden at startup and kept alive forever, so two WebView2 renderers
  (about 200 MB) sat in the tray even when no menu was open and no screenshot was
  being taken. Both windows are now created on demand and their WebView2 processes
  are destroyed as soon as they close, so ScreenGlass idles at roughly 10-15 MB with
  no WebView2 processes; memory is only used while the panel or the overlay is
  actually open. Linux and macOS keep their preloaded windows and are unchanged.
- Closing the last on-demand window on Windows no longer exits the tray app; only
  Quit does.
- Measured on the installed 0.1.10 build (Windows 11 x64): tray after launch about
  14 MB with zero WebView2 processes (0.1.9: about 200 MB); after closing the panel
  or overlay all WebView2 processes exit and the tray process is back to about 30 MB
  working set (~6 MB private). The panel itself runs WebView2 only while it is open
  (about 360 MB working set in total, ~190 MB private, only for that time).
- **Text tool on the screenshot.** Choosing the Text tool and clicking inside the
  selected region showed the dashed text box, but nothing could be typed: focusing
  the textarea inside the pointer handler was immediately undone by the browser's
  default mousedown focus change, which blurred and closed the editor. The editor now
  takes focus on the next tick, pointerdown no longer steals it, and closing clears
  the editor state before hiding so the blur handler cannot commit or re-enter
  unexpectedly. Text is committed on Enter or when clicking elsewhere.
- **Text size.** The toolbar slider that controls pen/arrow thickness now switches to a
  12-120 px text size control (labelled in px) when the Text tool is selected. Dragging
  it resizes the text being typed live, and the chosen size is remembered for the next
  text annotation; switching back to Pen/Arrow restores the 2-14 thickness slider.

## [0.1.9] - 2026-12-16

### Changed

- **Offline OCR runs first.** The bundled Tesseract build is now the primary engine and
  Windows.Media.Ocr / Apple Vision are only the fallback. Windows OCR without the CJK packs returns
  noise (`01 LI`, `01 El LI Ch`) for Asian lines, so it can no longer shadow the good result. The
  "Trying the offline OCR engine…" notice is gone.

### Fixed

- A hung Tesseract worker could leave the overlay permanently busy after an Asian line: no text
  panel and no translation for any later capture. The bundled engine now has a 45 second timeout,
  a stale busy flag is cleared automatically, and the system engine takes over.
- A single failed per-line translation request (rate limit, provider error) cancelled the whole
  batch. Other lines are now translated normally and only a line that still fails keeps its
  original text; an error is reported only when nothing could be translated.

## [0.1.8] - 2026-12-16

First public release after 0.1.5. The work was planned as 0.1.6 (recognition), 0.1.7 (translation)
and 0.1.8 (fonts, settings, export); only the last increment was published, so this build contains
all three and the version jumps over the two unpublished ones.

### Added

- **Bundled offline OCR engine.** Tesseract.js plus traineddata for all 13 menu languages ship with
  the app, so recognition no longer depends on installed Windows language packs and Linux no longer
  needs `tesseract-ocr`. No network, no API key.
- **Automatic second OCR pass** when the system engine returns nothing or skips whole lines; the
  results are merged per line, with the script matching the picture winning the text band.
- **Optional `ocr.space` fallback** for the rare case when both local engines find nothing; off by
  default, the region is uploaded only then.
- **Per-line translation** — each recognised line is its own request, so mixed-language screenshots
  get one detection per line instead of one for the whole block.
- **Translation font setting** — pixel (default), system, or the bundled **Terraria (Andy Bold)**
  face. Chinese, Japanese and Korean always keep the bundled Noto fonts.
- **Change the screenshots folder** with the native picker, plus *Default* to return to
  `Pictures/ScreenGlass`.
- **Unsupported-language notice**: a red toast and a note in the translation panel when lines are
  left unchanged because their language is not in the menu.

### Fixed

- CJK lines returned as Latin noise (`01 El LI Ch`, `01 ц`) on machines without the CJK Windows
  language pack; the bundled engine now supplies the real text.
- Language labels in front of a colon (`Deutsch:`, `中文：`) are no longer translated, renamed to the
  target language or duplicated across columns.
- Duplicate translation lines in two-column text.

### Changed

- **Beautify only rounds the corners** now: no frame, padding or shadow, transparent background,
  and the export is always PNG (the format selector is disabled while it is on).

## [0.1.5] - 2026-12-15

### Added

- **Translation language picker in the translation window.** A button next to *Hide on image*
  opens the full language list upward; choosing a language saves it and immediately re-translates
  the current region on the image.

### Fixed

- **Print Screen can be bound as the capture hotkey.** Chromium on Windows does not send a
  `keydown` event for Print Screen, so the recorder never saw the key and the candidate stayed
  empty. The recorder now also handles `keyup` for keys that only arrive that way (Print Screen
  and Pause).
- Added a **Use Print Screen** shortcut under the recorder. It sets the key directly, which also
  covers Windows 11 installations where the Snipping Tool setting swallows the key before the
  window sees it.

## [0.1.4] - 2026-12-15

### Added

- **Single-key hotkeys.** `Delete`, `Insert`, `Home`, `End`, `Page Up/Down`, `Print Screen`,
  `Scroll Lock`, `Pause`, `F1`–`F24`, the arrow keys and the media/volume keys can now be bound
  on their own, without a modifier. Combinations still work for any key, and letters and digits
  still require Alt, Ctrl, Shift or Super so they cannot get in the way of typing. A single-key
  hotkey is grabbed system-wide, so the key reaches ScreenGlass instead of the focused app while
  it is bound.

### Changed

- The hotkey recorder names every key properly (`Print Screen`, `Page Up`, `Num Add`, media
  keys) and explains why a bare letter or digit is rejected.

## [0.1.3] - 2026-12-15

### Fixed

- OCR on Linux AppImages no longer fails with `version 'OPENSSL_3.3.0' not found`.
  The AppImage exports its own `usr/lib` through `LD_LIBRARY_PATH`, and that leaked into
  the `tesseract` child process, so the distro binary loaded the bundled OpenSSL and
  refused to start on SteamOS, Arch and other rolling releases. Tesseract is now spawned
  with a clean loader environment and uses the system libraries it was built against.

## [0.1.2] - 2026-12-14

### Fixed

- Removed the black triangles in the panel corners on Windows. The panel now uses the native
  Windows 11 window rounding and its glass surface fills the whole window, so there is no
  opaque webview background peeking through a CSS radius that is larger than the system clip.
  On Windows 10, in remote sessions and on Linux/macOS the corners are square.

## [0.1.1] - 2026-12-14

### Added

- **Translation service setting.** Pick the engine in the panel: Google Translate or MyMemory
  need no key, DeepL and Yandex accept a free API key that stays in the local `settings.json`.
  Google now falls back to a second endpoint instead of failing with HTTP 429, and the app
  reports “rate-limited” instead of a generic error.
- In-place, line-by-line translation: every recognised line is translated on its own and
  painted over the original words on a blurred glass plate, Google-Translate style, with the
  font auto-fitted to the line. The side panel still keeps the original and the translation.
- The overlay now re-runs OCR and translation automatically after the selection is moved or
  resized, and stale results are discarded instead of covering the old region.
- Panel window controls: the header drags the window, a “—” button hides the panel to the tray,
  and the panel has real transparent corners.
- New corner-bracket application icon (the same mark as the in-app logo) used by the app, the
  tray, the installer and the README; generated reproducibly by `qa/scripts/make-icon.ps1`.
- README redesigned with a centred logo, release/platform badges, download and source buttons,
  and fresh screenshots.

### Changed

- Release assets carry a platform prefix and the version so the Releases page is ordered
  `1-macOS-*`, `2-Linux-*`, `3-Windows-*`; `SHA256SUMS.txt` is computed once from the final
  published assets.
- The release workflow builds only the bundles each platform actually ships.

### Fixed

- `rustfmt` formatting of the line-translation guard (CI code-quality job).
- Status and warnings are shown in the panel subtitle now that the header chip became a button.

## [0.1.0] - 2026-12-14

### Added

- Full-screen capture overlay with region selection, move and eight resize handles.
- Annotation tools: pen, arrow, text, five colours, stroke width, undo/redo.
- OCR of the selection: Windows.Media.Ocr, Apple Vision, Tesseract on Linux.
- Translation of recognised text into 13 languages, with the translated text drawn
  over the captured region on a blurred translucent plate (toggleable) while the
  side panel keeps the original text.
- Copy image, copy text, copy translation, save PNG/JPEG, share to a temporary file.
- Tray menu and glass panel: capture, settings, hotkey, translation language,
  launch at login, quit.
- Global hotkey, editable from the panel, with honest per-platform support notes.
- Native autostart on Windows, macOS and Linux.
- Light glassmorphism theme with vendored pixel fonts (Pixelify Sans, Silkscreen).
- Pixel-art application icon generated from a 16×16 source grid.
- GitHub Actions: CI on four targets, code quality, tagged releases with
  installers, portable archives and SHA256 checksums.
