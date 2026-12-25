<img src="docs/app.png" alt="Advanced Trackpad's settings window, with a map of the touchpad and the controls for its right edge">

# Advanced Trackpad

Turns the edges and corners of a Windows touchpad into controls. Slide the right edge for volume, the left for brightness, the top to seek and the bottom to skip a track, then change any of it.

[Download](https://github.com/abanoubnasser1/advanced-trackpad/releases/latest) · [Website](https://abanoubnasser.com/AdvancedTrackpad)

## What it does

- **Edges:** 13 ready controls, from volume and zoom to tabs, desktops and window opacity, or an action of your own for each direction
- **Corners:** tap, double-tap and hold, each with its own action
- **Three, four and five fingers:** taps and swipes
- **Layers:** hold Ctrl, Alt or Shift for another set of controls
- **App profiles:** different gestures in different programs, or none at all
- **Actions:** shortcuts, programs, files, websites, PowerShell, typed text and several steps in a row
- **Feel:** edge widths in millimetres, speed, travel, and a pointer that stays still while you slide
- **English and Arabic**

## Requirements

A laptop with 64-bit Windows 10 or 11, from any maker. The touchpad has to be the kind that tells Windows where each finger is, which Microsoft calls a [Precision Touchpad](https://support.microsoft.com/windows/touch-gestures-for-windows-a9d28305-4818-a5df-4e2b-e5590f850741). Most laptops from the last several years have one. If yours doesn't, the app says so; a newer touchpad driver from the laptop's maker may fix it. The installer isn't code-signed, so Windows may show a SmartScreen warning or, with Smart App Control on, refuse to run it.

## Good to know

- Windows has its own three and four finger gestures. Set them to *Nothing* in Settings > Bluetooth & devices > Touchpad before giving those fingers a job here.
- Gestures can't act on programs running as administrator unless Advanced Trackpad does too. That's a Windows rule.
- The keyboard backlight isn't supported: Windows has no standard way for a program to set it.
- Settings live in `%APPDATA%\com.abanoubnasser.advanced-trackpad\settings.json`. The only thing it goes online for is asking GitHub whether there is a new version, which you can switch off under General.

## Building

```
cargo test --workspace
cd app && npx @tauri-apps/cli@2 build
```

The built `advanced-trackpad.exe` is also its own installer: rename it to anything with "setup" in it and it shows the setup window. `--silent` installs without one, and `--uninstall` removes it.

## Releasing

Publish a release on GitHub with a new tag such as `v1.1.0`. The build takes its version from the tag and adds the setup file to the release, and installed copies update themselves from there.

`core` holds the gesture recogniser and settings and runs anywhere. `app` is the Windows side. `ui` is plain HTML that also opens in a browser with made-up data.

The code is under the MIT licence. The typeface is [Lama Sans](https://www.behance.net/gallery/133364799/Lama-Sans-Typeface) by Baianat, which they offer free for personal and commercial projects; it isn't covered by the MIT licence. Made by [Abanoub Nasser](https://abanoubnasser.com).
