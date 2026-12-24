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

[Help](../src/win/help.rs) uses the main window's canvas and input events. The **?** button opens the overlay. Use the arrow keys, Tab, Enter and Escape to navigate it. The expandable troubleshooting section uses the active profile and automation state. For a restricted target, a window event subscription exists only while this section is expanded. A background window, a minimized window and a confirmed process exit are distinct states. No input statistics are accumulated. Only explicit actions can open HTTPS links through the shell.

[Transitions](../src/motion.rs) use monotonic time. A reversal starts at the current value. The main window shares a timer across control fades, the hint bar, theme changes, dialogs and Help. The tray popup owns its own short-lived transitions. Each timer stops when its queue is empty. GDI reuses stock brush and pen objects on the private memory DC. The renderer clips updates to damaged areas, including the final icon pass.

[Tray](../src/win/tray.rs) caches icon handles by role and size. State, language, DPI or a shell restart can refresh the icon. The window class, restore message and named locks retain their old identifiers to coordinate with 3.0.1. See [migration](UPDATES.md).

## Stable updates

[Policy](../src/update.rs) parses the release, restricts redirects and verifies Ed25519 signatures, SHA-256, version and PE identity. A [WinHTTP](../src/win/http.rs) thread sends progress to the [UI](../src/win/updates.rs) through window messages. Only the UI can commit a pending package. The [installer](../src/win/install.rs) rechecks it, waits for the old process, replaces the binary in its original directory and requires a readiness signal. Registry profiles are independent of staged files. See [updates](UPDATES.md) and [release signing](RELEASES.md).

The [schedule](../src/update_policy.rs) stores the last successful check, validated ETag, available version and retry state in the current user’s `UpdateSchedule` value. `Settings.AutoUpdates` enables a rearmed window timer. Power and clock events recalculate the deadline. A named mutex serializes low-priority downloads. A 304 reuses release metadata only. The package still needs signature and file verification.

The [installation guard](../src/win/guard.rs) waits on process handles, rescans for other clients and observes window creation during a 30-second grace period. The input worker acknowledges idle state and key release before handoff. The helper checks the saved binding, process snapshot and file again before replacement. No game, window or profile data goes into the update request.

The window keeps the native resizing and system commands without a Windows caption. [Transitions](../src/motion.rs) use elapsed time, a 180 ms grace period for hint gaps and a timer only while work is pending. After device loss the renderer retries on a later paint. Shell enumeration and profile file transfers use short-lived workers.

## Profile binding

A single Binding describes the current scope. Columns represent user actions. Manual selection saves the executable name. Each profile keeps an in-memory process handle, PID and creation time for the chosen client. A background snapshot checks for a unique candidate before reconnecting. A client that overlapped the former selection cannot take over. Cancelling the list, losing the target or pressing Stop keeps the binding. Changes are locked while automation is enabled.

| Current target | Toggle everywhere | Toggle PoE | Toggle Diablo | Select EXE | Clear selection |
|---|---|---|---|---|---|
| Everywhere | None | PoE | Diablo | EXE | None |
| PoE | Everywhere | None | Diablo | EXE | None |
| Diablo | Everywhere | PoE | None | EXE | None |
| EXE | Everywhere | PoE | Diablo | EXE | None |
| None | Everywhere | PoE | Diablo | EXE | None |

TKC3 and TKP3 version 2 insert one mode byte before each TKP1 record. Values 0 through 4 mean no target, everywhere, PoE, Diablo and manual respectively. Only manual selection stores an executable name. Unknown combinations fail validation. An empty target in version 1 means Diablo. Only the reserved slot 0 of TKC3 version 1 can migrate the built-in Diablo name to General, and only if there is no conflict. Import and duplicate preserve the mode.

[Target selection](../src/win/processes.rs) checks the image name, foreground window and PID. [Detection rules](../src/games.rs) compare complete executable names case-insensitively. For ambiguous or renamed images a separate reader checks local version resources. Product names require corroboration by the original filename or other matching fields. The queue is bounded and results are cached by PID and creation time. Input waits for confirmation. With shared PoE names the install directory only affects the displayed title. The tray menu watches window events only while open in a game mode. [MSAA](../src/win/access.rs) exposes the focused control name and state.

## Timing and state in 3.2.4

Keyboard holds add a 200 ms upper bound to the next scheduler deadline. Focus events still wake the worker immediately. Three consecutive failed sends produce **Input blocked**. Failed releases are retried before another hold. The UI debounces snapshot writes and retries transient failures after 0.5, 1, 2 and 5 seconds. It compares the stored snapshot with its original before writing. An ambiguous client is reconsidered after a short delay using PID and creation time.

The first allowed update check precedes the periodic timer. A 304 requires a cached validator. A changed response rechecks the signed manifest before reusing a package. A single cancellable guard combines process handles, window events and a half-second name snapshot during the 30-second quiet period. The main and tray theme controls use the same segment renderer as the language selector.

