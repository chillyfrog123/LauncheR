# LauncheR user guide

Extract the ZIP before running anything. Double-click LauncheR.exe to try the portable build. It starts in the notification area. To start at sign-in, exit the portable instance from its tray menu and run Install.cmd. The installer copies the app to %LOCALAPPDATA%\Programs\LauncheR and creates a per-user Startup shortcut. Keep the extracted setup files for removal.

Open Options → Theme to preview Prism, Windows 11 or Windows 10, choose Light or Dark, and click Save. Prism in dark mode is the default. Use @light or @dark to change the theme. The panel uses the Modeldeck Prism palette and requests acrylic blur from Windows. The choice is saved in %LOCALAPPDATA%\LauncheR\theme.txt.

Up to ten results appear at a time in a vertical list centered on the monitor under your pointer. The search box stays above the list as it shrinks. Options opens on the same monitor as the pointer. Tap either Windows key, left-click Start or click the tray icon. Type an app name or initials, navigate with Up and Down, and press Enter. Click a result to launch it. Escape, pressing the shortcut again or switching away closes the panel. Quick Access uses common apps plus selections from this session. Right-click the tray icon for **Options** or **Quit**. Refresh apps is inside Options.

## Keyboard and app settings

Tab and Shift+Tab cycle through results. Up and Down work while searching. Left and Right cycle when the field is empty and move the caret when editing text.

Press Shift+Enter on an app. Set up to two searchable aliases, hide or restore the entry, and record a global launch shortcut. Tab or Up and Down move between controls. Space activates the selected button. Ctrl+Z undoes an unsaved change, Enter saves and Esc cancels. Preferences are stored by app target in %LOCALAPPDATA%\LauncheR\apps.json.

Choose Record shortcut and hold Ctrl, then D, then S together before releasing to record Ctrl+D+S. Use the same order to launch that app while LauncheR is running. Ctrl+D alone is deferred until release. Use Ctrl or Alt with letters or digits, optionally Shift, or a function key except F12. The shortcut takes priority over other programs, so avoid combinations you already use. Clear removes the shortcut after saving.

In Options, Tab switches General and Theme. On General, use arrows or A/D to move and Space to activate. On Theme, Up/Down switches between the style and color rows. Left/Right or A/D changes the value. Ctrl+Z undoes an unsaved change. Enter saves.

## Commands

Type @ to see only commands. Ordinary searches show app names beginning with the query, then other names containing it, then commands in the same order. Scroll or use the arrow keys to reach more results. Initials and fuzzy matches are a fallback when nothing matches directly. Press Enter or click a result to run it.

- In light mode, @dark switches to dark mode.
- In dark mode, @light switches to light mode.
- @hidden lists hidden apps. Enter opens their settings. Choose Unhide and save. Hidden apps keep their global shortcuts.
- @options opens the same settings as the tray menu.
- @quit exits LauncheR and restores normal Start behavior until you reopen it.

## Changing the shortcut

Win is the default. In Options, click Record shortcut, hold the desired keys together (for example Ctrl + Shift + K), release them, and choose Save. Recording only runs while Options has focus. Esc cancels recording. Combine Ctrl, Alt or Win with a letter, digit or Space. A function key can be used alone except F12. Use Reset to Win and Save to restore the default. Escape or Cancel discards changes.

The shortcut takes effect immediately and is saved in %LOCALAPPDATA%\LauncheR\shortcut.txt. A custom shortcut returns the Windows key to Windows. Left-clicking Start still opens LauncheR. If Windows refuses a new combination, the existing shortcut stays active. If the saved combination is unavailable at startup, Win is used for that session.

Exiting releases the hooks and restores normal Start behavior immediately. Run Uninstall.cmd after exiting to remove the installed copy and Startup shortcut. If the tray icon is inaccessible, end LauncheR.exe in Task Manager.

The app uses local Start menu shortcuts and Windows Get-StartApps. The global keyboard and mouse hooks distinguish Win taps, chords and taskbar clicks. Shortcut recording saves only the chosen bindings. Windows shortcuts that require physical key input, elevated windows, exclusive fullscreen applications and secure desktops can behave differently. Start button detection depends on Explorer exposing StartButton through UI Automation. A Windows Search panel already in front can keep focus. Close it with Escape first.

The executable is unsigned. A downloaded archive may be subject to Windows security or organizational restrictions.

## Building

Use Rust stable for x86_64-pc-windows-msvc with the Visual Studio C++ build tools and Windows SDK. Run cargo build --release --locked and cargo test --release --locked. The optional ignored tests query the interactive Windows taskbar and app index. Package target/release/LauncheR.exe, GPUI-LICENSE and the files in packaging together.

The text field adapts the GPUI 0.3.0 input example under Apache-2.0. See [GPUI-LICENSE](../GPUI-LICENSE).
