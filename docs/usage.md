# LauncheR user guide

Extract the ZIP before running anything. Double-click LauncheR.exe to try the portable build. It starts in the notification area. To start at sign-in, exit the portable instance from its tray menu and run Install.cmd. The installer copies the app to %LOCALAPPDATA%\Programs\LauncheR and creates a per-user Startup shortcut. Keep the extracted setup files for removal.

Open Settings → Theme to preview Prism, Windows 11 or Windows 10, choose Light or Dark, and click Save. Prism in dark mode is the default. Use @light or @dark to change the theme. The panel uses the Modeldeck Prism palette and requests acrylic blur from Windows. The choice is saved in %LOCALAPPDATA%\LauncheR\theme.txt.

Tap Win, left-click Start or click the tray icon. Type an app name or initials, navigate with Up/Down or Ctrl+W/S and press Enter. Press Win or Esc to go back one level or dismiss the main panel. **Settings → General → Max entries shown** sets the visible list size from 1 to 20, with 10 by default. Quick Access shows pins first, then frequent and recent apps. Extra search matches remain accessible by scrolling.

## Keyboard and app settings

Tab and Shift+Tab cycle through results. Up and Down work while searching. Left and Right cycle when the field is empty and move the caret when editing text.

Press **Shift+Enter** on an app, plugin result or command to open a dropdown over the results. Use W/S or the arrow keys to navigate, Enter to select and Esc to go back. **Info** shows the app launch path, plugin details or command description. **Pin** keeps a result at the top of Quick Access and matching searches. **Prior** boosts a match above ordinary results. Use the same menu to remove either setting. Windows cannot be pinned.

App actions include Hide, Aliases, Shortcuts, Rename and Blacklist. Hide moves an app to Hidden. Blacklist excludes it from both lists. Enter confirms each new alias or recorded shortcut and Ctrl+Enter saves the list.

Choose Record shortcut and hold Ctrl, then D, then S together before releasing to record Ctrl+D+S. Use the same order to launch that app while LauncheR is running. Ctrl+D alone is deferred until release. Use Ctrl or Alt with letters or digits, optionally Shift, or a function key except F12. The shortcut takes priority over other programs, so avoid combinations you already use. Choose Remove and save to clear a shortcut.

In Settings, A/D changes tabs. Press S to enter the options and W from the first row to return to tabs. Press W again to reach Save and Cancel in the top right. A/D switches buttons. Enter or Space activates the focused control. The arrow keys work in place of WASD. In Plugins, W/S moves between rows and A/D selects an action. Ctrl+Z undoes a pending edit.

## Updates

