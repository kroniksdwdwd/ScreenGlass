# Installing ScreenGlass on macOS

ScreenGlass is distributed as an unsigned build unless Apple Developer secrets
are configured in the release workflow. This is stated openly: nothing is
fake-signed and nothing pretends to be notarised.

## 1. Install

1. Download `ScreenGlass.dmg` from the release page.
2. Open it and drag **ScreenGlass** into **Applications**.
3. Eject the disk image.

`ScreenGlass-macOS.zip` contains the same `.app`; `ScreenGlass-macOS-Portable.tar.gz`
is a plain archive for people who prefer to unpack it themselves.

## 2. First launch and Gatekeeper

macOS blocks unsigned apps downloaded from the internet. Two supported ways:

**A. Context menu**

1. Open **Applications** in Finder.
2. Right-click (or Control-click) **ScreenGlass** and choose **Open**.
3. Confirm **Open** in the dialog.

**B. System Settings**

1. Try to open the app once; macOS shows a warning.
2. Open **System Settings → Privacy & Security**.
3. Scroll to *Security* and press **Open Anyway** next to ScreenGlass.

If the app is still flagged, remove the quarantine attribute explicitly:

```bash
xattr -dr com.apple.quarantine /Applications/ScreenGlass.app
```

## 3. Screen Recording permission

ScreenGlass cannot capture anything until macOS allows it:

1. Start a capture (`Alt + Q`).
2. macOS opens **System Settings → Privacy & Security → Screen Recording**.
   Enable the switch next to ScreenGlass.
3. **Quit ScreenGlass completely** (tray → Quit ScreenGlass) and start it again.

macOS requires the restart: the permission is read once at process start.

## 4. Hotkey

`Alt + Q` is registered through Carbon `RegisterEventHotKey`; no Accessibility
permission is required. `Alt` is the Option key on a Mac keyboard.

## Uninstalling

Quit the app, then:

```bash
rm -rf /Applications/ScreenGlass.app
rm -f ~/Library/LaunchAgents/com.screenglass.app.plist
rm -rf ~/Library/Application\ Support/com.screenglass.app
```

Disable *Launch at login* in the panel first if you enabled it.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| App is "damaged and can't be opened" | `xattr -dr com.apple.quarantine /Applications/ScreenGlass.app` |
| Capture produces a black image | Screen Recording permission is missing; grant it and restart the app. |
| Hotkey does nothing | Another app owns `Alt + Q`; change it in the panel. |
| OCR finds nothing | The selection may be too small or the text too low-contrast; try a tighter region. |
