# TenKeyClicker 3.0.1

[English](README.md) | [Русский](README.ru.md)

[Stable releases](https://github.com/hector-geek/TenKeyClicker/releases) · [Changelog](CHANGELOG.md) · Maintainer: [hector-geek](https://github.com/hector-geek)

TenKeyClicker is a native auto-clicker for Windows 10 22H2 and Windows 11 x64. It is written in Rust and distributed as one standalone executable.

## Features

- Configure up to ten keyboard or mouse actions, each with its own interval and optional hold behavior.
- Start and stop actions with a configurable activation key. The default is the middle mouse button.
- Target a selected application window or enable **Work everywhere**.
- Save multiple profiles and import or export a profile as a `.tkc` file.
- Use light or dark themes, English or Russian interface text, and the system tray menu.
- View and copy runtime diagnostics from the help window.

Synthetic input is subject to Windows `SendInput` restrictions. Windows can block input sent to an elevated application. Follow the rules of the software where you use the clicker.

## Download and run

Download `TenKeyClicker.exe` from the latest Stable release and verify it with the attached `SHA256.txt`. No installer, .NET runtime, or Visual C++ Redistributable is required. Choose a permanent folder before enabling startup with Windows.

For a first test, open an empty Notepad document and select its window in **Window / process**. Enable one row, choose an action and interval, then press **Start**. Focus the target window to send input. Use the activation key or **Stop** to stop.

The middle mouse button (`MButton`) is the default activation key. Manual process selection stores the executable name; if multiple matching instances are running, the active one may be selected. The **Work everywhere** option resets when the application exits.

The row indicator shows its behavior: gray means disabled, green means repeat, and blue means hold. A held key is released when clicking stops or the target is lost. The mouse wheel cannot be held.

## Profiles and user data

Profiles are stored under the current user's Windows registry settings. Profile import and export use `.tkc` files. Keep an exported copy of important profiles before moving or reinstalling the application.

Version 3.0 can import supported settings from earlier TenKeyClicker versions. See [known limitations](docs/LIMITATIONS.md) before migrating an older installation.

## Screenshots

<table width="100%">
  <tr>
    <td width="50%" align="center"><strong>Dark Theme</strong><br><a href="docs/screenshots/main-dark-ru.png"><img src="docs/screenshots/main-dark-ru.png" alt="TenKeyClicker main window, dark theme, Russian interface" width="100%"></a></td>
    <td width="50%" align="center"><strong>Light Theme</strong><br><a href="docs/screenshots/main-light-en.png"><img src="docs/screenshots/main-light-en.png" alt="TenKeyClicker main window, light theme, English interface" width="100%"></a></td>
  </tr>
</table>

## Build and test on Windows

Install stable Rust for the MSVC target, Python 3.11 or newer for repository checks, Visual Studio Build Tools with **Desktop development with C++**, and the Windows SDK. Open an x64 Developer PowerShell in the repository root. Python is not needed to run the application.

```powershell
rustup target add x86_64-pc-windows-msvc
cargo fmt --all --check
cargo test --locked --release --target x86_64-pc-windows-msvc -- --test-threads 1
cargo build --locked --release --target x86_64-pc-windows-msvc --bin TenKeyClicker
Get-FileHash .\target\x86_64-pc-windows-msvc\release\TenKeyClicker.exe -Algorithm SHA256
```

The executable is written to `target\x86_64-pc-windows-msvc\release\TenKeyClicker.exe`. The `.cargo` configuration enables static CRT linking.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) · [Архитектура](docs/ARCHITECTURE.ru.md)
- [Build guide](docs/BUILD.md) · [Сборка](docs/BUILD.ru.md)
- [Contributing](docs/CONTRIBUTING.md) · [Участие в разработке](docs/CONTRIBUTING.ru.md)
- [Known limitations](docs/LIMITATIONS.md) · [Ограничения](docs/LIMITATIONS.ru.md)
- [Stable releases](docs/RELEASES.md) · [Стабильные выпуски](docs/RELEASES.ru.md)
- [Release and update policy](docs/UPDATES.md) · [Выпуски и обновления](docs/UPDATES.ru.md)
- [Documentation index](docs/INDEX.md) · [Указатель документации](docs/INDEX.ru.md)
- [MIT License](LICENSE)

GitHub Actions runs documentation checks, Rust tests, and the Windows x64 build. A Stable release is created only for a matching `vMAJOR.MINOR.PATCH` tag after all checks pass. The application does not currently download or install updates automatically.
