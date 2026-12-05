<div align="center">

<img src="assets/logo.png" alt="NetBar Logo" width="84" />

# NetBar

**Ultra-lightweight native Rust network, CPU, and RAM monitor for Windows 10 & 11.**

[![CI](https://github.com/sh00von/netbar/actions/workflows/ci.yml/badge.svg)](https://github.com/sh00von/netbar/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/sh00von/netbar?style=flat&color=00E5A0)](https://github.com/sh00von/netbar/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6?style=flat)](https://github.com/sh00von/netbar/releases)
[![Size](https://img.shields.io/badge/binary-~207%20KB-111316?style=flat)](https://github.com/sh00von/netbar/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/sh00von/netbar?style=social)](https://github.com/sh00von/netbar/stargazers)
[![GitHub forks](https://img.shields.io/github/forks/sh00von/netbar?style=social)](https://github.com/sh00von/netbar/network/members)

*Single ~230 KB executable · ~10 MB RAM · < 0.1% CPU · Zero dependencies*

<br />

![NetBar Themes & Stats Popup Preview](assets/preview.png)

</div>

---

## Features

- **Micro 2-Row Bar (`168 × 38 px`)** — Live `↓` / `↑` speeds on top, `CPU %` & `RAM %` with 2px color-coded underline bars below.
- **Click-to-Expand Stats Popup** — Left-click for a live 60-second sparkline chart, Session & Today's total data usage, network adapter switcher + IPv4, exact RAM GB, and quick Task Manager launch.
- **Floating or Taskbar Overlay** — Drag anywhere with edge snapping, or overlay directly on your Windows taskbar next to the system tray.
- **Minimal & Customizable** — Sharp borderless flat design, 4 built-in themes (`Pitch Carbon`, `Midnight Nord`, `Pure Light`, `Auto`), and custom `#RRGGBB` hex colors via `config.ini`.
- **Native Win32 & HiDPI** — Written in pure Rust (`windows` crate), Bytes/s ↔ Mbps toggle, opacity, refresh rate (`0.5s / 1s / 2s`), lock position, click-through mode, Start with Windows, and built-in **Check for Updates** (with daily silent auto-check).

## Install

### PowerShell One-Liner (Instant)
```powershell
irm https://raw.githubusercontent.com/sh00von/netbar/main/install.ps1 | iex
```

### Scoop
```powershell
scoop bucket add netbar https://github.com/sh00von/netbar
scoop install netbar
```

### Direct Download
Grab the latest release from [**GitHub Releases**](https://github.com/sh00von/netbar/releases/latest):
- **`netbar-x86_64.msi`** — Native Windows Installer (per-user, no admin prompt, auto-starts with Windows)
- **`netbar-setup-x86_64.exe`** — Wizard installer
- **`netbar-x86_64-portable.exe`** — Single portable `.exe`, run anywhere

### Build from Source
```powershell
git clone https://github.com/sh00von/netbar.git
cd netbar
cargo build --release
.\target\release\netbar.exe
```

## Controls

| Action | Result |
| :--- | :--- |
| **Left-click** | Toggle live stats popup (sparkline, daily totals, adapter picker) |
| **Left-click + drag** | Move anywhere (snaps to screen edges) |
| **Right-click** *(bar or tray)* | Settings menu (Taskbar Overlay, Mbps, Theme, Opacity, Config, Startup, Exit) |

> Custom themes & options live in `%APPDATA%\NetBar\config.ini` (Right-click → **Config → Open config.ini**).

## Author

**Md. Minaruzzaman Shovon**  
[shovon.bd](https://shovon.bd) · [minar.svn@gmail.com](mailto:minar.svn@gmail.com) · [@sh00von](https://github.com/sh00von)

## License

[MIT](LICENSE) © Md. Minaruzzaman Shovon
