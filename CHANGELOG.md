# Changelog

[All releases](https://github.com/hector-geek/HecLoop/releases)

## [3.6.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.6.0)

- Change profiles, applications, and activation keys in tray side menus. Settings stay in sync with the main window. The Loop H icon shows the automation state.
- The two main panels line up as you scroll through actions. Mist Light makes unchecked boxes easier to see. Status badges adapt to fit messages such as **Waiting for window**. **Always on top** works during automation.
- Lists fit their fields and keep search in place as results change. Use the PID to distinguish copies of an application in the window or tray. Hidden system windows no longer displace visible results.
- Tooltips appear sooner and switch text immediately without fading between controls. Tray tips fit their contents. Menus follow the work area and display scale, with smoother corners and shadows.
- Help has six topics with examples. The update card groups the version, release notes, and update controls. The footer links to the source code, issue tracker, and license.
- HecLoop remembers the monitor, window size, position, and maximized state. The window stays accessible when the display layout changes.
- **Start with Windows** follows the Windows setting across updates and can repair the startup path after a verified move. If Windows disabled the entry, the switch opens Startup settings.
- Low load mode is now called Human simulation. It randomizes repeat timing with a 400 ms minimum. The editor checks the active minimum. Turning the mode off restores saved intervals. Leaving a Path of Exile target restores your preference.
- **Install now** can skip the wait for the target to close. Automatic updates check both supported game series in **Work everywhere** and recheck running applications after sleep or a session lock. Installation still waits for input to stop.
- Retrying a failed key or button release no longer repeats the press. A missed wake signal no longer strands a Stop request. Standard mode skips missed repeats without sending the next press too soon.
- Tray controls recover from missed redraws. Lists no longer leave a dark strip under the last item. The window can recover on a later repaint if a frame copy fails.
- Existing profiles, assignments, and saved intervals carry over from 3.5.0.

## [3.5.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.5.0)

- Right-click an action to move, duplicate, or delete it. Copies start disabled.
- Drop a `.tkc` file onto the main window to preview and confirm the import.
- The interval editor no longer drops minus signs or decimal points. Invalid entries block automation and leave the saved value intact.
- If Windows fails to release a key or button, press Stop again to retry. Updates wait until automation stops.

## [3.4.1](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.1)

- The row controls stay in place as the list grows or shrinks. Deleting a configured row no longer prompts for confirmation.
- New profiles start without a target unless the name identifies a game. Existing profiles keep their targets.
- Update checks keep their schedule across restarts. The updater now checks the product and version in the EXE as well as the manifest signature and SHA-256.

## [3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0)

- Profiles now support 1–15 actions, with a compact layout for up to five.
- Export profiles before upgrading. Older versions can't read the new profile format.
- Low load mode spaces repeats of the same key at least 500 ms apart. It's required for recognized Path of Exile targets.

## [3.2.6](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.6)

- Added search to the action, activation key, window, and profile lists. Find a window by title, executable name, or process ID.
- Use the mouse wheel to start or stop automation. Leave at least 200 ms between gestures.
- New profiles start with all actions off and no target.

## [3.2.3](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.3)

- Help now suggests what to check when input isn't working. Removed the diagnostic report and input counters.
- The updater rechecks the signed manifest and executable before replacing the app.

## [3.2.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.0)

- The tray icon stays available while the main window is open. You can change the language in either place.
- You can no longer delete the last profile.
- Game detection now recognizes more clients, including Epic Games builds and DevilutionX.

## [3.1.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.1.0)

- Renamed TenKeyClicker to HecLoop. Upgrade manually from 3.0.1.
- On first launch, HecLoop copies compatible settings and moves recognized startup entries. Existing `.tkc` files still work.
- Each profile saves its own target. Added automatic detection for Diablo and Path of Exile.
- Added optional automatic updates with signed manifests and SHA-256 checks. If an update fails to start, HecLoop tries to restore the previous executable.

## [3.0.1](https://github.com/hector-geek/HecLoop/releases/tag/v3.0.1)

- Added light and dark themes to the TenKeyClicker tray menu. Hints now appear immediately.
- Refreshing the window list keeps your selection when possible. Profiles from 3.0.0 still work.
- Stable releases use semantic versioning and require a successful Windows x64 build and test run.

<details>
<summary>Development history</summary>

### Intermediate builds

- [3.3.1](docs/releases/3.3.1.md) — Included in [3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0).<a name="331--intermediate-build"></a>
- [3.3.0](docs/releases/3.3.0.md) — Included in [3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0).<a name="330--intermediate-build"></a>
- [3.2.5](docs/releases/3.2.5.md) — Included in [3.2.6](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.6).<a name="325--intermediate-build"></a>
- [3.2.4](docs/releases/3.2.4.md) — Included in [3.2.6](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.6).<a name="324--intermediate-build"></a>
- 3.2.2 — Included in [3.2.3](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.3).<a name="322--intermediate-build"></a>
  Help moved to **?**, freeing F1 for actions and activation. The main window now has one title bar.
  Manual selection targets one instance. Window scans and profile transfers run in the background.
  Automatic checks run every 30 minutes and reuse verified downloads. Manual installation asks before stopping automation. If a target is set, updates wait for all matching clients to exit.

### 3.0.0

Historical baseline. This repository has no separate tag or release for this version.

- Rewrote the app in Rust with a separate scheduling thread and a native Win32 interface using Direct2D and DirectWrite.
- A single executable handles Windows input, process targeting, and profile import and export.

</details>
