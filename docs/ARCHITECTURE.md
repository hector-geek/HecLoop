# Architecture

HecLoop separates the Windows interface from the click scheduler. The UI owns configuration and handles window messages. A worker runs the engine and sends input. A command channel and a wake signal keep file operations and UI polling off the input path.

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
| Click engine | [`engine.rs`](../src/engine.rs), [`scheduler.rs`](../src/scheduler.rs) | Cross-platform action timing, input state, and release retries. |
| Windows worker and input | [`win/worker.rs`](../src/win/worker.rs), [`win/input.rs`](../src/win/input.rs), [`keys.rs`](../src/keys.rs) | Wait for commands and deadlines, read activation input, and send Win32 input events. |
| Target process | [`win/processes.rs`](../src/win/processes.rs) | Refresh and validate the selected application window. |
| Profiles and storage | [`profiles.rs`](../src/profiles.rs), [`win/registry.rs`](../src/win/registry.rs), [`win/files.rs`](../src/win/files.rs) | Validate settings, persist profiles in the current user's registry, and import or export `.tkc` files. |
| Rendering | [`win/renderer.rs`](../src/win/renderer.rs), [`win/paint.rs`](../src/win/paint.rs), [`win/theme.rs`](../src/win/theme.rs) | Draw the native interface, themes, tray menu, and help window. |

## Input lifecycle

The UI validates a profile before sending a command to the worker. The worker advances deadlines using a monotonic clock, checks whether the target accepts input, and uses the `Sink` interface to send actions. If a target is unavailable or the user stops automation, the engine attempts to release held inputs before waiting or stopping. Missed deadlines do not cause an unbounded catch-up burst.

Windows input is sent with `SendInput`. Target focus and process state can change between validation and delivery, and Windows may reject synthetic input. See [known limitations](LIMITATIONS.md).

## Persistence and compatibility

Platform-independent data structures and validation live in `profiles.rs`. The Windows registry layer stores profiles for the current user and preserves a previous valid snapshot for recovery. `.tkc` files contain one exported profile. The key indexes and serialized profile versions are compatibility data. Changes require migration and recovery tests.

## Tests

The library tests cover scheduler and version behavior. [`tests/regression.rs`](../tests/regression.rs) checks profile validation, persistence formats, recovery, and input-state edge cases. The Windows workflow runs the full test suite before packaging the executable.

## Help, icons and privacy

[Help](../src/win/help.rs) uses the main window's canvas and input events. The **?** button opens the overlay. Use the arrow keys, Tab, Enter and Escape to navigate it. The footer explains unavailable actions and shows interval errors. No input statistics are accumulated. Only explicit actions can open HTTPS links through the shell.

[Transitions](../src/motion.rs) use monotonic time. A reversal starts at the current value. The main window shares a timer across control fades, list transitions, theme changes, dialogs and Help. The tray popup owns its own short-lived transitions. Each timer stops when its queue is empty. GDI reuses stock brush and pen objects on the private memory DC. The renderer clips updates to damaged areas, including the final icon pass.

[Tray](../src/win/tray.rs) caches icon handles by role and size. State, language, DPI or a shell restart can refresh the icon. The window class, restore message and named locks retain their old identifiers to coordinate with 3.0.1. See [migration](UPDATES.md).

The window keeps native resizing and system commands without a Windows caption. After device loss, the renderer retries on a later paint.

## Stable updates

[Policy](../src/update.rs) parses the release, restricts redirects and verifies Ed25519 signatures, SHA-256, version and PE identity. A [WinHTTP](../src/win/http.rs) thread sends progress to the [UI](../src/win/updates.rs) through window messages. Only the UI can commit a pending package. The [update helper](../src/win/install.rs) rechecks it, waits for the old process, replaces the binary in its original directory and requires a readiness signal. Registry profiles are independent of staged files. See [updates](UPDATES.md) and [release signing](RELEASES.md).

