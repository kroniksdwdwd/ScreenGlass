# Installation

## Windows 10/11

1. Download `ScreenGlass-Setup.exe` from the release page and run it.
   The installer is per-user (no administrator prompt) and installs into
   `%LOCALAPPDATA%\ScreenGlass`.
2. Alternatively use `ScreenGlass-Portable.zip`: extract it anywhere and run
   `screenglass.exe`. No registry entries are written except the optional
   autostart value you can enable in the panel.
3. The app starts in the notification area. Left-click the tray icon to open the
   panel, or press `Alt + Q` to start a capture.

Windows SmartScreen may warn about an unsigned build: choose *More info* в†’
*Run anyway*.

## macOS 11+

See [MACOS_INSTALLATION.md](MACOS_INSTALLATION.md) for Gatekeeper, quarantine and
the Screen Recording permission. In short: open the `.dmg`, drag ScreenGlass to
Applications, then allow it in System Settings в†’ Privacy & Security.

## Linux

### Debian / Ubuntu

```bash
sudo apt install ./ScreenGlass_0.1.8_amd64.deb
```

### Fedora / openSUSE

```bash
sudo dnf install ./ScreenGlass-0.1.8-1.x86_64.rpm
```

### AppImage (any distribution)

```bash
chmod +x ScreenGlass_0.1.8_amd64.AppImage
./ScreenGlass_0.1.8_amd64.AppImage
```

### Portable archive

```bash
tar -xzf ScreenGlass-Linux-Portable.tar.gz
./screenglass
```

### Wayland

Capture uses the XDG Desktop Portal. Make sure `xdg-desktop-portal` and a backend
(`xdg-desktop-portal-gnome` or `xdg-desktop-portal-kde`) are installed. Wayland
does not permit global hotkeys: bind `screenglass --capture` in your desktop's
keyboard settings, or use the tray menu.

## Verifying downloads

Every release ships `SHA256SUMS.txt`:

```bash
sha256sum -c SHA256SUMS.txt
```

```powershell
Get-FileHash .\ScreenGlass-Setup.exe -Algorithm SHA256
```
