<img src="assets/HecLoop.png" align="right" width="64" alt="HecLoop logo">

# HecLoop

A lightweight keyboard and mouse automation tool written in Rust.

Portable. No installation required.

**[Download for Windows](https://github.com/hector-geek/HecLoop/releases/latest/download/HecLoop.exe)** · [All releases](https://github.com/hector-geek/HecLoop/releases) · [Documentation](docs/INDEX.md)

Windows 10 (22H2) and Windows 11, 64-bit. Linux support is planned.

<table>
  <tr>
    <td width="50%" align="center">Main Window — Dark<br><a href="docs/screenshots/main-dark-en.png"><img src="docs/screenshots/main-dark-en.png" alt="Dark main window with two repeating actions and one held key" width="100%"></a></td>
    <td width="50%" align="center">Main Window — Light<br><a href="docs/screenshots/main-light-en.png"><img src="docs/screenshots/main-light-en.png" alt="Light main window with the same actions and target controls" width="100%"></a></td>
  </tr>
</table>

## Features

- Repeat keystrokes and mouse clicks or hold a key or button down.
- Set independent intervals for up to 15 actions per profile.
- Choose your own activation key.
- Limit input to one application or detect Diablo and Path of Exile automatically.
- Save multiple profiles and import or export them as `.tkc` files.
- Control automation from the system tray.
- Check for updates manually or turn on automatic updates.
- Switch between light and dark themes.

## Getting started

1. Download `HecLoop.exe`, [verify the file](docs/RELEASES.md#download-and-verify), and run it.
2. Open a blank document in Notepad. Select it under **Window / process**.
3. Under **Actions**, turn on the row for the `1` key. Leave **Hold** off.
4. Set **Interval** to `1000` and press Enter.
5. Switch to Notepad and press the middle mouse button. A `1` should appear about once a second. Press the same button again to stop.

Change the shortcut under **Activation key**. You can also use **Start** and **Stop** in the main window. Input pauses when your selected window loses focus.

Open **?** for help or to check for updates. Automatic updates are off by default. Windows keeps your profiles and settings in your user account. Export a profile before moving it to another computer.

Check the rules of each application before using automation.

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">Help — Dark<br><a href="docs/screenshots/help-dark-en.png"><img src="docs/screenshots/help-dark-en.png" alt="Dark Help window with setup instructions and update controls" width="100%"></a></td>
    <td width="50%" align="center">Help — Light<br><a href="docs/screenshots/help-light-en.png"><img src="docs/screenshots/help-light-en.png" alt="Light Help window with target modes and row indicators" width="100%"></a></td>
  </tr>
  <tr>
    <td width="50%" align="center">Action Categories<br><a href="docs/screenshots/action-dark-en.png"><img src="docs/screenshots/action-dark-en.png" alt="Action list grouped by mouse input and number keys" width="100%"></a></td>
    <td width="50%" align="center">Activation Keys<br><a href="docs/screenshots/activation-light-en.png"><img src="docs/screenshots/activation-light-en.png" alt="Activation key list with Middle mouse selected" width="100%"></a></td>
  </tr>
</table>

Select any screenshot to see it at full size. All six show the same sample profile under Wine.

## Documentation

- [Using HecLoop](docs/USAGE.md) covers actions, profiles, search, and troubleshooting.
- [Updates and migration](docs/UPDATES.md) explains how to update or move from TenKeyClicker.
- [Known limitations](docs/LIMITATIONS.md) covers Windows input and device behavior.
- See the [changelog](CHANGELOG.md) for a summary of each version.

## Building from source

Run `.\tools\build_windows.ps1` from an x64 Developer PowerShell in the repository root. The [build guide](docs/BUILD.md) lists the prerequisites, tests, and output files.

## License

[MIT](LICENSE) · [Hector Geek](https://github.com/hector-geek)
