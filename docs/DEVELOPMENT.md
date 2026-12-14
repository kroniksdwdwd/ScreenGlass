# Development

## Layout

```
src/                    shared frontend (no framework)
  index.html            tray panel + settings, hotkey and language views
  overlay.html          capture overlay, toolbar and OCR side panel
  bridge.js             invoke/listen wrapper + browser mock backend
  panel.js              panel logic, hotkey recorder, environment view
  overlay.js            selection, annotations, export, OCR and translation
  panel.css overlay.css light glassmorphism theme
  assets/fonts/         vendored Pixelify Sans + Silkscreen (OFL 1.1)
src-tauri/src/
  lib.rs                builder, plugins, window events, CLI arguments
  commands/mod.rs       the complete Tauri command surface
  core/                 capture, drawing, ocr, clipboard, translation, storage
  platform/             windows.rs, macos.rs, linux.rs behind cfg(target_os)
  tray.rs shortcuts.rs overlay.rs autostart.rs settings.rs state.rs
qa/                     scripts, screenshots, reports
tests/frontend/         Node test-runner checks for the shared UI
```

## Running

```bash
npm run tauri dev
```

The panel is a second window (`panel`) next to the overlay (`overlay`). Both are
frameless and transparent; the panel is positioned at the cursor and hides on
blur.

## Useful CLI flags

`screenglass --capture`, `--panel`, `--settings`, `--hotkey`, `--tray`. Arguments
from a second launch are forwarded to the running instance by the
`single-instance` plugin.

## Frontend ↔ backend

`window.SG.invoke(command, payload)` wraps `__TAURI__.core.invoke` and exposes a
mock implementation when the page is opened in a normal browser, so the UI can be
developed without the Rust side. Events: `capture-ready`, `capture-error`,
`settings-changed`, `refresh`.

All commands return `Result<T, String>`; the string is user-facing English.

## Adding a platform feature

1. Add the function to `src-tauri/src/platform/mod.rs` (shared signature).
2. Implement it in `windows.rs`, `macos.rs` and `linux.rs`.
3. Expose it through `commands/mod.rs` and register it in `lib.rs`.
4. Document the limits in [PLATFORM_SUPPORT.md](PLATFORM_SUPPORT.md).