The [schedule](../src/update_policy.rs) stores the last successful check, validated ETag, available version and retry state in the current user’s `UpdateSchedule` value. `Settings.AutoUpdates` enables a rearmed window timer. Power and clock events recalculate the deadline. A named mutex serializes low-priority downloads. HTTP 304 requires a cached validator and reuses release metadata only. The package still needs signature and file verification.

The [installation guard](../src/win/guard.rs) waits on process handles, rescans for other clients every 0.5 s and observes window creation during a 30-second grace period. Each preparation request has its own reply channel. A late reply cannot authorize another attempt. The input worker must confirm that it is idle and has released held inputs before handoff. The helper checks the saved binding, process snapshot and file again before replacement. No game, window or profile data goes into the update request.

## Profile binding

Each profile has one `Binding`. Selecting a mode replaces the previous target. Turning off the active switch or clearing the selection sets the binding to `Unselected`. Canceling the list, losing focus, or stopping automation keeps the binding. Target changes are locked while automation is enabled.

Manual selection saves the executable name. The process handle, PID, and creation time stay in memory. A background scan looks for a unique candidate before reconnecting. A client that overlapped the original selection can't take over.

TKC3 and TKP3 version 2 insert one mode byte before each TKP1 record. Values 0 through 4 mean no target, everywhere, PoE, Diablo and manual respectively. Only manual selection stores an executable name. Unknown combinations fail validation. An empty target in version 1 means Diablo. Only the reserved slot 0 of TKC3 version 1 can migrate the built-in Diablo name to General, and only if there is no conflict. Import and duplicate preserve the mode.

[Target selection](../src/win/processes.rs) checks the image name, foreground window and PID. [Detection rules](../src/games.rs) compare complete executable names case-insensitively. For ambiguous or renamed images a separate reader checks local version resources. Product names require corroboration by the original filename or other matching fields. The queue is bounded and results are cached by PID and creation time. Input waits for confirmation. With shared PoE names the install directory only affects the displayed title. The tray menu watches window events only while open in a game mode. [MSAA](../src/win/access.rs) exposes the focused control name and state.

## Input and storage failures

Keyboard holds add a 200 ms upper bound to the next scheduler deadline. Focus events still wake the worker immediately. Three consecutive failed sends produce **Input blocked**. Failed releases are retried before another hold. The UI debounces snapshot writes and retries transient failures after 0.5, 1, 2 and 5 seconds. It compares the stored snapshot with its original before writing. An ambiguous client is reconsidered after a short delay using PID and creation time.

A worker reply identifies the input session. A delayed window message only wakes the UI. On Stop, the worker makes up to 12 release attempts within a 200 ms retry budget. A subsequent Stop retries only outstanding inputs.

## Assignments and activation

`keys.rs` preserves the 119 action IDs and 109 activation IDs used in 3.2.4. The pickers expose 97 actions and 37 activation options. Activation IDs 66 and 68 still mean Scroll Lock and Pause. Middle mouse remains 106. Wheel up and down append IDs 109 and 110. Conflicts compare typed keyboard, mouse button and directional wheel sources. Display order and localized labels never define stored IDs.

Raw Input provides signed vertical wheel deltas. The first 120 units in the selected direction toggle immediately. Reversing direction discards a partial step. A gap of at least 200 ms between message timestamps starts a new gesture. HecLoop ignores its own tagged packets and suppresses activation for gestures over its UI. No wheel timer is required. Profile changes and power transitions reset the input state.

The registry reads TKC3 v1–5 and import reads TKP3 v1–4. Variable counts, blank assignments, automatic targets or a metadata-based PoE flag use TKC3 v5 and TKP3 v4. After the mode byte comes TKP4 (854 bytes) with count and flags, four arrays of 15 little-endian u32s, activation ID, name, executable and padding. Unused positions contain disabled blank rows (ID 65535, 100 ms). Checks cover length, CRC, ranges, flags and unused entries. Older records retain all ten rows and explicit targets. Where no extension is needed the writer retains snapshot versions 2–4 and export versions 2–3.

