# Security policy

## Supported versions

| Version | Supported |
| --- | --- |
| 0.1.x | Yes |

## Reporting a vulnerability

Open a private report through GitHub Security Advisories
(<https://github.com/kroniksdwdwd/ScreenGlass/security/advisories/new>) instead of
a public issue. Please include the platform, version and reproduction steps.

## What ScreenGlass touches

- **Screen contents** are captured locally and kept in memory for the overlay
  session only. Screenshots are written to disk only when you press Save.
- **Clipboard**: reading and writing happens on explicit user action.
- **Network**: the only outbound request is the translation of the recognised
  text to `translate.googleapis.com`. The screenshot is never uploaded. If you
  do not use translation, the app makes no network requests at all.
- **Autostart**: creates a per-user entry (`HKCU\...\Run` on Windows, a
  LaunchAgent on macOS, `~/.config/autostart` on Linux). Removing the toggle
  removes the entry.

## Builds

Release binaries are built by GitHub Actions from the tagged commit. macOS
builds are unsigned unless Apple Developer secrets are configured, so Gatekeeper
will warn on first launch — see [docs/MACOS_INSTALLATION.md](docs/MACOS_INSTALLATION.md).
