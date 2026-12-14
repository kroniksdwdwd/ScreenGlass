# ScreenGlass 0.1.2

A small fix for the Windows panel.

## Fixed

- **No more black corners.** The panel used to draw its own 20 px rounded glass edge on top
  of an opaque webview surface, so the corners showed dark triangles. The panel now relies on
  the native Windows 11 window rounding and the glass fills the entire window, so the corners
  are clean everywhere. Windows 10, remote sessions, Linux and macOS get square corners.

## Downloads

Grab the build for your platform from the assets below:

- **macOS** — universal `.dmg` and `.app.tar.gz`
- **Linux** — `.AppImage`, `.deb` and `.rpm`
- **Windows** — installer `.msi` / `.exe` and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset.
