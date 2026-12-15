# ScreenGlass 0.1.3

Linux fix: OCR works again in the AppImage.

## Fixed

- **Tesseract no longer fails with `version 'OPENSSL_3.3.0' not found`.** The AppImage
  exports its own `usr/lib` through `LD_LIBRARY_PATH`, and the child `tesseract` process
  inherited it, so the distro binary loaded the bundled OpenSSL instead of its own and
  refused to start. This broke OCR on SteamOS, Arch and other rolling releases.
  Tesseract now starts with a clean loader environment (`LD_LIBRARY_PATH` and
  `LD_PRELOAD` removed) and uses the libraries it was built against.

Everything else is unchanged from 0.1.2, including the Windows corner fix.

## Downloads

- **macOS** — `arm64` and `x86_64` builds as `.dmg`, `.zip` and `.app.tar.gz`
- **Linux** — `.AppImage`, `.deb` and `.rpm`; OCR needs the system `tesseract-ocr`
- **Windows** — `Setup.exe` installer and a portable `.zip`

`SHA256SUMS.txt` lists checksums for every asset.
