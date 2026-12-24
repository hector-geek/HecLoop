# Updates and migration

[English](UPDATES.md) | [Русский](UPDATES.ru.md)

Get the initial EXE and SHA-256 from [Releases](https://github.com/hector-geek/HecLoop/releases). Only published Stable tags matching `vMAJOR.MINOR.PATCH` are eligible. A missing release (404) is an error. Existing versions cannot be downgraded through the updater.

- **Manual check**. Select **?** in the title bar and choose **Check for updates**, then **Download**. You can also choose **Check again** when a package is ready. A dot on Help marks a verified download. Choose **Install and restart**. If automation is armed, confirm **Stop and install** or press Esc to cancel. HecLoop waits for held keys to be released. Clicking does not resume after a restart.
- **Automatic checks** are off by default. When enabled, HecLoop checks in the background when due, including at tray and Windows startup. Restarting preserves the remaining wait. A cached package for a recent offer can be rechecked locally. If Help reports a timer failure, turn automatic updates off and on again or check manually. Recovery and installer restarts are excluded. After success the next check is due in 30 minutes. Wake recalculates the deadline. Failed checks or downloads back off for 1, 2, 4, 8, 16 and then 30 minutes. Successful metadata alone cannot reset download failures. Retry-After and GitHub limits can extend the delay across restarts. Disabling updates cancels background checks and automatic installation. Use a manual check to reuse a valid package.
- **Diablo, Path of Exile and manual targets**. Both installation paths wait for stopped automation and at least 30 seconds without a matching process. HecLoop waits for every client, including minimized ones. Closing a window, switching tasks or pressing Stop while the game still runs is insufficient. A detected relaunch resets the wait. If process state is uncertain, the watcher retries after 5, 15, 30 and then 60 seconds. Automatic installation never stops armed automation, even when it is waiting for a window. After an unattended in-session update, HecLoop returns to the tray.
- **Work everywhere**. An automatic download waits until the next launch or a manual installation. Changing the foreground window has no effect. This also applies when no target is selected.
- **Trust and recovery**. Updates use HTTPS and the GitHub Releases API. No profile data or tokens are sent. HecLoop verifies the exact bytes of `update.json` against its single embedded Ed25519 public key. It checks the version, product, platform, file name, size, SHA-256 and EXE identity before staging and again before replacement. A missing or invalid signature blocks installation. The [release guide](RELEASES.md) describes independent verification. Use a writable directory and close other copies. If the replacement fails to start, the temporary helper tries to restore the previous version once. If Windows prevents restoration, close all instances and restore the verified `.previous` file as `HecLoop.exe`.

**Cancel pending install** keeps the verified file and defers that version until a manual request or a normal restart. A newer release is evaluated separately. HecLoop checks the current release before resuming a staged installation. A renamed copy can check versions but requires the original name `HecLoop.exe` to download and install. A withdrawn release is ineligible.

Finish editing and saving profiles and close menus before installation. If the update is waiting, check that all instances of the target have exited. An open profile dialog or an unsaved change postpones installation.

## From TenKeyClicker 3.0.1

1. Stop automation and exit the old application, including its tray icon. Keep the old EXE. Export important profiles as `.tkc` if desired.
2. Put `HecLoop.exe` in its permanent folder, verify its checksum and start it as the same Windows user. A saved start-in-tray setting may hide the window.
3. When no new snapshot exists, HecLoop reads `HKCU\Software\TenKeyClicker\3.0`, validates the current snapshot or recovers the previous one and verifies the copy at `HKCU\Software\Hector Geek\HecLoop`. The original stays intact. An older compatible profile store is used only when no 3.x snapshot exists. A damaged store without a usable fallback or a newer unsupported format stops migration.
4. The current user's `Software\Microsoft\Windows\CurrentVersion\Run` entry for a quoted `TenKeyClicker.exe` path without arguments is migrated to the verified HecLoop path. A conflicting entry or unrecognized command produces a warning. Inspect Windows startup before enabling it again.
5. Check profiles, target, hotkey, intervals, theme, position and tray. Change a setting and restart to confirm the new store takes precedence. The selected mode persists per profile. A previously empty target remains restricted to Diablo. A saved manual target keeps its executable name.

## Going back

Turn off HecLoop startup and exit HecLoop. Start 3.0.1 from its original location and re-enable its startup option if needed. Its settings are independent. Later edits do not sync in either direction. Keep your original exports. HecLoop reads the previous .tkc format, but 3.0.1 cannot read new exports.
