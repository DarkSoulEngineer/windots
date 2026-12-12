<div align="center">

# windots

**A modern Windows desktop environment.**

[![License: MIT](https://img.shields.io/github/license/DarkSoulEngineer/windots)](LICENSE)
[![Language](https://img.shields.io/github/languages/top/DarkSoulEngineer/windots)](https://github.com/DarkSoulEngineer/windots)
[![GlazeWM](https://img.shields.io/badge/GlazeWM-v3.9-0EB0C1?logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI+PHBhdGggZD0iTTEyIDJMMyA3djEwbDkgNSA5LTVIN0wxMiAyeiIgZmlsbD0iIzBFQjBCMUEiLz48L3N2Zz4=)](https://github.com/glzr-io/glazewm)
[![yasb](https://img.shields.io/badge/yasb-v2.0.7-8B5CF6)](https://github.com/amnweb/yasb)

Tiling window manager, customizable status bar, and a one-line installer
for Windows.

![Desktop preview](assets/screenshots/full-desktop-terminal.png)

</div>

## Table of Contents

- [Description](#description)
- [Screenshots](#screenshots)
- [Requirements](#requirements)
- [Installation](#installation)
- [Keybindings](#keybindings)
- [Project Structure](#project-structure)
- [Configuration](#configuration)
- [Related Projects](#related-projects)
- [License](#license)

## Description

windots bundles [GlazeWM](https://github.com/glzr-io/glazewm) (tiling WM) and
[yasb](https://github.com/amnweb/yasb) (status bar) with ready-to-use configs,
themes, and a one-line installer.

### Features

- **Tiling window management** with vim-style navigation
- **Feature-rich status bar** with taskbar, audio visualizer, weather, volume, control center, and system tray widgets
- **Multi-monitor support** with per-monitor workspace binding
- **One-line installer** that sets up everything

## Screenshots

| | |
|:---:|:---:|
| ![Power menu](assets/screenshots/power-menu.png) | ![Multi-window layout](assets/screenshots/multi-window-layout.png) |
| *Power menu overlay* | *Tiling multi-window layout* |
| ![Brave on workspace](assets/screenshots/brave-workspace.png) | |
| *Brave browser on workspace 3* | |

## Requirements

- Windows (GlazeWM and yasb are Windows-only)
- PowerShell, run as Administrator
- [GlazeWM](https://github.com/glzr-io/glazewm) v3.9
- [yasb](https://github.com/amnweb/yasb) v2.0.7

The installer bootstraps the remaining prerequisites (Chocolatey, Git, and
Brave) automatically.

## Installation

Open **PowerShell as Administrator** and run:

```powershell
iex (iwr "https://raw.githubusercontent.com/DarkSoulEngineer/windots/main/installer/install.ps1" -UseBasicParsing).Content
```

<details>
<summary>What does the installer do?</summary>

1. Installs prerequisites (Chocolatey, Git, Brave)
2. Installs GlazeWM via MSI
3. Clones this repo to `~/windots`
4. Copies GlazeWM config + profiles to `~/.glzr/glazewm/`
5. Resolves all paths dynamically (no hardcoded usernames)
6. Installs yasb via winget and copies its config + styles to `~/.config/yasb/`
7. Launches GlazeWM

</details>

> yasb watches `~/.config/yasb/config.yaml` and `~/.config/yasb/styles.css` for changes,
> so styling is entirely config-driven. See [Configuration](#configuration) to make it your own.

## Keybindings

One rule everywhere: `alt` = focus / do it, `alt+shift` = move window and follow,
`alt+ctrl` = send window and stay, `alt+ctrl+shift` = move the whole workspace.
Directions are always `h/j/k/l` or the arrow keys. Press `alt+f1` for the full
cheat sheet ([`themes/glazewm/KEYBINDINGS.md`](themes/glazewm/KEYBINDINGS.md)).

### Windows

| Binding | Action |
|---------|--------|
| `alt+h/j/k/l` | Focus window in direction |
| `alt+shift+h/j/k/l` | Move window in direction |
| `alt+ctrl+h/j/k/l` | Send window to monitor in direction |
| `alt+ctrl+shift+h/j/k/l` | Move workspace to monitor (also `alt+shift+a/s/w/d`) |
| `alt+f` | Toggle fullscreen |
| `alt+shift+space` | Toggle floating |
| `alt+t` | Toggle tiling |
| `alt+shift+t` | Toggle tiling direction |
| `alt+w` | Cycle focus tiling / floating / fullscreen |
| `alt+shift+c` | Center floating window |
| `alt+m` | Minimize |
| `alt+shift+q` | Close window |

### Size and Transparency

| Binding | Action |
|---------|--------|
| `alt+-` / `alt+=` | Narrower / wider |
| `alt+shift+-` / `alt+shift+=` | Shorter / taller |
| `alt+ctrl+-` / `alt+ctrl+=` | More / less transparent (`alt+ctrl+0` resets) |

### Workspaces

| Binding | Action |
|---------|--------|
| `alt+1`-`alt+0` | Switch to workspace (press again to jump back) |
| `alt+shift+1`-`alt+shift+0` | Move window to workspace and follow |
| `alt+ctrl+1`-`alt+ctrl+9` | Send window to workspace, stay here |
| `alt+[` / `alt+]` | Previous / next workspace on this monitor |
| `alt+shift+[` / `alt+shift+]` | Move window to previous / next workspace |
| ``alt+` `` | Last used workspace |

### App Launchers

| Binding | Action |
|---------|--------|
| `alt+c` / `win+enter` | Terminal (Windows Terminal) |
| `alt+b` / `win+shift+enter` | Default browser |
| `alt+e` / `win+shift+f` | File Explorer |
| `alt+v` | VS Code |
| `alt+shift+,` | Windows Settings |

### Modes and GlazeWM

| Binding | Action |
|---------|--------|
| `alt+r` | Resize mode (`h/j/k/l` small steps, `shift` for big steps; `esc`/`enter`/`alt+r` to exit) |
| `alt+d` | Passthrough mode, all keys go to the app (`alt+d` to exit) |
| `alt+shift+p` | Pause / unpause GlazeWM |
| `alt+shift+r` | Reload config |
| `alt+shift+x` | Redraw windows |
| `alt+shift+e` | Exit GlazeWM |

## Project Structure

```
windots/
├── themes/
│   ├── glazewm/
│   │   ├── config.yaml           # Main GlazeWM config
│   │   ├── open-browser.ps1      # Opens the default browser
│   │   ├── copy-url.ps1          # Copies the focused browser's URL
│   │   └── profiles/
│   │       └── default.yaml      # Default: 8px gaps, 3 monitors
│   └── yasb/
│       ├── config.yaml           # Bars, widgets, and layout
│       └── styles.css            # Colors and styling
├── assets/screenshots/           # Desktop screenshots
├── installer/
│   ├── install.ps1               # One-line installer
│   └── README.md
├── README.md
└── LICENSE
```

## Configuration

### GlazeWM

Config is installed to `~/.glzr/glazewm/config.yaml`. Edit it directly or replace with a profile:

```powershell
# Switch profiles (e.g. after editing a copy in themes/glazewm/profiles/)
Copy-Item ~/windots/themes/glazewm/profiles/default.yaml ~/.glzr/glazewm/config.yaml
```

The installer also registers yasb in GlazeWM's `startup_commands`, so the status bar launches automatically when GlazeWM starts.

### yasb

Config is at `~/.config/yasb/config.yaml` (bars, widgets, and layout) and `~/.config/yasb/styles.css` (colors and styling). The installer copies the defaults from `themes/yasb/` and resolves the `__USERPROFILE__` placeholder to your home directory, so no usernames are hardcoded. yasb watches both files, so edits apply live. The `:root` CSS variables (`--yasb-*`) in `styles.css` control the bar's colors. Change them to restyle the whole bar.

The Google Calendar widget is optional: it hides itself unless you set up `~/.config/yasb/gcal/` with a Python venv and `calendars.txt`. Secret iCal URLs are deliberately not committed.

## Related Projects

| Project | Description |
|---------|-------------|
| [GlazeWM](https://github.com/glzr-io/glazewm) | Tiling window manager for Windows |
| [yasb](https://github.com/amnweb/yasb) | Feature-rich, customizable status bar for Windows |

## License

[MIT](LICENSE)
