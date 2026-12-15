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
- **Multi-monitor support**: move windows and whole workspaces between monitors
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
4. Copies the GlazeWM config and helper scripts to `~/.glzr/glazewm/`
5. Resolves all paths dynamically (no hardcoded usernames)
6. Installs yasb via winget and copies its config + styles to `~/.config/yasb/`
7. Sets the Explorer selection rectangle colors from `themes/windows/selection-colors.reg`
8. Launches GlazeWM

</details>

> yasb watches `~/.config/yasb/config.yaml` and `~/.config/yasb/styles.css` for changes,
> so styling is entirely config-driven. See [Configuration](#configuration) to make it your own.

## Keybindings

`alt` is the WM key; the extra modifier says what acts: `alt` focuses,
`alt+shift` moves, `alt+ctrl` resizes. Directions are `h/j/k/l` or the arrow
keys. `alt+space` is left free for yasb Quick Launch.

### Windows

| Binding | Action |
|---------|--------|
| `alt+h/j/k/l` | Focus window in direction |
| `alt+shift+h/j/k/l` | Move window (past the screen edge it moves to the next monitor) |
| `alt+ctrl+h/j/k/l` | Resize by 5% (left/right narrower/wider, up/down taller/shorter) |
| `alt+r` | Resize mode: `h/j/k/l` in 2% steps, `esc`/`enter`/`alt+r` to exit |
| `alt+f` | Toggle fullscreen (covers the bar) |
| `alt+ctrl+f` | Toggle maximized fullscreen (taskbar and bar stay visible) |
| `alt+shift+f` | Toggle floating (centered) |
| `alt+ctrl+shift+f` | Focus mode: pin the window on top at its current size, press again to tile |
| `alt+t` | Toggle window borders on/off |
| `alt+c` | Cycle focus tiling / floating / fullscreen |
| `alt+v` | Toggle tiling direction (next window beside or below) |
| `alt+m` | Minimize |
| `alt+shift+q` | Close window |

### Workspaces

| Binding | Action |
|---------|--------|
| `alt+1`-`alt+9` | Switch to workspace (press again to jump back) |
| `alt+shift+1`-`alt+shift+9` | Move window to workspace and follow |
| `alt+,` / `alt+.` | Previous / next workspace that has windows |
| ``alt+` `` | Last used workspace |
| `alt+shift+,` / `alt+shift+.` | Move workspace to the monitor on the left / right |

### Apps and GlazeWM

| Binding | Action |
|---------|--------|
| `alt+enter` | Windows Terminal |
| `alt+shift+r` | Reload config |
| `alt+shift+w` | Redraw windows |
| `alt+shift+p` | Pause / unpause all other keybindings |
| `alt+shift+e` | Exit GlazeWM |

## Project Structure

```
windots/
├── themes/
│   ├── glazewm/
│   │   ├── config.yaml           # Main GlazeWM config
│   │   └── scripts/
│   │       ├── focus-mode.ps1    # Pin the focused window on top (alt+ctrl+shift+f)
│   │       └── toggle-borders.ps1 # Turn window borders on/off (alt+t)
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

Config is installed to `~/.glzr/glazewm/config.yaml` and the keybinding helper
scripts to `~/.glzr/glazewm/scripts/`. Edit the config directly and press
`alt+shift+r` to reload it. `alt+t` rewrites the `window_effects` border
settings in that file, so the border state persists across restarts.

GlazeWM does not launch the bar (`startup_commands` is empty), so yasb needs
its own login autostart entry.

### yasb

Config is at `~/.config/yasb/config.yaml` (bars, widgets, and layout) and `~/.config/yasb/styles.css` (colors and styling). The installer copies the defaults from `themes/yasb/` and resolves the `__USERPROFILE__` placeholder to your home directory, so no usernames are hardcoded. yasb watches both files, so edits apply live. The `:root` CSS variables (`--yasb-*`) in `styles.css` control the bar's colors. Change them to restyle the whole bar.

## Related Projects

| Project | Description |
|---------|-------------|
| [GlazeWM](https://github.com/glzr-io/glazewm) | Tiling window manager for Windows |
| [yasb](https://github.com/amnweb/yasb) | Feature-rich, customizable status bar for Windows |

## License

[MIT](LICENSE)
