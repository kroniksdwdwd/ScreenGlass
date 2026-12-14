# Changelog

All notable changes to ScreenGlass are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