## Assignments and activation

`keys.rs` separates the 119 action IDs and 109 activation IDs from 3.2.4 from the ordered pickers (97 actions and 37 activation options). Activation IDs 66 and 68 still mean Scroll Lock and Pause. Middle mouse remains 106. Wheel up and down append IDs 109 and 110. Conflicts compare typed keyboard, mouse button and directional wheel sources. Display order and localized labels never define stored IDs.

Raw Input provides signed vertical wheel deltas. The first 120 units in the selected direction toggle immediately. Reversing direction discards a partial step. A gap of at least 200 ms between message timestamps starts a new gesture. HecLoop ignores its own tagged packets and suppresses activation for gestures over its UI. No wheel timer is required. Profile changes and power transitions reset the input state.

The registry reads TKC3 v1–5 and import reads TKP3 v1–4. Variable counts, blank assignments, automatic targets or a metadata-based PoE flag use TKC3 v5 and TKP3 v4. After the mode byte comes TKP4 (854 bytes) with count and flags, four arrays of 15 little-endian u32s, activation ID, name, executable and padding. Unused positions contain disabled blank rows (ID 65535, 100 ms). Checks cover length, CRC, ranges, flags and unused entries. Older records retain all ten rows and explicit targets. Where no extension is needed the writer retains snapshot versions 2–4 and export versions 2–3.

## Search, selection and profile icons

[Search](../src/search.rs) builds a local index of allowed entries when a list opens. Exact visible names precede technical names and synonyms, then prefixes, substrings, groups and alternate-layout matches. Each group follows its strongest match. Ties retain catalog order. [Dropdown state](../src/win/dropdown.rs) separates UTF-8 cursor and selection boundaries, hover, keyboard position and stored ID. Painting and hit testing use the same visible row rectangles. Only a visible result can be accepted. Mouse scrolling and keyboard navigation stay inside the popup.

A scan updates the process entries without replacing the editor. Reopening during a pending scan discards its results and requests fresh data. Selection checks the live process, PID, creation time and executable path. A heading or window title cannot authorize automation. Icons use the explicit game mode, then a recognized manual image, then whole name tokens. An ambiguous name stays neutral. Icons are computed in memory and reuse the settings glyphs. The header uses the measured brand width, content origin and remaining space before the window controls.

## Timing and Low load mode

The profile stores raw intervals and the preference in bit 7 of the mode byte. Profile::low_load also applies the target policy. PoE auto-detection and recognized manual clients share the game classifier. Focus changes do not alter the policy. The editor and engine use Row::effective_ms. The worker receives a validated snapshot. Draft edits do not change the profile.

Both modes use up to 15 clocks on one worker. Before sending, the worker checks the key, target and command generation. Stop invalidates the session before waking the worker. Pending releases take priority. In standard mode a bit set merges identical repeats in one pass. Clocks keep their phase unless less than half a period remains after a late wake. Focus recovery starts a fresh phase.

Low load mode staggers initial starts over the shortest active base period. Each successful repeat schedules one next deadline relative to the return of SendInput. This conservative timestamp includes the call itself. With B = max(500, configured milliseconds), the worker draws a uniform integer from max(500, ceil(0.85 B)) through floor(1.15 B). One SplitMix64 stream per worker uses rejection sampling. The input field stops at 600,000 ms. Internal waits may reach 690,000 ms.

The original deadline survives conflicts. The worker applies the latest of that deadline, any retry time, the shared 500 ms key limit and the global 30 ms limit. Accepted downs count even if a partial pair needs a separate release. A failed down consumes no slot. The oldest ready deadline wins among nominated keys. Circular order resolves ties and duplicate assignments. A full base period late, the occurrence expires and the row restarts without catch-up. Key history survives session changes in memory. Holds and releases bypass pacing.

The action and activation lists share one geometry calculation. At a change of visible group the layout reserves 6 DIP, a 1 DIP separator and 4 DIP before the next header. Only item rectangles accept clicks.

## Row count and layout

A profile owns a vector of 1–15 rows. At start the engine copies them into a fixed array of 15 slots. A structure edit saves before replacing the live model. Renaming uses the icon dictionary only while the target is automatic. Choosing or clearing a target manually clears that flag. Legacy targets remain explicit.

Layout::for_rows computes controls for two layouts. With 1–5 rows the settings span two columns below the controls. Reflow samples the current geometry on the UI timer. A departing row cannot receive clicks. Disabling animation applies the final geometry immediately.

## Targets and background work

New profiles default to no target unless the name identifies a supported game unambiguously. Explicit choices take priority. Start commands share the same validation in the main window, tray and activation handler.

A background job returns its result over a channel. A temporary 750 ms timer checks completion if message delivery fails. Profile file jobs time out after 120 seconds. Update scheduling uses a separate timer and the persisted deadline. The [PE reader](../src/update/pe.rs) checks the Windows version resource after signature and digest verification.
