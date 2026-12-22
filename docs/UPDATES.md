# Updates and migration

[English](UPDATES.md) | [Русский](UPDATES.ru.md)

Get the initial EXE and SHA-256 from [Releases](https://github.com/hector-geek/HecLoop/releases). Only published Stable tags matching `vMAJOR.MINOR.PATCH` are eligible. A missing release (404) is an error. Existing versions cannot be downgraded through the updater.

- **Manual**. Press F1, choose **Check for updates**, then **Update to …**. Wait for verification. Stop active clicks to allow installation. HecLoop waits for held keys to be released and restarts without resuming input.
- **Automatic**. Off by default. Enabling it checks immediately. Subsequent startup checks are limited to once per 24 hours. Verified downloads wait until the next launch. Clear the checkbox to cancel a pending automatic update. The current user's settings include `Settings.AutoUpdates` and `UpdateChecked`.
- **Trust and recovery**. Updates use HTTPS and the GitHub Releases API. No profile data or tokens are sent. HecLoop verifies the exact bytes of `update.json` against its single embedded Ed25519 public key. It checks the version, product, platform, file name, size, SHA-256 and EXE identity before staging and again before replacement. A missing or invalid signature blocks installation. The [release guide](RELEASES.md) describes independent verification. Use a writable directory and close other copies. If the replacement fails to start, the temporary helper tries to restore the previous version once. If Windows prevents restoration, close all instances and restore the verified `.previous` file as `HecLoop.exe`.

## From TenKeyClicker 3.0.1

1. Stop automation and exit the old application, including its tray icon. Keep the old EXE. Export important profiles as `.tkc` if desired.
2. Put `HecLoop.exe` in its permanent folder, verify its checksum and start it as the same Windows user. A saved start-in-tray setting may hide the window.
3. When no new snapshot exists, HecLoop reads `HKCU\Software\TenKeyClicker\3.0`, validates the current snapshot or recovers the previous one and verifies the copy at `HKCU\Software\Hector Geek\HecLoop`. The original stays intact. An older compatible profile store is used only when no 3.x snapshot exists. A damaged store without a usable fallback or a newer unsupported format stops migration.
4. The current user's `Software\Microsoft\Windows\CurrentVersion\Run` entry for a quoted `TenKeyClicker.exe` path without arguments is migrated to the verified HecLoop path. A conflicting entry or unrecognized command produces a warning. Inspect Windows startup before enabling it again.
5. Check profiles, target, hotkey, intervals, theme, position and tray. Change a setting and restart to confirm the new store takes precedence. The selected mode persists per profile. A previously empty target remains restricted to Diablo. A saved manual target keeps its executable name.

## Going back

Turn off HecLoop startup and exit HecLoop. Start 3.0.1 from its original location and re-enable its startup option if needed. Its settings are independent. Later edits do not sync in either direction. Keep your original exports. HecLoop reads the previous .tkc format, but 3.0.1 cannot read new exports.
