# Net Speed Monitor (Rust / Windows)

A lightweight, native Windows network speed and data usage monitor written in Rust.

## Features

- **Compact Two-Line Taskbar Indicator**
  ```text
  ↑ 1.2 KB/s
  ↓ 0.7 KB/s
  ```
  - Always-visible borderless layered Win32 overlay (`UpdateLayeredWindow` + GDI+ per-pixel alpha) positioned on the Windows taskbar.
  - Drag to reposition anywhere on screen, right-click for quick actions, or left-click to open the Dashboard.
  - Zero Windows Explorer injection or undocumented taskbar hacks.
- **Full Appearance Customization with Live Preview**
  - Any installed Windows font family, custom font size, font weight (Regular, Medium, Bold), line spacing, horizontal & vertical alignment, width, height, and corner radius.
  - Independent colors for upload speed, download speed, upload arrow, download arrow, and background (with full alpha transparency and overall opacity).
  - Arrow styles (`↑/↓`, `▲/▼`, `⇧/⇩`, `⬆/⬇`, `U:/D:`, or custom symbols), unit modes (Auto B/s–GB/s, Auto bps–Gbps, fixed KB/s, MB/s, Kbps, Mbps), and decimal precision.
  - Predefined themes: **Minimal**, **Dark**, **Light**, **Colorful**, and **Custom**.
  - Changes save automatically and update both the Settings preview and the live taskbar overlay immediately.
- **Dynamic Speed-Based Colors**
  - Configurable thresholds and colors evaluated independently for upload and download:
    - `0 – 100 KB/s`: Green
    - `100 KB/s – 1 MB/s`: Yellow
    - `1 – 5 MB/s`: Orange
    - `> 5 MB/s`: Red
- **Accurate Real-Time Windows Network Monitoring**
  - Uses the Windows IP Helper API (`GetIfTable2`) with 64-bit `InOctets`/`OutOctets` counters.
  - Supports Wi-Fi and Ethernet, filters out loopback/tunnel/NDIS filter pseudo-interfaces to prevent double-counting, handles adapter changes and counter resets gracefully, and supports selecting a specific adapter.
- **Persistent SQLite Data Usage Tracking**
  - Tracks today, weekly (7-day), monthly, yearly, and all-time upload/download totals plus hourly breakdowns in a bundled SQLite database (`WAL` mode with batched writes).
  - Automatically rolls over daily totals at midnight.
  - Interactive live speed graph, hourly/daily/monthly bar charts, historical daily table, and one-click CSV export.
- **Background Operation & Windows Startup**
  - System tray icon (`tray-icon`) for quick access to Dashboard, Settings, Lock/Reset Position, Start with Windows, and Exit.
  - On-demand `egui` Dashboard & Settings window — exits cleanly when closed so idle background RAM/CPU stays minimal.
  - Automatic startup via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## Windows 10/11 Taskbar Integration Note

Windows 11 removed legacy COM DeskBand toolbars, and injecting DLLs into `explorer.exe` is unstable across Windows updates. Net Speed Monitor instead uses a native, borderless, per-pixel-transparent Win32 layered window (`WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`) positioned over the left side of the Windows taskbar (`Shell_TrayWnd`), keeping it lightweight, reliable, and safe.

## Project Structure

```text
├── Cargo.toml
├── src/
│   ├── main.rs              # Entry point (daemon mode & --ui on-demand window mode)
│   ├── system.rs            # Windows startup registry, fonts, single-instance, IPC
│   ├── config/
│   │   └── mod.rs           # TOML config, themes, speed/byte formatters
│   ├── network/
│   │   ├── mod.rs
│   │   ├── adapter.rs       # Windows GetIfTable2 interface enumeration
│   │   └── monitor.rs       # Per-adapter delta calculation & reset handling
│   ├── storage/
│   │   ├── mod.rs
│   │   └── database.rs      # Bundled SQLite persistence, queries, CSV export
│   ├── tray/
│   │   └── mod.rs           # System tray icon & context menu
│   └── ui/
│       ├── mod.rs           # On-demand egui window host
│       ├── overlay.rs       # Native Win32 + GDI+ layered taskbar indicator
│       ├── dashboard.rs     # Live graphs, usage summaries, history & CSV export
│       └── settings.rs      # Live preview, themes, typography, colors, thresholds
└── README.md
```

## Build & Installation

### Prerequisites

- Rust 1.78+ (`rustup`)
- Either:
  - Visual Studio Build Tools with C++ (`x86_64-pc-windows-msvc`), **or**
  - MinGW-w64 (`x86_64-pc-windows-gnu`)

### Build Release Executable

With MSVC toolchain:
```powershell
cargo build --release
```

With MinGW-w64 GNU toolchain:
```powershell
cargo +stable-x86_64-pc-windows-gnu build --release
```

The standalone Windows executable will be created at:
```text
target\release\net-speed-monitor.exe
```

### Run

Double-click `net-speed-monitor.exe` (or run it from PowerShell).
- The two-line speed indicator appears immediately on the taskbar.
- **Left-click** the indicator to open the Dashboard.
- **Drag** the indicator to reposition it anywhere on screen.
- **Right-click** the indicator or the system tray icon for Settings, Lock Position, Reset Position, Start with Windows, or Exit.

### Data & Configuration Locations

- Configuration: `%APPDATA%\NetSpeedMonitor\NetSpeedMonitor\config\config.toml`
- SQLite Database: `%APPDATA%\NetSpeedMonitor\NetSpeedMonitor\config\usage.db`

## Running Tests

```powershell
cargo test
```
