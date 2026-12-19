# Known limitations

[English](LIMITATIONS.md) | [Русский](LIMITATIONS.ru.md)

- Timing depends on Windows scheduling and system load. An interval of 1 ms can be configured, but the application cannot guarantee an input event every millisecond.
- A manual target stores the executable name. When multiple instances use the same name, the active matching window may be selected. Focus can change between target validation and input delivery.
- Windows may reject `SendInput`, including when the target application runs with higher privileges. The clicker attempts to release held inputs on stop or target loss, but cannot guarantee release after a crash or a system-wide input block.
- The interface supports keyboard navigation, but a custom UI Automation provider is not implemented. Screen reader and high-contrast compatibility have not been verified.
- Mouse actions tied to a target require the pointer to be over that target window. Input to TenKeyClicker itself is restricted.
- Importing legacy settings requires the registry data created by the earlier application. The current version does not read legacy INI or machine-wide settings by itself.
- The executable is not digitally signed.

See the [build guide](BUILD.md) and [architecture](ARCHITECTURE.md) for supported targets and implementation details.