Open **Settings → Updates** to see your version, read release notes or select **Check now**. LauncheR checks [stable releases on GitHub](https://github.com/chillyfrog123/LauncheR/releases/latest) at startup and every six hours by default. Turn automatic checks on or off, then choose **Save**. Manual checks work even when automatic checks are off. Notifications for detected new versions are always enabled.

Each new version gets one themed notification in the bottom-right corner of the monitor under your pointer. Click the notification to open Updates, close it with × or let it disappear after 12 seconds. A dot on the Updates tab marks an available version.

Save or cancel any pending edits before choosing **Update & restart**. LauncheR downloads the Windows x64 ZIP, checks its size and SHA-256 against GitHub and checks the executable's product and version. Windows PowerShell replaces only the running copy of LauncheR.exe, so your settings and Startup shortcut stay in place. The folder must be writable. If the replacement fails to start, the updater attempts to restore the previous version.

## Search

Open **Settings → Search** to set the category order for ties. Use the up and down buttons, or select a source with Up/Down and move it with Left/Right. Save applies the order across sessions. Reset order restores Open windows, Plugins, Applications and Commands.

LauncheR checks for windows when you open the panel. Search by title or executable name. For example, type Discord and press Enter on the window result to restore the existing window. Choose the app result to launch the shortcut. Windows on other virtual desktops, hidden tray windows and some elevated apps may be unavailable.

## Plugins

LauncheR ships without any plugin or companion application. Open **@options → Plugins** to check the signed catalog. Select Install or Update and choose Save. The store automatically reconnects an installed plugin to a compatible running app, its saved path, Windows App Paths registration or common installation folders. If a portable app is not running or registered, choose Locate app once. TaskE needs version 0.6.3 or later to launch directly from the plugin. Download opens the application's release page.

**Private testing** requires a separate download of the signed catalog ZIP. Extract it and choose **Open file → catalog.json**. Keep the matching JSON files together. For TaskE, use version 0.6.3 or newer and close older running copies. Select Install or Locate app, then Save. Try `@resources`, `@taske` or `@internet`.

**Updates** run in the background on startup and every six hours for registered store plugins. Check updates refreshes immediately. The online store makes anonymous requests to GitHub and needs a publicly readable catalog for live updates. For offline use, open a signed catalog bundle with Open file. A failed network check keeps the last verified catalog and installed plugins available.

**Manage** a plugin by clicking Enabled or Disabled, or choose Remove to unregister it. Choose Save to apply changes. Removing a plugin leaves its app alone. Settings are stored under %LOCALAPPDATA%\LauncheR in search.json.

**Manual plugins** are also supported. Open file can register a trusted custom JSON beside a matching EXE without a catalog signature. Review its path before saving. Only use files from sources you trust.

## Commands

Type @ to list commands and enabled plugin actions. Matching pins come first, followed by Prior entries. Within each group, LauncheR prefers results selected more often from typed searches, then the saved category order, then recent use. Selecting items on the home screen does not increase search frequency.

- In light mode, @dark switches to dark mode.
- In dark mode, @light switches to light mode.
- @hidden or Win+Enter opens hidden apps. Choose Unhide, or use Settings → Hidden to restore an app and change the shortcut.
- @options opens the same settings as the tray menu; @settings, @preferences and @config are aliases.
- @shutdown opens a confirmation with Cancel selected. Use A/D or the arrow keys to select a button, then press Enter. Shutdown unlocks after one second. Esc cancels.
- @quit or @exit asks before exiting LauncheR. Cancel is selected initially. Choose Quit with D or Right and press Enter after one second. Esc cancels. Quit in the tray menu still exits immediately.

## Filters

Open **Settings → Filters**. Windows Bloat starts on. Windows Office, Windows Tools and Windows Apps start off. Matching applications disappear from search and Quick Access once you save. Pins, global shortcuts, open windows and plugin actions stay available. Filters leave Windows and your Hidden and Blacklist preferences unchanged.

Use W/S to move between groups and A/D to choose the switch or **Edit**. The arrow keys work too. Press Enter or Space to activate a control. Within Edit, press / to search, then Enter to focus the first match. Select **Remove** to exclude a rule from this group. **Add application** searches the complete index, including filtered entries. You can also use **Shift+Enter → Add to filter** on an app result and choose a group.

**Reset group** restores its original members and on/off state. **Reset all to defaults** restores all four groups. Ctrl+Z undoes a pending change. Esc backs out of search, the picker or the group. From the tab bar, press W to reach **Save**. Cancel discards your changes.

## Changing the shortcut

Win is the default. In Settings, click Record shortcut, hold the desired keys together (for example Ctrl + Shift + K), release them, and choose Save. Recording only runs while Settings has focus. Esc cancels recording. Combine Ctrl, Alt or Win with a letter, digit or Space. A function key can be used alone except F12. Use Reset to Win and Save to restore the default. Escape or Cancel discards changes.

The shortcut takes effect immediately and is saved in %LOCALAPPDATA%\LauncheR\shortcut.txt. A custom shortcut returns Win to Windows while the launcher is closed. Left-clicking Start still opens LauncheR. If Windows refuses a new combination, the existing shortcut stays active. If the saved combination is unavailable at startup, Win is used for that session.

Exiting releases the hooks and restores normal Start behavior immediately. Run Uninstall.cmd after exiting to remove the installed copy and Startup shortcut. If the tray icon is inaccessible, end LauncheR.exe in Task Manager.

The app uses local Start menu shortcuts and Windows Get-StartApps. The global keyboard and mouse hooks distinguish Win taps, chords and taskbar clicks. Shortcut recording saves only the chosen bindings. Windows shortcuts that require physical key input, elevated windows, exclusive fullscreen applications and secure desktops can behave differently. Start button detection depends on Explorer exposing StartButton through UI Automation. A Windows Search panel already in front can keep focus. Close it with Escape first.

The executable is unsigned. A downloaded archive may be subject to Windows security or organizational restrictions.

## Building

Use Rust stable for x86_64-pc-windows-msvc with the Visual Studio C++ build tools and Windows SDK. Run cargo build --release --locked and cargo test --release --locked. The optional ignored tests query the interactive Windows taskbar and app index. Package target/release/LauncheR.exe, GPUI-LICENSE and the files in packaging together.

The text field adapts the GPUI 0.3.0 input example under Apache-2.0. See [GPUI-LICENSE](../GPUI-LICENSE).
