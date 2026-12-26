# Changelog

## 3.5.0

- Move, duplicate, or delete actions from the row menu. Drop a `.tkc` file onto the window to preview a profile.
- Search results show a match count and put exact matches first.
- Invalid intervals block startup without changing the saved value. Pressing Stop again retries failed key releases. Updates wait for confirmation that input has stopped. [Release notes](docs/releases/3.5.0.md)

## 3.4.1

- New profiles require a target unless the name identifies a game. Existing profiles keep their targets.
- Row controls stay in place. Removing a configured row now takes effect immediately.
- Update checks keep their schedule across restarts. The updater checks the EXE's Windows version resource as well as the manifest signature and SHA-256. [Release notes](docs/releases/3.4.1.md)

## 3.4.0

- Profiles support 1–15 rows and can select a game based on the profile name. Older builds can't read the new variable-row format.
- Low load mode spreads out repeats and is required for recognized Path of Exile targets. [Release notes](docs/releases/3.4.0.md)

## 3.3.1 — Intermediate Build

Included in [HecLoop 3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0).

- Low load mode varies intervals by up to ±15% and spaces different inputs at least 30 ms apart.
- Delayed repeats expire after a full interval. Failed presses no longer delay other keys. [Build notes](docs/releases/3.3.1.md)

## 3.3.0 — Intermediate Build

Included in [HecLoop 3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0).

- Low load mode adds a 500 ms minimum per key and preserves each profile's original intervals.
- The scheduler merges simultaneous presses of the same key and skips missed repeats. [Build notes](docs/releases/3.3.0.md)

## 3.2.6

- Search actions, activation keys, windows, and profiles by typing in the list. Search recognizes aliases and alternate keyboard layouts.
- Window entries show process IDs. Profile entries show the saved target alongside the name. [Release notes](docs/releases/3.2.6.md)

## 3.2.5 — Intermediate Build

Included in [HecLoop 3.2.6](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.6).

- A wheel gesture can start or stop automation. Pause and Scroll Lock are activation keys only.
- Older profiles retain their assignments. Conflicting or unsupported inputs block startup. [Build notes](docs/releases/3.2.5.md)

## 3.2.4 — Intermediate Build

Included in [HecLoop 3.2.6](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.6).

- New profiles start with all actions off and no target. Minimizing preserves unfinished edits.
- Added focus checks during holds and retries for failed registry writes.
- Automatic updates check at startup and respect retry delays. A pending installation can be deferred. [Build notes](docs/releases/3.2.4.md)

## 3.2.3

- Help suggests a next step based on the current profile and window. Removed the diagnostic report and input counters.
- Shared animation timers and smaller redraws reduce work while the interface is active.
- The updater rechecks the signed manifest and executable before replacement. [Release notes](docs/releases/3.2.3.md)

## 3.2.2 — Intermediate Build

Included in [HecLoop 3.2.3](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.3).

- Help moved to **?**, freeing F1 for actions and activation. The main window uses one title bar.
- Manual selection binds to one instance. Window scans and profile transfers run in the background.
- Automatic checks run every 30 minutes and reuse verified downloads. Manual installation asks before stopping automation. Targeted updates wait for all matching clients to exit.

## 3.2.0

- The tray icon stays available with the window open. The title bar and tray share a language setting.
- Profile editing checks names and protects the last profile from deletion.
- Game detection recognizes more clients and checks file details in the background. [Release notes](docs/releases/3.2.0.md)

## 3.1.0

- TenKeyClicker became HecLoop. First launch migrates compatible settings and startup entries. Existing `.tkc` files still work.
- Each profile keeps its own target. Added automatic detection for Diablo and Path of Exile.
- Help shows the current shortcut and target. Returning to the target skips missed presses.
- Added signed update manifests, optional background downloads, and recovery after a failed launch. Signing requires owner approval. [Release notes](docs/releases/3.1.0.md)

## 3.0.1

- TenKeyClicker gained a themed tray menu, immediate hints, and more detailed diagnostics.
- Refreshing the process list keeps the selected window when available.
- Profiles from 3.0.0 remain compatible. Stable releases use semantic versioning and require a successful Windows x64 build and tests. [Release notes](docs/releases/3.0.1.md)

## 3.0.0

Historical baseline. This repository has no separate tag or release for this version.

- Rewrote the application in Rust with a separate scheduling thread and a native Win32 interface using Direct2D and DirectWrite.
- Added Windows input, process targeting, and profile import and export in a standalone executable.
