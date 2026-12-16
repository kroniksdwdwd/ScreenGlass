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
- **Linux and macOS are unchanged**: their preloaded windows stay as before (about 70 MB,
  which is expected there).

## Downloads

- **macOS** - `arm64` and `x86_64` builds as `.dmg`, `.zip` and `Portable.tar.gz`
- **Linux** - `.AppImage`, `.deb` and `.rpm`; OCR is bundled, no extra package needed
- **Windows** - `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset. Assets are ordered macOS -> Linux -> Windows.
