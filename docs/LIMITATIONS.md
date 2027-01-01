# Known limitations

## Windows input

Windows can reject `SendInput` events, particularly when the target runs with higher privileges. Focus may change between the final check and delivery. Mouse actions for a specific target require the pointer to be over its window. HecLoop restricts input to its own interface.

If Windows reports a key or button as down, HecLoop skips a new press. Avoid pressing the same key manually during a hold. Windows can't always identify who pressed it. After a focus change, the new window may receive the release. A crash or a system-wide input block can prevent release entirely.

An interval of 1 ms doesn't guarantee delivery every millisecond. [Human simulation](USAGE.md#human-simulation) varies repeat timing and applies a minimum interval of 400 ms. Conflicts, system load, and Windows scheduling can change the timing the target sees.

Keyboard navigation is available. The app has no custom UI Automation provider. Screen reader and high-contrast compatibility haven't been verified.

## Window detection

A manual target stays bound to the selected instance. If it exits, another copy that was already running can't take over. HecLoop can reconnect to a single newly launched instance with the saved executable name.

Detection uses executable names and file details, which can vary by distribution. An unrelated program with the same name may match. Renamed clients without readable metadata may go undetected. Both Path of Exile titles can share an executable name. Always check the foreground window.

## Input devices and older versions

- Num Lock, keyboard layouts, remapping tools, and remote sessions can change the codes Windows sends. HecLoop uses the extended key flag to distinguish navigation keys from the numeric keypad. Test both Num Lock states.
- Wheel activation requires vertical Raw Input. Some touchpads send only scroll messages. Free-spinning wheels, partial steps, and driver acceleration can affect gesture detection.
- Version 3.2.4 can't read wheel activation. To go back from 3.2.5, replace it in every affected profile with a compatible shortcut such as Middle mouse. Resolve conflicts, save, and export those profiles before switching versions.

## Search and icons

Search accepts one line of up to 128 Unicode scalar values. Alternate layout matching covers US QWERTY and the standard Russian layout. A single letter is matched literally. Search doesn't correct spelling.

The window list shows up to 256 accessible, visible processes with window titles. Windows with the same PID share one entry. Titles that look like local paths may be omitted. Game icons reflect the target or a recognized name. They don't guarantee that an installed client is supported.

## Files and updates

- Back up profiles with the old version before upgrading. Older builds can't read newer profile formats. Use the original exports to roll back and avoid alternating versions against the same registry data. Migration requires the old user's registry data. HecLoop doesn't import legacy INI files or machine-wide settings.
- A timed-out export can still finish in the background. Check the destination before retrying.
- Cancellation takes effect between network calls. A call in progress may take several seconds to return.
- A short-lived process without a window may run between checks. An inconclusive result delays installation. A locked EXE can prevent replacement or [recovery](UPDATES.md#verification-and-recovery).
- The EXE has no Windows Authenticode signature. The [Ed25519 signature](RELEASES.md#verify-the-signature) authenticates the update manifest.
