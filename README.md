<div align="center">

<img src="assets/logo.png" alt="NetBar — Windows Network Speed, CPU, RAM Monitor & Cat Companion Logo" width="84" />

# NetBar — Windows Network Speed, CPU & RAM Monitor

**Ultra-lightweight native Rust internet speed meter, CPU & RAM monitor, and interactive desktop cat companion for Windows 10/11 & Linux (X11).**

[![CI](https://github.com/sh00von/netbar/actions/workflows/ci.yml/badge.svg)](https://github.com/sh00von/netbar/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/sh00von/netbar?style=flat&color=00E5A0)](https://github.com/sh00von/netbar/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/sh00von/netbar/total?style=flat&color=00D2FF)](https://github.com/sh00von/netbar/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Linux%20X11-0078D6?style=flat)](https://github.com/sh00von/netbar/releases)
[![Built with Rust](https://img.shields.io/badge/rust-pure%20Win32-orange?style=flat)](Cargo.toml)
[![Size](https://img.shields.io/badge/binary-~363%20KB-111316?style=flat)](https://github.com/sh00von/netbar/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat)](LICENSE)

*Single ~363 KB portable executable · ~12 MB RAM · < 0.1% CPU · Zero Electron or WebView2 bloat*

> ⭐ **If NetBar helps you monitor your connection, please star the repo** — and **fork it** to customize your own themes or companion behaviors!

<br />

![NetBar Animated Cat Companion Demo — Roaming, Cardboard Box, Petting, Traffic Zoomies, and 100% CPU Alert](assets/companion-demo.gif)

<br />

![NetBar Windows 11 Taskbar Network Speed Monitor, CPU/RAM Meter, and Stats Popup Preview](assets/preview.png)

</div>

---

## Why NetBar?

Looking for a fast, modern **TrafficMonitor alternative** or **Windows 11 taskbar network speed meter** without heavy runtimes? **NetBar** is written in pure Rust directly against the Windows Win32 API (`UpdateLayeredWindow` + `GetIfTable2`), giving you an always-on-top, flicker-free bandwidth and system monitor in a tiny standalone `.exe`—complete with an optional interactive cat companion perched on top of the bar.

- **Zero Runtime Dependencies:** No .NET Framework, Electron, Node.js, or WebView2 required.
- **Flicker-Free Always-on-Top:** Uses atomic layered compositing (`UpdateLayeredWindow` + `AC_SRC_ALPHA`) and non-focus-stealing mouse handling (`MA_NOACTIVATE`) so it stays smooth over windowed and borderless apps.
- **Per-Pixel Click-Through:** Transparent space around the companion passes mouse clicks directly through to underlying windows.
- **Taskbar Overlay or Floating Widget:** Dock cleanly next to the Windows system tray or float anywhere with edge snapping and multi-monitor HiDPI scaling.

---

## Key Features

### Live Network Speed, CPU & RAM Bar (`168 × 38 px`)
- **Real-Time Download & Upload Speeds (`↓` / `↑`):** Switch anytime between `KB/s / MB/s` and `Mbps (bits/s)`.
- **CPU & RAM Utilization:** Percentage readouts with 2px color-coded indicator bars (`normal`, `warn`, `critical`).
- **Per-Adapter Delta Tracking:** Accurate `GetIfTable2` monitoring that ignores false counter spikes when adapters connect, disconnect, or switch.

### Interactive Desktop Cat Companion (Auto-Enabled, Toggleable)
- **Perched on Top of NetBar:** Smooth anti-aliased cat companion that roams along the bar without shifting your layout.
- **Autonomous Activities:** Walks, sits & blinks, grooms, stretches, plays with a bouncing yarn ball, curls up to sleep (`Zzz`) when idle, and hops into a **Cardboard Box** (`BoxSit` / `BoxSleep`).
- **System-Reactive Animations:**
  - **Heavy Network Traffic (`≥ 500 KB/s`):** Breaks into `Zoomies` with dust puffs.
  - **High Load (`CPU ≥ 80%` or `RAM ≥ 85%`):** Perks up into `Alert` mode (`!` badge); at **`CPU ≥ 95%`**, puffs its tail with a panic jitter and sweat drop.
- **Interactive:** Left-click the cat to pet it (`♥`), or **double-click** it to summon or put away its cardboard box. Can be turned on/off anytime via **Right-Click → Companion Mode**.

### Click-to-Expand Network & System Stats Popup
Left-click the metrics bar to open the live dashboard popup:
- **60-Second Speed Sparkline:** Real-time download/upload graph with auto-scaling peak speed.
- **Bandwidth Usage Totals:** Session, Today, 7-Day rolling total, and Monthly total (with optional `monthly_cap_gb` budget alert).
- **Live Diagnostics:** Latency ping (`ping_target`, default `1.1.1.1`), active Wi-Fi SSID & signal strength (`%`), and Public IPv4 address.
- **Adapter Switcher & Tools:** Cycle between `Auto (All Active)` and individual network adapters with local IPv4 display, plus one-click **Open Task Manager**.

### Themes & Customization
- **4 Built-In Themes:** `Pitch Carbon`, `Midnight Nord`, `Pure Light`, and `Auto (Windows)`.
- **Custom Hex Colors:** Override `color_bg`, `color_down`, `color_up`, `color_text`, `color_muted`, `color_cpu`, and `color_ram` in `config.ini`.
- **Flexible Controls:** Adjustable opacity (`50%–100%`), refresh interval (`0.5s`, `1.0s`, `2.0s`), lock position, click-through mode, Start with Windows, and built-in GitHub release update checker.

---

## Installation (Windows 10 & Windows 11)

### PowerShell One-Liner (Instant)
```powershell
irm https://raw.githubusercontent.com/sh00von/netbar/main/install.ps1 | iex
```

### Scoop
```powershell
scoop bucket add netbar https://github.com/sh00von/netbar
scoop install netbar
```

### Direct Download (Installer or Portable)
Download the latest release from [**GitHub Releases**](https://github.com/sh00von/netbar/releases/latest):
- **`netbar-x86_64.msi`** — Native per-user Windows MSI installer (no UAC admin prompt, auto-starts with Windows)
- **`netbar-setup-x86_64.exe`** — Standard Windows setup wizard
- **`netbar-x86_64-portable.exe`** — Single portable `.exe`, zero installation

### Build from Source (Rust)
```powershell
git clone https://github.com/sh00von/netbar.git
cd netbar
cargo build --release
.\target\release\netbar.exe
```

---

## Installation (Linux — X11 / XWayland)

### `.deb` Package (Ubuntu, Debian, Mint, Pop!_OS)
Download `netbar-x86_64.deb` from [**GitHub Releases**](https://github.com/sh00von/netbar/releases/latest):
```bash
sudo dpkg -i netbar-x86_64.deb
```

### AppImage (Portable — Any Distro)
Download `netbar-x86_64.AppImage` from [**GitHub Releases**](https://github.com/sh00von/netbar/releases/latest):
```bash
chmod +x netbar-x86_64.AppImage
./netbar-x86_64.AppImage
```

### Build from Source (Linux)
```bash
git clone https://github.com/sh00von/netbar.git
cd netbar
cargo build --release
./target/release/netbar
```

---

## Controls & Mouse Actions

| Action | Target | Result |
| :--- | :--- | :--- |
| **Left-click** | Metrics bar | Toggle live stats popup (sparkline, usage totals, ping, Wi-Fi, adapter switcher) |
| **Left-click** | Cat companion | Pet the cat (`♥` happy hop, wakes from sleep) |
| **Double-click** | Cat companion | Summon or put away the **Cardboard Box** |
| **Left-click + drag** | Cat or bar | Move NetBar anywhere (snaps cleanly to monitor edges) |
| **Right-click** | Bar or tray icon | Open settings menu (Companion Mode, Taskbar Overlay, Theme, Opacity, Refresh Rate, Config, Updates) |

---

## Configuration (`config.ini`)

Open `%APPDATA%\NetBar\config.ini` (Windows) or `~/.config/netbar/config.ini` (Linux) via **Right-Click → Config → Open config.ini**, edit values, and click **Config → Reload Config** to apply immediately:

| Key | Default | Description |
| :--- | :--- | :--- |
| `companion_mode` | `true` | Enable/disable the interactive cat companion above the bar |
| `dock_in_taskbar` | `false` | Overlay NetBar on the Windows taskbar next to the system tray |
| `always_on_top` | `true` | Keep NetBar above normal and taskbar windows |
| `use_bits` | `false` | Display speed in `Mbps` (bits/s) instead of `MB/s` (bytes/s) |
| `theme` | `1` | `0` = Auto (Windows), `1` = Pitch Carbon, `2` = Midnight Nord, `3` = Pure Light |
| `opacity` | `242` | Window opacity (`80`–`255`) |
| `refresh_ms` | `1000` | Metric polling interval in milliseconds (`250`–`5000`) |
| `click_through` | `false` | Pass all mouse events through the widget |
| `locked` | `false` | Lock widget position to prevent accidental dragging |
| `rounded_corners` | `false` | Enable rounded widget corners |
| `show_border` | `false` | Draw a subtle 1px border around the metrics bar |
| `ping_target` | `1.1.1.1` | IPv4 host used for live ping latency in the stats popup |
| `monthly_cap_gb` | `0` | Optional monthly data cap in GB (`0` disables cap warning) |
| `color_bg`, `color_down`, `color_up`, ... | *(blank)* | Optional `#RRGGBB` hex color overrides |

---

## FAQ

<details>
<summary><strong>Does NetBar work on Windows 11 without third-party taskbar mods?</strong></summary>
Yes. When <strong>Overlay on Taskbar</strong> is enabled, NetBar floats cleanly over the Windows 11 taskbar without needing ExplorerPatcher, StartAllBack, or deskband registry hacks.
</details>

<details>
<summary><strong>Can I use NetBar without the cat companion?</strong></summary>
Yes. Right-click NetBar (or its system tray icon) and uncheck <strong>Companion Mode</strong>—the window shrinks back to the compact <code>168 × 38 px</code> bar and stops the animation timer completely.
</details>

<details>
<summary><strong>Does the cat companion block clicks on windows behind it?</strong></summary>
No. Empty transparent pixels around the cat use per-pixel alpha (<code>AC_SRC_ALPHA</code>) and pass clicks directly through to whatever window is behind NetBar.
</details>

---

## Author

**Md. Minaruzzaman Shovon**  
[shovon.bd](https://shovon.bd) · [minar.svn@gmail.com](mailto:minar.svn@gmail.com) · [@sh00von](https://github.com/sh00von)

## License

[MIT](LICENSE) © Md. Minaruzzaman Shovon
