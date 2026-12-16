# ScreenGlass 0.1.8

Offline OCR for every menu language, translation that understands language labels, a selectable
translation font, and a simpler Beautify.

## Why 0.1.8 and not 0.1.6?

The work after 0.1.5 was planned as three increments: **0.1.6** (recognition engine), **0.1.7**
(per-line translation and language handling) and **0.1.8** (fonts, settings and export). Only the
last one was published, so this is the first public build after 0.1.5 and it contains all three.
The version number is a jump, not a missing release: there is no 0.1.6 or 0.1.7 to download.

## Added

- **Bundled offline OCR engine.** Tesseract.js and the traineddata for all 13 menu languages
  (English, Russian, Ukrainian, German, French, Spanish, Italian, Portuguese, Polish, Turkish,
  Chinese, Japanese, Korean) ship inside the app. Recognition no longer depends on the Windows
  language packs, and Linux no longer needs the system `tesseract-ocr` package. Nothing is
  uploaded and no API key is required.
- **Automatic second pass.** When the system engine finds no text or skips whole lines, the
  bundled engine reads the same region and the results are merged line by line, so a screenshot
  with Chinese, Japanese or Korean text is no longer returned half empty.
- **Optional online OCR.** `ocr.space` can be used as a last resort when the local engines return
  nothing. It is off by default and the region is uploaded only in that case; add your own free
  key if the public test key is rate-limited.
- **Per-line translation.** Every recognised line is sent as its own request, so each line gets
  its own language detection instead of one language for the whole screenshot.
- **Translation font.** Settings → *Translation font* offers the ScreenGlass pixel font, the
  regular system font, or **Terraria (Andy Bold)**, which is bundled with the app. The choice
  applies to the panel and to the text painted on the screenshot. Chinese, Japanese and Korean
  always keep their bundled Noto fonts.
- **Change the screenshots folder.** Saving → *Change folder* opens the native folder picker and
  remembers the choice; *Default* returns to `Pictures/ScreenGlass`.
- **Language not supported notice.** Lines written in a language outside the 13-language menu are
  left untouched, and the app now says so: a red toast in the corner and a note in the
  translation panel.

## Fixed

- **CJK lines no longer come back as Latin garbage.** On machines without the Chinese, Japanese
  or Korean Windows language pack, Windows OCR produced lines like `01 El LI Ch` or `01 ц`. The
  merge now prefers the line whose script matches the picture, so `この行は日本語です。` and
  `이 줄은 한국어입니다.` survive.
- **Language names are no longer translated.** In two-column text such as `Deutsch: Der Bericht…`
  the provider used to translate the label itself (`Deutsch:` became `Герман:`, or the target
  language's own name). A label in front of a colon is now kept exactly as written and only the
  text after it is translated.
- **No more duplicated or mislabelled columns.** The two-column sample now produces one distinct
  line per source line, with the original language names intact.

## Changed

- **Beautify is now just rounded corners.** It no longer adds a frame, padding or shadow: the
  exported image keeps its size, gets rounded corners and a transparent background, so it sits on
  any colour. Because JPEG cannot store transparency, a rounded export is always saved as PNG and
  the format selector is disabled while Beautify is on.

## Downloads

- **macOS** — `arm64` and `x86_64` builds as `.dmg`, `.zip` and `Portable.tar.gz`
- **Linux** — `.AppImage`, `.deb` and `.rpm`; OCR is bundled, no extra package needed
- **Windows** — `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset. Assets are ordered macOS → Linux → Windows.
