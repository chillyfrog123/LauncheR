<div align="center">
  <img src="icons/LauncheR.png" width="88" alt="">
  <h1>LauncheR</h1>
  <p>A keyboard-first app launcher for Windows, built with Rust and GPUI.</p>
  <p><strong><a href="https://github.com/chillyfrog123/LauncheR/releases/latest">Download for Windows</a></strong> · <a href="docs/usage.md">User guide</a> · <a href="docs/usage.md#building">Build from source</a></p>
  <img src="docs/images/search.png" width="704" alt="Typing win in LauncheR finds Windows Tools, Windows Security, PowerShell and Media Player">
  <p>Tap <kbd>Win</kbd>, type a name or initials, and press <kbd>Enter</kbd>.</p>
</div>

## Start with the apps you use

Open LauncheR on the monitor under your pointer. Quick Access remembers your three most frequently launched apps and the most recent other app across sessions. Start typing to narrow the list. If the name slips your mind, try initials like `wp` for Windows PowerShell.

| Prism · Dark | Windows 11 · Light |
| :---: | :---: |
| ![Quick Access in dark Prism](docs/images/quick.png) | ![Quick Access in light Windows 11 style](docs/images/light.png) |

## Give an app a shorter name

Select Calculator and press <kbd>Shift</kbd> + <kbd>Enter</kbd>. Add `math` as an alias and press <kbd>Enter</kbd> to save. Next time, searching for `math` brings up Calculator.

<p align="center"><img src="docs/images/app.png" width="620" alt="Calculator settings with calc and math aliases and the Ctrl + M + C shortcut"></p>

Each app can have two aliases and a global shortcut. In this example, hold <kbd>Ctrl</kbd>, then <kbd>M</kbd>, then <kbd>C</kbd> together to open Calculator directly. You can even hide an app from search and keep its shortcut.

## Run commands from search

Type `@` to see built-in commands and enabled plugin tabs. The `@quit` command asks for confirmation before exiting LauncheR. Open **Options → Search** to reorder open windows, plugins, applications and commands. Open **Options → Plugins** to add, disable or remove an optional integration. See the [TaskE plugin](catalog/README.md) for tab searches such as `resources`, `@resources` and `@taske`. Use `@light` or `@dark` to switch modes, `@hidden` to restore hidden apps, and `@options` to change your settings.

<p align="center"><img src="docs/images/commands.png" width="650" alt="Command results for light mode, hidden apps, options and quitting LauncheR"></p>

## Choose your Windows style

Open **Options → Theme** to preview Prism, Windows 11 or Windows 10. Each style supports light and dark modes. Press <kbd>Enter</kbd> to save or <kbd>Esc</kbd> to cancel.

<p align="center"><img src="docs/images/themes.png" width="530" alt="Theme options with Prism, Windows 11 and Windows 10 previews and a light or dark toggle"></p>

## Get started

1. Download the **LauncheR ZIP** from the [latest release](https://github.com/chillyfrog123/LauncheR/releases/latest) and extract it.
2. Run `LauncheR.exe`. The orange icon appears in the notification area.
3. Tap <kbd>Win</kbd> or click Start. Use <kbd>↑</kbd> and <kbd>↓</kbd> to select an app, <kbd>Enter</kbd> to open it and <kbd>Esc</kbd> to dismiss the panel.

**Prefer the usual Windows key?** Record a different shortcut in **Options → General**. Clicking Start still opens LauncheR. Choose **Quit** from the tray to restore normal Start behavior.

**Want it at sign-in?** Quit the portable copy and run `Install.cmd` from the extracted folder. The executable is unsigned. See the [user guide](docs/usage.md) for shortcut behavior, Windows limitations and removal instructions.

---

<sub>Screenshots show LauncheR v0.1.0 with sample shortcuts and preferences. Built with Rust and GPUI. <a href="GPUI-LICENSE">GPUI license</a></sub>
