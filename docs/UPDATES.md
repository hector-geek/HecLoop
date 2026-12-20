# Updates and migration

[English](UPDATES.md) | [Русский](UPDATES.ru.md)

Download the Stable EXE and SHA-256 from [Releases](https://github.com/hector-geek/HecLoop/releases). Updates are manual. The SemVer parser accepts `MAJOR.MINOR.PATCH`. There is no automatic check, background service, separate channel or silent download. Help opens links only on request.

## From TenKeyClicker 3.0.1

1. Stop automation and exit the old application, including its tray icon. Keep the old EXE. Export important profiles as `.tkc` if desired.
2. Put `HecLoop.exe` in its permanent folder, verify its checksum and start it as the same Windows user. A saved start-in-tray setting may hide the window.
3. When no new snapshot exists, HecLoop reads `HKCU\Software\TenKeyClicker\3.0`, validates the current snapshot or recovers the previous one and verifies the copy at `HKCU\Software\Hector Geek\HecLoop`. The original stays intact. An older compatible profile store is used only when no 3.x snapshot exists. A damaged store without a usable fallback or a newer unsupported format stops migration.
4. The current user's `Software\Microsoft\Windows\CurrentVersion\Run` entry for a quoted `TenKeyClicker.exe` path without arguments is migrated to the verified HecLoop path. A conflicting entry or unrecognized command produces a warning. Inspect Windows startup before enabling it again.
5. Check profiles, target, hotkey, intervals, theme, position and tray. Change a setting and restart to confirm the new store takes precedence. Work everywhere is session-only.

## Going back

Turn off HecLoop startup and exit HecLoop. Start 3.0.1 from its original location and re-enable its startup option if needed. Its settings are independent. Later edits do not sync in either direction. Use `.tkc` to exchange individual profiles.