## Search, selection and profile icons

[Search](../src/search.rs) caches the immutable action and activation terms for each language. The process and profile indexes belong to the list snapshot. Results sort by exact match, prefix, word start, substring, synonym and category. Alternate-layout matches follow direct matches. Ties retain catalog order. [Dropdown state](../src/win/dropdown.rs) separates UTF-8 cursor and selection boundaries, hover, keyboard position and stored ID. Painting and hit testing use the same visible row rectangles. Only a visible result can be accepted. Mouse scrolling and keyboard navigation stay inside the popup.

A scan updates the process entries without replacing the editor. Reopening during a pending scan discards its results and requests fresh data. Selection checks the live process, PID, creation time and executable path. A heading or window title cannot authorize automation. Icons use the explicit game mode, then a recognized manual image, then whole name tokens. An ambiguous name stays neutral. Icons are computed in memory and reuse the settings glyphs. The header uses the measured brand width, content origin and remaining space before the window controls.

## Timing and Low load mode

The profile stores raw intervals separately from the Low load mode setting in bit 7 of the mode byte. `Profile::low_load` also applies the target policy. PoE auto-detection and recognized manual clients share the game classifier. Focus changes do not alter the policy. The editor validates the full draft against the saved interval range. The readout and the engine use `Row::effective_ms`. The worker receives a validated snapshot. Draft edits do not change the profile.

Both modes use up to 15 clocks on one worker. Before sending, the worker checks the key, target and command generation. Stop invalidates the session before waking the worker. Pending releases take priority. In standard mode a bit set merges identical repeats in one pass. Clocks keep their phase unless less than half a period remains after a late wake. Focus recovery starts a fresh phase.

Low load mode staggers initial starts over the shortest active base period. Each successful repeat schedules one next deadline relative to the return of SendInput. This conservative timestamp includes the call itself. With B = max(500, configured milliseconds), the worker draws a uniform integer from max(500, ceil(0.85 B)) through floor(1.15 B). One SplitMix64 stream per worker uses rejection sampling. The input field stops at 600,000 ms. Internal waits may reach 690,000 ms.

The original deadline survives conflicts. The worker applies the latest of that deadline, any retry time, the shared 500 ms key limit and the global 30 ms limit. Accepted downs count even if a partial pair needs a separate release. A failed down consumes no slot. The oldest ready deadline wins among nominated keys. Circular order resolves ties and duplicate assignments. A full base period late, the occurrence expires and the row restarts without catch-up. Key history survives session changes in memory. Holds and releases bypass pacing.

## Row count and layout

The action and activation lists share one geometry calculation. Between visible groups the layout reserves 6 DIP, a 1 DIP separator, and 4 DIP before the next header. Only item rectangles accept clicks.

A profile owns a vector of 1–15 rows. At start the engine copies them into a fixed array of 15 slots. A structure edit saves before replacing the live model. Renaming uses the icon dictionary only while the target is automatic. Choosing or clearing a target manually clears that flag. Legacy targets remain explicit.

`Layout::for_rows` sizes the two columns from the client area. Only the row viewport scrolls. Reflow samples the current geometry on the UI timer. A departing row cannot receive clicks. Disabling animation applies the final geometry immediately.

## Targets and background work

New profiles default to no target unless the name identifies a supported game unambiguously. Explicit choices take priority. Start commands share the same validation in the main window, tray and activation handler.

Shell enumeration and profile transfers run on short-lived workers. Each background job returns its result over a channel. A temporary 750 ms timer checks completion if message delivery fails. Profile file jobs time out after 120 seconds. Update scheduling uses a separate timer and the persisted deadline. The [PE reader](../src/update/pe.rs) checks the Windows version resource after signature and digest verification.
