# Architecture

[English](ARCHITECTURE.md) | [Русский](ARCHITECTURE.ru.md)

TenKeyClicker separates the Windows interface from the click scheduler. The UI owns configuration and window messages; a worker thread advances the click engine and sends input through a platform interface. Commands, a signal event, and atomic counters connect the two without polling the UI or doing file work on the input path.

```text
Window / tray / activation key
            │
       UI configuration
            │ command + signal
            ▼
   Worker → Engine::tick ← Clock
            │
     Sink::eligible / send
            │
          SendInput
```

## Modules

| Area | Files | Responsibility |
| --- | --- | --- |
| Startup and window | [`main.rs`](../src/main.rs), [`win/mod.rs`](../src/win/mod.rs) | Create the application, own the message loop, handle shutdown and window state. |
| UI state | [`win/ui.rs`](../src/win/ui.rs), [`layout.rs`](../src/layout.rs) | Controls, profiles, target selection, focus, layout, and user commands. |
| Click engine | [`engine.rs`](../src/engine.rs), [`scheduler.rs`](../src/scheduler.rs) | Cross-platform action timing, input state, and guaranteed release attempts. |
| Windows worker and input | [`win/worker.rs`](../src/win/worker.rs), [`win/input.rs`](../src/win/input.rs), [`keys.rs`](../src/keys.rs) | Wait for commands and deadlines, read activation input, and send Win32 input events. |
| Target process | [`win/processes.rs`](../src/win/processes.rs) | Refresh and validate the selected application window. |
| Profiles and storage | [`profiles.rs`](../src/profiles.rs), [`win/registry.rs`](../src/win/registry.rs), [`win/files.rs`](../src/win/files.rs) | Validate settings, persist profiles in the current user's registry, and import or export `.tkc` files. |
| Rendering | [`win/renderer.rs`](../src/win/renderer.rs), [`win/paint.rs`](../src/win/paint.rs), [`win/theme.rs`](../src/win/theme.rs) | Draw the native interface, themes, tray menu, and help window. |

## Input lifecycle

The UI validates a profile before sending a command to the worker. The worker advances deadlines using a monotonic clock, checks whether the target accepts input, and uses the `Sink` interface to send actions. If a target is unavailable or the user stops the clicker, the engine attempts to release held inputs before waiting or stopping. Missed deadlines do not cause an unbounded catch-up burst.

Windows input is sent with `SendInput`. Target focus and process state can change between validation and delivery, and Windows may reject synthetic input. See [known limitations](LIMITATIONS.md).

## Persistence and compatibility

Platform-independent data structures and validation live in `profiles.rs`. The Windows registry layer stores profiles for the current user and preserves a previous valid snapshot for recovery. `.tkc` files contain one exported profile. The key indexes and serialized profile versions are compatibility data; changes to them require migration and recovery tests.

## Tests

The library tests cover scheduler and version behavior. [`tests/regression.rs`](../tests/regression.rs) checks profile validation, persistence formats, recovery, and input-state edge cases. The Windows workflow runs the full test suite before packaging the executable.
