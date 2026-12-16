# ScreenGlass 0.1.11

Text annotations on screenshots work again.

## Fixed

- **Text tool.** After choosing the Text tool and clicking inside the selected region, the
  dashed text box appeared, but typing did nothing. The textarea was focused inside the
  pointer handler, and the browser's default mousedown focus change immediately blurred
  and closed the editor. Focus is now applied on the next tick after the click, the
  pointerdown default is prevented, and the editor state is cleared before hiding so the
  blur handler cannot commit or re-enter unexpectedly.
- Typed text is committed with Enter (or by clicking elsewhere) and behaves like the
  other annotations: colour, thickness-based size, undo/redo and export.

## Downloads

- **macOS** - `arm64` and `x86_64` builds as `.dmg`, `.zip` and `Portable.tar.gz`
- **Linux** - `.AppImage`, `.deb` and `.rpm`; OCR is bundled, no extra package needed
- **Windows** - `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset. Assets are ordered macOS -> Linux -> Windows.
