# Updates and migration

For a first download, [verify the EXE](RELEASES.md#download-and-verify). Keep the name `HecLoop.exe` in a writable folder. A renamed copy can check for updates but can't download or install them.

## Check for updates

Open **?** in the title bar and choose **Check for updates**, then **Download**. A dot on Help marks a verified package. Choose **Check again** to refresh the offer or **Install and restart** to use it.

**Automatic updates** are off by default. When enabled, HecLoop checks and downloads in the background. After a successful check, the next one is due in 30 minutes. A normal launch, including startup in the tray or with Windows, checks if the timer is due. Restarting preserves the remaining wait. Windows wake events recalculate it. HecLoop skips the startup check when it restarts after an update or recovery.

Failed checks and downloads retry after 1, 2, 4, 8, 16, and then 30 minutes. A successful metadata check alone doesn't reset a download failure. GitHub rate limits and `Retry-After` can extend the wait across restarts. If Help reports a timer failure, turn automatic updates off and back on or check manually.

## When updates install

Save profile changes and close open menus and dialogs. Automatic installation never stops automation, even while it's waiting for a window. For a manual installation, choose **Stop and install** if prompted or press Esc to cancel. Installation waits for held inputs to be released. Automation stays off after restart.

- **Diablo, Path of Exile, or a manual target.** Both manual and automatic installation require stopped automation and 30 seconds without a matching process. Exit every client, including minimized copies. Switching windows or closing a window while its process runs won't start the countdown. A detected relaunch resets it. If the process state is unclear, HecLoop checks again after 5, 15, 30, and then 60 seconds. After an automatic update during a session, HecLoop returns to the tray.
- **Work everywhere or no target.** Automatic installation waits for the next launch. You can install manually from Help.

**Cancel pending install** keeps the verified file and defers that version until a manual request or the next normal launch. A newer version is evaluated separately. Turning off automatic updates cancels background checks and automatic installation. A manual check can reuse a valid download.

## Verification and recovery

Update checks contact GitHub over HTTPS without sending profiles or tokens. Only published stable releases tagged `vMAJOR.MINOR.PATCH` qualify. HecLoop rechecks the release before resuming installation. A withdrawn release or a missing release (HTTP 404) blocks the update. The updater can't downgrade the app.

The embedded Ed25519 public key verifies the signature over the exact bytes of `update.json`. HecLoop checks the product, version, platform, filename, size, SHA-256, and EXE identity before staging and again before replacement. A missing or invalid signature blocks installation. See [independent verification](RELEASES.md#verify-the-signature).

Close other copies before updating. If the replacement fails to start, a temporary helper tries to restore the previous EXE once. If Windows blocks recovery, close all instances and restore the verified `.previous` file as `HecLoop.exe`.

## From TenKeyClicker 3.0.1

1. Stop automation and exit the old application, including its tray icon. Keep the old EXE. Export important profiles as `.tkc` if desired.
2. Put `HecLoop.exe` in its permanent folder, verify its checksum and start it as the same Windows user. A saved start-in-tray setting may hide the window.
3. When no new snapshot exists, HecLoop reads `HKCU\Software\TenKeyClicker\3.0`, validates the current snapshot or recovers the previous one and verifies the copy at `HKCU\Software\Hector Geek\HecLoop`. The original stays intact. An older compatible profile store is used only when no 3.x snapshot exists. A damaged store without a usable fallback or a newer unsupported format stops migration.
4. The current user's `Software\Microsoft\Windows\CurrentVersion\Run` entry for a quoted `TenKeyClicker.exe` path without arguments is migrated to the verified HecLoop path. A conflicting entry or unrecognized command produces a warning. Inspect Windows startup before enabling it again.
5. Check your profiles, target, activation key, intervals, theme, window position, and system tray settings. Change a setting and restart to confirm the new store takes precedence. The selected mode persists per profile. A previously empty target remains restricted to Diablo. A saved manual target keeps its executable name.

## Going back

Turn off HecLoop startup and exit HecLoop. Start 3.0.1 from its original location and re-enable its startup option if needed. Its settings are independent. Later edits do not sync in either direction. Keep your original exports. HecLoop reads the previous `.tkc` format, but 3.0.1 cannot read new exports.
