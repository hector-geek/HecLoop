<img src="assets/HecLoop.png" width="84" alt="HecLoop">

# HecLoop 3.4.1

[English](README.md) | [Русский](README.ru.md)

[Stable releases](https://github.com/hector-geek/HecLoop/releases) · [Changelog](CHANGELOG.md) · Maintainer: [Hector Geek](https://github.com/hector-geek)

Lightweight, open-source keyboard and mouse automation for Windows. HecLoop is written in Rust and runs as a single EXE on 64-bit Windows 10 (22H2) and Windows 11.

## Features

- Set up 1–15 keyboard or mouse actions per profile, each with its own interval and optional hold.
- Start and stop actions with a configurable activation key. The default is the middle mouse button.
- Select an executable, use **Work everywhere** or detect Path of Exile (including PoE 2) or Diablo automatically.
- Save multiple profiles and import or export a profile as a `.tkc` file.
- Use light or dark themes, English or Russian interface text, and the system tray menu.
- Open Help with **?** in the title bar. F1 is available as a row action or as the activation key.
- Expand **Why isn’t input working?** in Help to see what to check first. The advice follows your current profile, activation key and target window.

Synthetic input is subject to Windows `SendInput` restrictions. Windows can block input sent to an elevated application. Follow the rules of the software where you use the clicker.

## Actions and activation

Choose from **97 actions** for each row and **37 activation options** for starting and stopping. Middle mouse (MButton) is the default. You can also choose Wheel up, Wheel down, F1–F11, Insert, Delete, Home, End, Page Up, Page Down, Numpad 0–9, the five keypad operators (including decimal), Pause or Scroll Lock. Pause and Scroll Lock are activation only. F12 is an action only.

- Scroll one step in the selected direction outside HecLoop to start. After a pause of at least 200 ms, scroll again to stop. A continuous scroll toggles once. The active app can still scroll.
- An enabled action cannot use the activation key. Opposite wheel directions are distinct. Wheel actions cannot be held.
- Older profiles retain saved assignments, including side buttons (G4/G5), F13–F24 and other retired keys. Replace an unsupported activation before starting. Replace an unsupported action or switch its row off. See [device and profile limitations](docs/LIMITATIONS.md).

## Low load mode

Stop automation to change the leaf switch under **Performance** in the window or tray. The preference starts off. Path of Exile auto-detection and recognized manual PoE or PoE 2 targets turn it on and lock it. Changing to a different target restores the saved preference. Repeats are spread out with at least 500 ms per key, including repeated assignments. Holds and releases do not wait for a repeat slot.

- In this mode the first repeat can fire immediately. Different keys start at least 30 ms apart. Each subsequent interval varies by up to ±15% of the base, with a 500 ms floor. A base of 500 ms gives 500–575 ms and 1,000 ms gives 850–1,150 ms.
- Conflicts and system load can increase the wait. A repeat delayed by a full base interval is skipped. Standard mode uses fixed intervals.
- A saved 100 ms interval temporarily shows 500 ms. Hover over the field to see both values. Turning the mode off restores 100 ms.
- Enter a new interval and press Enter or leave the field. Valid edits, such as 750 ms, persist in either mode. The range is 500–600,000 ms when enabled and 1–600,000 ms otherwise.
- A red border marks an invalid edit. Correct it or press Esc to restore the last valid value. An invalid draft cannot start automation.

See [3.4.1 release notes](docs/releases/3.4.1.md) for profile compatibility.

## Searching lists

Open a list and type immediately. Action and activation searches understand English and Russian names, groups, shortcuts and technical labels. For example, “СКМ”, “MMB” and “MButton” find the middle mouse button. If you forgot to switch layouts, “ызфсу” finds Space. Your query stays as typed.

- Use Ctrl+A, Ctrl+C, Ctrl+V and Ctrl+X. Select text by dragging or holding Shift. Ctrl with Left or Right moves by word. Ctrl with Backspace or Delete removes a word.
- Use ↑ and ↓ to navigate results, Page Up and Page Down to move by page, and Tab or Shift+Tab to move focus. Home and End go to the boundaries of the field or list. Enter confirms a visible row. Esc clears the query, then closes the list. The field’s × clears only the text.
- Across eight action groups and four activation groups, the check mark identifies the saved assignment. The current group heading stays below the search field as you scroll.
- **Window / process** searches executables, titles and PIDs. Check the PID if several copies are open. Clear selection stays below the results for any filter.
- Search profiles by name, mode, game or executable. The second line shows the saved target. A game icon alone does not identify a running client.

Search runs locally. Closing a list discards the query. See [limitations](docs/LIMITATIONS.md).

## Download and run

Download [`HecLoop.exe`](https://github.com/hector-geek/HecLoop/releases/latest/download/HecLoop.exe) from the latest Stable release and verify it with the attached `SHA256.txt`. No installer, .NET runtime, or Visual C++ Redistributable is required. Choose a permanent folder before enabling startup with Windows.

For a first test, open an empty Notepad document and select its window in **Window / process**. Enable one row, choose an action and interval, then press **Start**. Focus the target window to send input. Use the activation key or **Stop** to stop.

New profiles start with nine disabled rows for **1–5, Q, Space, left and right mouse buttons**. A new General profile has no target. Names such as D4 and PoE2 choose the corresponding game series. Unrecognized or ambiguous names leave the target unset. Select a window or target mode before starting. Enable **Work everywhere** explicitly if needed. Renaming updates the suggested target until you explicitly select or clear one. Existing profiles keep their targets. The process list refreshes in the background when opened.

While stopped, use **+** for a blank row, **−** for the last row, or focus or hover over a row to use its bin. Rows are removed immediately, even when configured. At least one row remains. The remaining rows are renumbered automatically. The counter shows enabled rows out of the total. Each profile saves its own count. Up to five rows put settings below the controls. With six or more, settings move to the right. Target mode, Performance and Application appear in the same order in the tray.

Use the sun or moon beside **RU | EN** to choose a theme in the main window or tray. Minimize while editing a profile to continue later in the same session. Esc cancels the edit.

- **Work everywhere** sends input to the active application. Check the destination before starting.
- **Auto-detect Path of Exile** and **Auto-detect Diablo** wait for a matching game window in the foreground. Launchers do not count. Right-click the tray icon to see the profile, target, activation key and status.
- Selecting a window turns off all three switches and binds the profile to that process. The profile saves the executable name. If several copies are running after a restart, stop automation and select the intended window again.
- Turning off the selected switch clears the target and blocks input. Cancelling the process list leaves the mode unchanged. Stop automation before editing the profile.

The row indicator shows its behavior: gray means disabled, green means repeat, and blue means hold. A held key is released when clicking stops or the target is lost. The mouse wheel cannot be held.

## Profiles and user data

Open **•••** beside the profile to create, duplicate, rename, import, export or delete a profile. Names must be unique and fit the 40-unit UTF-16 limit. Deletion requires confirmation. Esc cancels it. At least one profile must remain.

Drag the empty part of the title bar to move the window. Minimize hides it in the tray. The icon stays registered even when the window is open. Windows may put it in the overflow menu. Use **RU | EN** in either location. Hover over a control for details.

Detection checks complete executable names and, for ambiguous images, version resources. Distribution and region can affect detection. If a client stays undetected, select its window manually. See [limitations](docs/LIMITATIONS.md).

Profiles are stored under the current user's Windows registry settings. Profile import and export use `.tkc` files. Keep an exported copy of important profiles before moving or reinstalling the application.

Close TenKeyClicker 3.0.1 before starting HecLoop. The first launch copies supported settings and moves a recognized startup entry. [Migration and rollback](docs/UPDATES.md).

## Screenshots

<table width="100%">
  <tr>
    <td width="50%" align="center"><strong>Dark Theme</strong><br><a href="docs/screenshots/main-dark-ru.png"><img src="docs/screenshots/main-dark-ru.png" alt="HecLoop main window, dark theme, Russian interface" width="100%"></a></td>
    <td width="50%" align="center"><strong>Light Theme</strong><br><a href="docs/screenshots/main-light-en.png"><img src="docs/screenshots/main-light-en.png" alt="HecLoop main window, light theme, English interface" width="100%"></a></td>
  </tr>
  <tr>
    <td width="50%" align="center"><strong>Help · Dark Theme</strong><br><a href="docs/screenshots/help-dark-ru.png"><img src="docs/screenshots/help-dark-ru.png" alt="HecLoop help center, dark theme, Russian interface" width="100%"></a></td>
    <td width="50%" align="center"><strong>Help · Light Theme</strong><br><a href="docs/screenshots/help-light-en.png"><img src="docs/screenshots/help-light-en.png" alt="HecLoop help center, light theme, English interface" width="100%"></a></td>
  </tr>
  <tr>
    <td width="50%" align="center"><strong>Action categories</strong><br><a href="docs/screenshots/action-dark-ru.png"><img src="docs/screenshots/action-dark-ru.png" alt="Action categories" width="100%"></a></td>
    <td width="50%" align="center"><strong>Activation keys</strong><br><a href="docs/screenshots/activation-light-en.png"><img src="docs/screenshots/activation-light-en.png" alt="Activation keys" width="100%"></a></td>
  </tr>
</table>

HecLoop 3.4.1 running under Wine with sample profiles.

## Build and test on Windows

Install stable Rust for the MSVC target, Python 3.11 or newer for repository checks, Visual Studio Build Tools with **Desktop development with C++**, and the Windows SDK. Open an x64 Developer PowerShell in the repository root. Python is not needed to run the application.

```powershell
.\tools\build_windows.ps1
Get-FileHash .\dist\HecLoop.exe -Algorithm SHA256
```

The script builds and verifies `dist/HecLoop.exe` and `dist/SHA256.txt` locally.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) · [Архитектура](docs/ARCHITECTURE.ru.md)
- [Build guide](docs/BUILD.md) · [Сборка](docs/BUILD.ru.md)
- [Contributing](docs/CONTRIBUTING.md) · [Участие в разработке](docs/CONTRIBUTING.ru.md)
- [Known limitations](docs/LIMITATIONS.md) · [Ограничения](docs/LIMITATIONS.ru.md)
- [Stable releases](docs/RELEASES.md) · [Стабильные выпуски](docs/RELEASES.ru.md)
- [Release and update policy](docs/UPDATES.md) · [Выпуски и обновления](docs/UPDATES.ru.md)
- [Documentation index](docs/INDEX.md) · [Указатель документации](docs/INDEX.ru.md)
- [Security](SECURITY.md) · [Безопасность](SECURITY.ru.md)
- [MIT License](LICENSE)

Select **? → Check for updates** at any time. Automatic updates are off by default. When enabled, HecLoop checks every 30 minutes. Restarting preserves the time left until the next check. It downloads in the background and respects retry delays. Cancel pending installation to defer this version until a restart or a manual command. A dot on Help marks a verified package. Choose **Install and restart** to install it manually. If automation is armed, you must confirm before HecLoop stops it.

For Diablo, Path of Exile and manual targets, installation requires stopped automation and 30 seconds without a matching process. Alt+Tab and minimizing a window do not end a session. In **Work everywhere** or without a target, automatic installation waits for the next launch.

Stable publication requires Windows checks and owner approval of the version, commit and EXE hash. HecLoop verifies the signed manifest (Ed25519) and the EXE (SHA-256) again before replacement. See [updates and recovery](docs/UPDATES.md).
