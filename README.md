<img src="assets/HecLoop.png" align="right" width="64" alt="HecLoop logo">

# HecLoop

A lightweight keyboard and mouse automation tool. Written in Rust. Portable. No installation required.

**[Download for Windows](https://github.com/hector-geek/HecLoop/releases/latest/download/HecLoop.exe)** · [All releases](https://github.com/hector-geek/HecLoop/releases) · [Documentation](docs/INDEX.md)

Windows 10 (22H2) and Windows 11, 64-bit. [What’s new in 3.6.0](docs/releases/3.6.0.md)

<table>
  <tr>
    <td width="50%" align="center">Main Window — Dark<br><a href="docs/screenshots/main-dark-en.png"><img src="docs/screenshots/main-dark-en.png" alt="Dark main window with three enabled actions at different intervals" width="100%"></a></td>
    <td width="50%" align="center">Main Window — Mist Light<br><a href="docs/screenshots/main-light-en.png"><img src="docs/screenshots/main-light-en.png" alt="Light main window with the same actions and target controls" width="100%"></a></td>
  </tr>
</table>

## Features

- Repeat keystrokes and mouse clicks or hold a key or button down.
- Set independent intervals for up to 15 actions per profile.
- Choose your own activation key.
- Limit input to one application or detect Diablo and Path of Exile automatically.
- Save multiple profiles and import or export them as `.tkc` files.
- Start or stop actions, switch profiles, and select an application directly in the system tray.
- Check for updates manually or turn on automatic updates.
- Choose Dark or Mist Light and switch between English and Russian.

## Getting started

1. Download `HecLoop.exe`, [verify the file](docs/RELEASES.md#download-and-verify), and run it.
2. Open a blank document in Notepad and select it under **Application**.
3. Enable the `1` key under **Actions** and leave **Hold** off.
4. Set **Interval** to `1000` and press Enter.
5. Switch to Notepad and press the middle mouse button. Press it again to stop.

A `1` should appear about once a second.

Change the shortcut under **Activation key**, or use **Start** and **Stop**. Input pauses when the target loses focus. **Hold** keeps a key or button down instead of repeating it. Select a window by title, executable name, or PID. Use **Work everywhere** only if you want input sent to any active application.

**Human simulation** randomizes the timing between repeated actions. The minimum interval is 400 ms. Turning it off restores your original intervals. Path of Exile requires this mode. Switching to another application restores your previous preference.

Right-click the tray icon to change the profile, application, activation key, or settings. HecLoop remembers the window size, position, and monitor. **Start with Windows** follows your [Windows startup settings](docs/UPDATES.md#moving-the-portable-executable).

Open **?** for help, examples, release notes, and updates. Automatic checks are off by default. See how to [verify the update signature](docs/RELEASES.md#verify-the-signature).

HecLoop saves profiles and settings in the Windows registry. Use **•••** beside the profile name to export a profile before moving to another computer.

Check the rules of each application before using automation.

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">Tray — Dark<br><a href="docs/screenshots/tray-dark-en.png"><img src="docs/screenshots/tray-dark-en.png" alt="Dark tray menu with the activation key list open" width="100%"></a></td>
    <td width="50%" align="center">Tray — Mist Light<br><a href="docs/screenshots/tray-light-en.png"><img src="docs/screenshots/tray-light-en.png" alt="Mist Light tray menu with Middle mouse selected" width="100%"></a></td>
  </tr>
  <tr>
    <td width="50%" align="center">Help — Dark<br><a href="docs/screenshots/help-dark-en.png"><img src="docs/screenshots/help-dark-en.png" alt="Quick start instructions and update controls in Dark" width="100%"></a></td>
    <td width="50%" align="center">Help — Mist Light<br><a href="docs/screenshots/help-light-en.png"><img src="docs/screenshots/help-light-en.png" alt="Quick start instructions and update controls in Mist Light" width="100%"></a></td>
  </tr>
  <tr>
    <td width="50%" align="center">Applications<br><a href="docs/screenshots/application-dark-en.png"><img src="docs/screenshots/application-dark-en.png" alt="Three windows of the same application with different process IDs" width="100%"></a></td>
    <td width="50%" align="center">Action Categories<br><a href="docs/screenshots/action-dark-en.png"><img src="docs/screenshots/action-dark-en.png" alt="Mouse and number keys with the saved action selected" width="100%"></a></td>
  </tr>
</table>

Select a screenshot to view it at full size.

## Documentation

- [Using HecLoop](docs/USAGE.md) covers actions, profiles, search, and troubleshooting.
- [Updates and migration](docs/UPDATES.md) explains how to update or move from TenKeyClicker.
- [Known limitations](docs/LIMITATIONS.md) covers Windows input and device behavior.
- See the [changelog](CHANGELOG.md) for a summary of each version.

## Building from source

Run `.\tools\build_windows.ps1` from an x64 Developer PowerShell in the repository root. The [build guide](docs/BUILD.md) lists the prerequisites, tests, and output files.

## License

[MIT](LICENSE) · [Hector Geek](https://github.com/hector-geek)
