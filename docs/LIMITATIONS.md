# Known limitations

[English](LIMITATIONS.md) | [Русский](LIMITATIONS.ru.md)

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
