# Updates and migration

For a first download, [verify the EXE](RELEASES.md#download-and-verify). Keep the name `HecLoop.exe` in a writable folder. A renamed copy can check for updates but can't download or install them.

## Check for updates

Open **?** in the title bar and choose **Check for updates**. If a newer version is available, select **Download**. HecLoop verifies the download before offering **Install now**.

**Automatic updates** are off by default. When enabled, HecLoop checks and downloads in the background. After a successful check, the next one is due in 30 minutes. A normal launch, including startup in the tray or with Windows, checks if the timer is due. Restarting preserves the remaining wait. Windows wake events recalculate it. HecLoop skips the startup check when it restarts after an update or recovery.

Failed checks and downloads retry after 1, 2, 4, 8, 16, and then 30 minutes. A successful metadata check alone doesn't reset a download failure. GitHub rate limits and `Retry-After` can extend the wait across restarts. If Help reports a timer failure, turn automatic updates off and back on or check manually.

## When updates install

Save profile changes and close menus and dialogs. Before installation, HecLoop checks that automation has stopped and all held keys and buttons have been released. Automation stays off after restart.

- **Install now** skips the wait for applications to close. If automation is active, choose **Install** to confirm stopping it, or **Cancel** to defer installation.
- **Automatic installation** waits for automation to stop, even when it is waiting for a window. For Diablo, Path of Exile, or a selected application, HecLoop checks matching processes, including minimized clients. If a client was running, the countdown starts after the last one exits. A relaunch resets the 30-second wait. Sleep or a session lock interrupts the wait. HecLoop checks again when the session resumes.
- **Work everywhere** checks both supported game series. With no target selected, there is no application wait. An uncertain process check postpones automatic installation.

Canceling the confirmation keeps the verified download for a manual request or the next normal launch. A newer version is evaluated separately. Turning off automatic updates cancels background checks and automatic installation. A manual check can reuse a valid download.

## Verification and recovery

Update checks contact GitHub over HTTPS without sending profiles or tokens. Only published stable releases tagged `vMAJOR.MINOR.PATCH` qualify. HecLoop rechecks the release before resuming installation. A withdrawn release or a missing release (HTTP 404) blocks the update. The updater can't downgrade the app.

The embedded Ed25519 public key verifies the signature over the exact bytes of `update.json`. HecLoop checks the product, version, platform, filename, size, SHA-256, and EXE identity before staging and again before replacement. A missing or invalid signature blocks installation. See [independent verification](RELEASES.md#verify-the-signature).

Close other copies before updating. If the replacement fails to start, a temporary helper tries to restore the previous EXE once. If Windows blocks recovery, close all instances and restore the verified `.previous` file as `HecLoop.exe`.

## Moving the portable executable

If startup is already enabled in an earlier version, run this version once in the registered folder before moving it. Close all copies, move the executable, then launch it once from the new folder. HecLoop can update the saved Windows startup command when it can verify the move and the old file is gone. It leaves a disabled or deleted entry alone.

If you kept a copy in the original folder, its registration stays there. To switch to the new location, close the original and turn on **Start with Windows** in the new copy.

If you disabled HecLoop in Task Manager or Windows Settings, select **Start with Windows** in the main window or the tray menu to open **Settings → Apps → Startup**. Turn on HecLoop there. Both switches follow the Windows setting for the registered copy. Closing Settings without making a change leaves startup off. If the page cannot open, go to it manually. An administrator may restrict startup on your device.

If the old drive or cloud folder is unavailable, reconnect it before trying again. An older entry without a confirmed path may require running this version from the original location first. HecLoop protects unrecognized commands. Very long paths require a short file name that fits the Windows Run limit.

## From TenKeyClicker 3.0.1

1. Stop automation and exit the old application, including its tray icon. Keep the old EXE. Export important profiles as `.tkc` if desired.
2. Put `HecLoop.exe` in its permanent folder, verify its checksum and start it as the same Windows user. A saved start-in-tray setting may hide the window.
3. When no new snapshot exists, HecLoop reads `HKCU\Software\TenKeyClicker\3.0`, validates the current snapshot or recovers the previous one and verifies the copy at `HKCU\Software\Hector Geek\HecLoop`. The original stays intact. An older compatible profile store is used only when no 3.x snapshot exists. A damaged store without a usable fallback or a newer unsupported format stops migration.
4. The current user's `Software\Microsoft\Windows\CurrentVersion\Run` entry for a quoted `TenKeyClicker.exe` path without arguments is migrated to the verified HecLoop path. A conflicting entry or unrecognized command produces a warning. Inspect Windows startup before enabling it again.
5. Check your profiles, target, activation key, intervals, theme, window position, and system tray settings. Change a setting and restart to confirm the new store takes precedence. The selected mode persists per profile. A previously empty target remains restricted to Diablo. A saved manual target keeps its executable name.

## Going back

Turn off HecLoop startup and exit HecLoop. Start 3.0.1 from its original location and re-enable its startup option if needed. Its settings are independent. Later edits do not sync in either direction. Keep your original exports. HecLoop reads the previous `.tkc` format, but 3.0.1 cannot read new exports.
