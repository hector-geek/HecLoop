# Using HecLoop

Try the [Notepad example](../README.md#getting-started) first. Open **?** in the title bar for help. Hover over a control to see what it does.

## Choose a target

Stop automation before changing a profile. Choose one way to direct input.

- **Window / process** binds the profile to one running instance. Search by window title, executable name, or process ID (PID). Check the PID if several copies are open. The list refreshes when you open it. Use the circular arrow to refresh without losing your search.
- **Auto-detect Diablo** and **Auto-detect Path of Exile** wait for a matching game window in the foreground. Launchers don't count. Path of Exile 2 is included.
- **Work everywhere** sends input to the active application. Check which window has focus before starting.

Selecting a window turns off the three mode switches. Turning off the active switch or choosing **Clear selection** removes the target and prevents automation from starting. Closing the list without choosing anything keeps the current target.

For a specific target, switching away pauses input. HecLoop attempts to release held keys and buttons when the target loses focus or you stop automation. When focus returns, repeats resume without replaying missed presses. Stop before switching windows if a key release could affect another app.

## Actions and activation

A new profile has nine disabled rows for 1–5, Q, Space, and the left and right mouse buttons. Choose an action, check **On**, and set an interval or select **Hold**. Gray indicates an inactive row, green means repeat, and blue means hold. A held input stays down without repeating.

Use **+** to add a blank row and **−** to remove the last one. Right-click a row to move, duplicate, or delete it. Copies start disabled. Hover over a row or focus it to reveal the trash icon. Deletion is immediate, even for configured rows. The remaining rows are renumbered. Each profile keeps 1–15 rows. The counter shows how many are on. Scroll the list to reach more rows without moving the controls.

### Supported inputs

The action list has 97 choices in eight groups. Use letters, digits, punctuation, F1–F12, arrows, navigation keys, the numeric keypad, Space, Tab, Enter, Esc, Backspace, Shift, Ctrl, or Alt. Mouse actions include left, right, and middle clicks and both vertical wheel directions.

**Activation key** has 37 choices in four groups. Middle mouse is the default. Other options include Wheel up, Wheel down, F1–F11, Insert, Delete, Home, End, Page Up, Page Down, Pause, Scroll Lock, and the numeric keypad (0–9, multiply, divide, add, subtract, and decimal).

- An enabled action can't share the activation key. Opposite wheel directions count as different inputs.
- A held key or button can't appear in another enabled row. Wheel actions can't be held.
- For wheel activation, scroll one full step outside HecLoop. Continuous scrolling counts once. Pause for at least 200 ms before scrolling again to stop. The active application can still receive the scroll.

### Intervals

Enter or paste a whole number from 1–600,000 ms using up to six digits without commas. Press Enter or leave the field to save. For half a second, enter `500`. A red border marks an invalid value when you try to save. Empty, negative, fractional, and out-of-range values block startup. Correct the entry or press Esc to restore the last saved value.

Standard mode uses fixed intervals. If two rows repeat the same input at the same time, HecLoop sends one press. Each row keeps its own schedule. Windows scheduling and system load can delay delivery.

### Low load mode

Stop automation and use the leaf switch under **Performance** in the main window or tray. The setting starts off. Path of Exile auto-detection and recognized manual PoE and PoE 2 targets turn it on and lock it. Choosing a different target restores your preference.

The minimum interval is 500 ms per input, even across duplicate rows. A saved 100 ms interval displays as 500 ms. Hover over it to see both values. Turning off the mode restores the shorter interval.

The first press can happen immediately. Other rows start in sequence, with at least 30 ms between different inputs. Each repeat varies by up to ±15% of the effective interval, subject to the 500 ms minimum. For example, 500 ms gives 500–575 ms and 1,000 ms gives 850–1,150 ms. A repeat delayed by a full base interval is skipped. Holds and releases don't wait for a repeat slot.

## Search

Open a list and type. Exact matches appear first. The check mark identifies the saved choice. Clear the search to browse categories.

- Find actions and activation keys by name, category, shortcut, or technical label. Both `MMB` and `MButton` find the middle mouse button.
- Find profiles by name, mode, game, or executable. The second line shows the active row count and saved target. A game icon alone doesn't identify a running client.
- Search checks both supported keyboard layouts locally without changing your text. Closing the list discards the query. See [search limits](LIMITATIONS.md#search-and-icons).

Use the arrow keys or Page Up and Page Down to move through results. Tab and Shift+Tab move focus. Home and End jump to the start or end of the field or list. Enter selects a visible result. Esc clears the query, then closes the list. The **×** in the field clears only the text.

Drag or hold Shift while moving the cursor to select text. Ctrl+A, Ctrl+C, Ctrl+X, and Ctrl+V select all, copy, cut, and paste. Hold Ctrl with Left or Right to move by word, or with Backspace or Delete to remove a word.

## Profiles

Open **•••** next to the profile name to create, duplicate, rename, import, export, or delete a profile. You can save up to 24 profiles. Names must be unique and fit within 40 UTF-16 code units. General can't be renamed or deleted. Deleting a profile requires confirmation. Press Esc to cancel. At least one profile must remain.

General starts without a target. A name like `D4` or `PoE2` selects the corresponding game series for a new profile. Ambiguous names leave the target unset. Renaming updates the suggested target until you explicitly select or clear one. A manual selection saves the executable name. After restarting, select the intended window again if several copies are running.

### Import and export

You only need `HecLoop.exe` to run the app. No installation is required. HecLoop stores profiles and settings in the current user's Windows registry under `HKCU\Software\Hector Geek\HecLoop`. Copying the EXE alone won't transfer them.

To back up profiles or move them to another computer, export each one as a `.tkc` file. On the new computer, import each file from the profile menu or drop it onto the main window. Review the profile, choose a unique name, and confirm. Check the target and enabled actions before starting.

Each file contains one profile, including its target, activation key, actions, intervals, and Low load mode setting. Review names and assignments before sharing. See [migration and rollback](UPDATES.md#from-tenkeyclicker-301).

## System tray

Drag an empty part of the title bar to move the window. Minimize to hide it in the tray and keep unfinished profile edits for this session. Windows may place the icon in the overflow menu.

Right-click the tray icon to check the status, profile, target, and activation key. Use the menu to open the profile, window, or activation key list. Use the sun or moon to switch themes and the language selector to change languages in the tray or title bar. Choose a permanent folder for the EXE before enabling **Start with Windows**.

## Troubleshooting

- **Start is unavailable.** Choose a target, enable at least one assigned row, and correct any red interval fields. In older profiles, replace retired activation keys. Replace unsupported actions such as G4/G5 or F13–F24, or turn those rows off.
- **The target receives no input.** Check focus and the PID. For mouse actions, keep the pointer over the target. If game detection misses a client, select its window manually. Windows may block input to elevated apps. See [Windows input limits](LIMITATIONS.md#windows-input).
- **The shortcut doesn't work.** Check for assignment conflicts, try the Start button, and review [device limitations](LIMITATIONS.md#input-devices-and-older-versions).
- **An update is waiting.** Save your changes and check [when updates install](UPDATES.md#when-updates-install).

[Documentation](INDEX.md)
