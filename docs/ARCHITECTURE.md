# Architecture

[English](ARCHITECTURE.md) | [Русский](ARCHITECTURE.ru.md)

HecLoop separates the Windows interface from the click scheduler. The UI owns configuration and window messages; a worker thread advances the click engine and sends input through a platform interface. Commands, a signal event, and atomic counters connect the two without polling the UI or doing file work on the input path.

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

## Help, icons and privacy

[Help](../src/win/help.rs) uses the main window's canvas and input events. F1, the arrow keys, Tab, Enter and Escape operate one overlay. Diagnostics use a snapshot and copy a fixed set of fields. No profile names, window titles or local paths are copied. Only explicit actions can open HTTPS links through the shell.

[Tray](../src/win/tray.rs) caches icon handles by role and size. State, language, DPI or a shell restart can refresh the icon. The window class, restore message and named locks retain their old identifiers to coordinate with 3.0.1. See [migration](UPDATES.md).

## Stable updates

[Policy](../src/update.rs) parses the release, restricts redirects and verifies Ed25519 signatures, SHA-256, version and PE identity. A [WinHTTP](../src/win/http.rs) thread sends progress to the [UI](../src/win/updates.rs) through window messages. Only the UI can commit a pending package. The [installer](../src/win/install.rs) rechecks it, waits for the old process, replaces the binary in its original directory and requires a readiness signal. Registry profiles are independent of staged files. See [updates](UPDATES.md) and [release signing](RELEASES.md).

## Profile binding

A single Binding describes the current scope. Columns represent user actions. Manual selection confirms an executable name. Cancelling the list, losing the target or pressing Stop keeps the binding. Changes are locked while automation is enabled.

| Current target | Toggle everywhere | Toggle PoE | Toggle Diablo | Select EXE | Clear selection |
|---|---|---|---|---|---|
| Everywhere | None | PoE | Diablo | EXE | None |
| PoE | Everywhere | None | Diablo | EXE | None |
| Diablo | Everywhere | PoE | None | EXE | None |
| EXE | Everywhere | PoE | Diablo | EXE | None |
| None | Everywhere | PoE | Diablo | EXE | None |

TKC3 and TKP3 version 2 insert one mode byte before each TKP1 record. Values 0 through 4 mean no target, everywhere, PoE, Diablo and manual respectively. Only manual selection stores an executable name. Unknown combinations fail validation. An empty target in version 1 means Diablo. Only the reserved slot 0 of TKC3 version 1 can migrate the built-in Diablo name to General, and only if there is no conflict. Import and duplicate preserve the mode.

[Target selection](../src/win/processes.rs) checks the image name, foreground window and PID. [Detection rules](../src/games.rs) compare complete executable names case-insensitively. For ambiguous or renamed images a separate reader checks local version resources. Product names require corroboration by the original filename or other matching fields. The queue is bounded and results are cached by PID and creation time. Input waits for confirmation. With shared PoE names the install directory only affects the displayed title. The tray menu watches window events only while open in a game mode. [MSAA](../src/win/access.rs) exposes the focused control name and state.
