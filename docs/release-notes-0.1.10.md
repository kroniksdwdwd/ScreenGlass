# ScreenGlass 0.1.10

On Windows, ScreenGlass now uses memory only while its panel is open or a screenshot is
being taken.

## Fixed

- **Idle memory usage on Windows.** The settings panel and the capture overlay window used
  to be created hidden at startup and kept alive forever in the tray, which kept two
  WebView2 renderers running all the time (around 200 MB even when the menu was closed and
  no screenshot was being taken).
- Both windows are now created on demand and their WebView2 processes are destroyed as
  soon as the panel closes or the capture overlay is dismissed. In the tray, ScreenGlass
  idles at roughly 10-15 MB with no WebView2 processes; memory is only used while the
  panel or the overlay is actually open.
- Closing the last on-demand window no longer terminates the tray app - only Quit exits
  ScreenGlass.
- Choosing a screenshots folder still works: the panel is kept alive while the native
  folder dialog is open and is released right after the choice is saved.
- **Text tool on the screenshot.** Choosing the Text tool and clicking inside the selected
  region showed the dashed text box, but nothing could be typed: focusing the textarea
  inside the pointer handler was immediately undone by the browser's default mousedown
  focus change, which blurred and closed the editor. The editor now takes focus on the
  next tick, pointerdown no longer steals it, and closing clears the editor state before
  hiding so the blur handler cannot commit or re-enter unexpectedly. Typed text is
  committed with Enter (or by clicking elsewhere) and works with undo/redo and colours.
- **Text size.** With the Text tool selected, the toolbar slider that controls pen/arrow
  thickness becomes a 12-120 px font-size slider (label shows the size in px). Dragging
  it resizes the text being typed live; the chosen size is remembered for the next text
  annotation, and switching back to Pen/Arrow restores the 2-14 thickness range.
- **Linux and macOS are unchanged**: their preloaded windows stay as before (about 70 MB,
  which is expected there).

## Memory in numbers (Windows 11 x64, installed 0.1.10 build)

- **Tray after launch:** about 14 MB, zero WebView2 processes (0.1.9 kept two hidden
  WebView2 windows alive: about 200 MB even when idle).
- **Panel open:** WebView2 processes start and use roughly 360 MB working set in total
  (about 190 MB private; the rest is shared Chromium pages) - only while the panel is
  actually on screen.
- **Panel closed:** all WebView2 processes exit, the tray process drops back to about
  30 MB working set (about 6 MB private).
- **Screenshot (overlay) open:** WebView2 runs again until the capture is finished; after
  Esc the processes exit and the app stays in the tray at about 30 MB.

## Downloads

- **macOS** - `arm64` and `x86_64` builds as `.dmg`, `.zip` and `Portable.tar.gz`
- **Linux** - `.AppImage`, `.deb` and `.rpm`; OCR is bundled, no extra package needed
- **Windows** - `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset. Assets are ordered macOS -> Linux -> Windows.
