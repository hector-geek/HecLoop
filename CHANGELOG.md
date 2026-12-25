# Changelog

## 3.5.0

- Keep controls in place while scrolling through action rows. Right-click a row to duplicate, move or delete it.
- Search ranked results and open a picker directly from the tray. Drop a profile file onto the window to review it before importing.
- Reject invalid intervals without changing saved values. See the [release notes](docs/releases/3.5.0.md).

## 3.4.1

- Keep row controls in place across layouts. Configured rows are removed immediately. Short lists stay centered.
- New General and ambiguous profiles require a target. Saved choices are preserved.
- Reuse the update schedule after restart, verify Windows version resources and recover missed worker notifications. See the [release notes](docs/releases/3.4.1.md).

## 3.4.0

- Profiles now store 1–15 rows. New profiles start with nine disabled assignments. A compact layout fits up to five rows. Key lists, settings and tray controls have clearer groups.
- A profile name can select a game series until you set the target manually. Recognized Path of Exile targets require Low load mode. See the [release notes](docs/releases/3.4.0.md).

## 3.3.1 — Intermediate Build

Included in [HecLoop 3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0).

- Low load mode now varies repeats by up to ±15%, keeps 500 ms per key and leaves 30 ms between different inputs. Expired repeats are skipped.
- Corrected the handling of delayed and failed sends. Updated Help and tooltips. See the [release notes](docs/releases/3.3.1.md).

## 3.3.0 — Intermediate Build

Included in [HecLoop 3.4.0](https://github.com/hector-geek/HecLoop/releases/tag/v3.4.0).

- Low load mode spreads repeats across rows and temporarily applies a 500 ms minimum per key. Each profile stores its own choice and original intervals.
- Interval edits are validated before use. Coincident repeats of the same key are merged and late wakes no longer trigger an immediate catch-up press.
- Updated the settings and tray menus, Help and category dividers. See the [release notes](docs/releases/3.3.0.md).

## 3.2.6

- Edit and filter actions, activation options, windows and profiles from the keyboard. Search understands aliases and the other keyboard layout.
- Browse grouped assignments, identify windows by PID and see profile modes alongside game icons. The profile selector adapts to the window width. See the [release notes](docs/releases/3.2.6.md).

## 3.2.5 — Intermediate Build

Included in [HecLoop 3.2.6](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.6).

- Choose from 97 actions and 37 activation options, including Pause and Scroll Lock for activation only.
- Start or stop with one wheel gesture. Search for mouse assignments by their English, Russian or technical names.
- Keep legacy profile IDs and identify conflicting or unsupported assignments before starting. See the [release notes](docs/releases/3.2.5.md).

## 3.2.4 — Intermediate Build

Included in [HecLoop 3.2.6](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.6).

- Choose a theme in the title bar or tray. The process list refreshes on open. New blank profiles require a target and actions.
- Preserved unfinished profile edits in the tray, window selection across deletion and visible keyboard selection after scrolling.
- Added hold safety checks, input failure states and bounded registry retries.
- Check on startup, respect retry delays and defer a pending update without losing the package. See the [release notes](docs/releases/3.2.4.md).

## 3.2.3

- Reorganized Help around setup and target modes. Troubleshooting now suggests an action for the current profile, shortcut and window state.
- Removed the diagnostic report, its buttons and the input counters behind it. Kept input checks and key release retries.
- Combined animation timers for the main controls and Help, limited redraws and reused GDI objects.
- Skipped redundant writes for unchanged window geometry and update schedules.

## 3.2.2 — Intermediate Build

Included in [HecLoop 3.2.3](https://github.com/hector-geek/HecLoop/releases/tag/v3.2.3).

- Open Help with **?**. F1 can now be assigned to a row or used for activation.
- Kept one custom title bar, updated resize hit testing and clipped icon painting to damaged regions.
- Added smooth hover transitions and a 180 ms delay before hiding hints.
- Bound manual input to one selected instance and moved window listing and profile file transfers off the UI thread.
- Added 30-minute background checks with conditional requests, retry delays and reuse of verified downloads.
- Added installation status in Help, explicit stop confirmation and a process-based wait for all target clients to exit.

## 3.2.0

- Kept the tray icon registered across window states and added synchronized language selectors for English and Russian.
- Combined the title bar and toolbar, added delayed tooltips and redesigned the hover hint.
- Grouped profile actions, added name validation and a themed deletion dialog, and protected the last profile.
- Expanded Diablo and Path of Exile image matching and moved version resource checks off the input thread.

## 3.1.0

- Renamed TenKeyClicker to HecLoop and updated Windows resources and tray status icons.
- Added first-run settings and startup migration with support for existing `.tkc` profiles.
- Added persistent per-profile targeting, automatic detection for Path of Exile and Diablo, and a safe unselected state.
- Added shared settings icons, a tray summary and hover-only footer hints.
- Reworked Help into two columns with contextual troubleshooting and a privacy-filtered report.
- Added signed Stable updates, optional background downloads and rollback on a failed launch.
- Pinned the Ed25519 update key and added an isolated signing job with owner approval.
- Restarted the repeat interval after focus returns to avoid replaying missed input.

## 3.0.1

- Added a themed system tray menu with light and dark appearance, current clicker state, selected target, and activation key.
- Updated contextual hints immediately from mouse and keyboard focus events.
- Replaced the process-list button with a refresh icon and preserved the selected target when it remains available.
- Expanded the help and diagnostics window in English and Russian.
- Kept profile formats compatible with 3.0.0 and added no runtime dependencies.
- Standardized stable releases on semantic versioning and gated publication on successful Windows x64 tests and build.

## 3.0.0

Historical baseline. No separate tag or release is present in this repository.

- Rewrote the application in Rust and moved click scheduling out of the UI thread.
- Added native Windows input, process targeting, profile import and export, and a standalone executable.
- Rebuilt the interface with Win32, Direct2D, and DirectWrite.
