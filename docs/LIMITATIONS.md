# Known limitations

[English](LIMITATIONS.md) | [Русский](LIMITATIONS.ru.md)

- Cancellation takes effect between Windows network calls. A call in progress may take several seconds to return. A timed-out export may still finish in the background. Check the destination before retrying.
- Detection uses executable names and file details. These hints cannot authenticate a program. An unrelated program with the same name may match. Renamed clients without accessible local metadata may be missed. Check the foreground window. Both Path of Exile titles can share one executable name.
- Timing depends on Windows scheduling and system load. An interval of 1 ms can be configured, but the application cannot guarantee an input event every millisecond.
- Manual mode keeps the selected instance for this session. After it exits, a client already running alongside it cannot take over. HecLoop can reconnect to a single newly launched instance with the saved name. After restarting HecLoop, reselect the window if the name is ambiguous. Focus may change after validation and before input reaches Windows.
- Windows may reject `SendInput`, including when the target application runs with higher privileges. The clicker attempts to release held inputs on stop or target loss, but cannot guarantee release after a crash or a system-wide input block. When you switch windows, Windows may deliver the release of a key held by HecLoop to the newly focused window. To avoid this, stop automation before switching windows.
- The interface supports keyboard navigation, but a custom UI Automation provider is not implemented. Screen reader and high-contrast compatibility have not been verified.
- Mouse actions tied to a target require the pointer to be over that target window. Input to HecLoop itself is restricted.
- Importing legacy settings requires the registry data created by the earlier application. The current version does not read legacy INI or machine-wide settings by itself.
- The EXE has no Windows Authenticode signature. Ed25519 authenticates the update manifest.

See the [build guide](BUILD.md) and [architecture](ARCHITECTURE.md) for supported targets and implementation details.

A very short windowless process can run between snapshots. Renamed clients can require an additional metadata check. An inconclusive result delays installation. Windows may deny replacement or recovery if another program locks the EXE. See [recovery](UPDATES.md).

## Input devices and older versions

- Num Lock, keyboard layout, remapping software and remote sessions can change the codes Windows delivers. HecLoop uses the extended key flag to distinguish dedicated navigation keys from the numeric keypad. Test both Num Lock states on your device.
- Wheel activation needs vertical Raw Input. Some touchpads only send scrolling messages. Free-spinning wheels, partial steps and driver acceleration can change how many gestures reach HecLoop. A gap of 200 ms starts a new gesture. The target can receive the same scroll.
- Version 3.2.4 cannot read wheel activation. Before returning to it, choose a compatible activation such as Middle mouse in **every** affected profile, resolve conflicts and save with 3.2.5. Export any profiles you need after replacing those assignments.

## Search and icons

- Queries are single-line and limited to 128 Unicode scalar values. Alternate layout matching covers US QWERTY and Russian ЙЦУКЕН, with no fuzzy spelling correction. A single letter is searched literally.
- The window list is a snapshot of up to 256 accessible visible processes with titles. Windows from the same PID share an entry. Reopen the list to refresh. A title containing a recognizable local path can be omitted.
- Icons use the name dictionary and the saved target. Automatic name recognition does not confirm support for an installed client. Version resources can vary by distribution.

## Timing and backward compatibility

- In Low load mode the ±15% range describes the chosen interval. Conflicts, system load and Windows delivery can change the interval seen by the receiving application. The 500 ms and 30 ms limits apply at the sender.
- If Windows already reports a key or button as down, HecLoop skips a new press. Windows does not identify the owner of every held input. Avoid pressing the same key manually during a hold.
- Export important profiles with the old version before upgrading. Earlier versions cannot read the new format. To roll back, use the exports from that earlier version. Avoid alternating versions against the same registry data.
