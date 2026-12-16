# Building from source

## Requirements

- Rust 1.85+ (`rustup default stable`)
- Node.js 20+ and npm
- The Tauri v2 system dependencies for your platform

## Windows

- Visual Studio 2022 Build Tools with *Desktop development with C++*
- WebView2 Runtime (preinstalled on Windows 10/11)

```powershell
npm install
npm run tauri build
```

Artifacts: `src-tauri\target\release\bundle\nsis\ScreenGlass_<version>_x64-setup.exe`
and `src-tauri\target\release\screenglass.exe`.

## macOS

```bash
xcode-select --install
npm install
npm run tauri build
```

Artifacts: `src-tauri/target/release/bundle/dmg/ScreenGlass_<version>_*.dmg` and
`.../macos/ScreenGlass.app`. Unsigned builds run after the usual Gatekeeper
confirmation; signing requires `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`,
`APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID`.

## Linux

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libxcb1-dev libxrandr-dev libdbus-1-dev libpipewire-0.3-dev \
  libwayland-dev libegl-dev libgbm-dev libdrm-dev libclang-dev pkg-config
npm install
npm run tauri build
```

Artifacts: `.deb`, `.rpm` and `.AppImage` under
`src-tauri/target/release/bundle/`.

## Icons

The app icon is the same corner-bracket mark that is drawn inside the panel: a light
glass tile (`#ffffff` в†’ `#dce8fb`) with four rounded blue brackets (`#5f93d8`).
Regenerate the source PNG and the README logo with:

```powershell
powershell -ExecutionPolicy Bypass -File qa/scripts/make-icon.ps1
npx tauri icon qa/assets/icon-source.png
```

The script writes `qa/assets/icon-source.png` (1024Г—1024) and `docs/logo.png` (512Г—512);
`tauri icon` then produces `.ico`, `.icns` and the png set in `src-tauri/icons/`.

## Checks

```bash
cargo test --manifest-path src-tauri/Cargo.toml --all-targets
npm run test:frontend
```
