# Contributing to ScreenGlass

Thanks for helping! This project is a Tauri v2 application: a Rust core
(`src-tauri/`) and one shared vanilla-JS frontend (`src/`).

## Quick start

```bash
npm install
npm run tauri dev
```

Linux needs the packages listed in [docs/BUILDING.md](docs/BUILDING.md).

## Before opening a pull request

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml --all
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --all-targets
npm run test:frontend
```

All four must pass. CI runs the same commands on Windows, Linux and macOS.

## Rules

- Keep the frontend framework-free: no React, Vue, Svelte or Electron.
- Keep the Tauri command set identical on every platform; platform differences
  belong in `src-tauri/src/platform/` behind `cfg(target_os)`.
- Never invent capabilities. If a platform cannot do something (for example
  global hotkeys on Wayland), say so in the UI and in the docs.
- User-facing strings are English; language names are written in their own
  language (autonyms).
- The app icon must be produced with `qa/scripts/make-icon.ps1` (corner-bracket
  mark) and applied with `npx tauri icon qa/assets/icon-source.png`.

## Commit style

Short imperative subjects (`fix: keep overlay cover in exports`). Reference the
issue number when there is one.
