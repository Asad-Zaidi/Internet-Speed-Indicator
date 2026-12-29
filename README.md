# Internet Speed Indicator

<div align="center">

**A lightweight, native Windows monitor for real-time network speed, data usage, Wi-Fi diagnostics, and internet performance.**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D4)
![Language](https://img.shields.io/badge/Built%20with-Rust-orange)
![Version](https://img.shields.io/badge/Version-1.0.0-4F46E5)

</div>

Internet Speed Indicator is a compact Windows application that keeps live upload and download activity visible on the taskbar while providing a more detailed dashboard when needed. It is built with Rust and native Windows APIs, with no Explorer injection or unsupported taskbar DLL replacement.

<p align="center">
  <img src="Screenshots/Dashboard.png" alt="Internet Speed Indicator dashboard" width="900">
</p>

---

## Why Internet Speed Indicator

- Always-visible live upload and download speeds
- Accurate Windows network adapter monitoring
- Detailed data usage history stored locally
- Wi-Fi network discovery and adapter diagnostics
- Real internet speed testing
- Extensive taskbar appearance and behavior controls
- A native Windows installer and optional startup integration
- Lightweight, on-demand dashboard windows

---

## Key Features

### Live Taskbar Indicator

The floating indicator displays upload and download speeds in a compact two-line layout directly above the Windows taskbar.

- Live upload and download activity
- Automatic B/s, KB/s, MB/s, GB/s or bit-based units
- Fixed unit modes, custom decimal precision, and selectable arrow styles
- Draggable positioning
- Optional position locking
- Always-on-top behavior
- Left-click to open the dashboard
- Right-click for quick settings and system actions
- System tray access for monitoring controls

<p align="center">
  <img src="Screenshots/Taskbar%20indicator.png" alt="Customizable taskbar speed indicator" width="900">
</p>

---

### Real-Time Network Dashboard

The Dashboard brings live network activity and connection information together in one responsive window.

- Upload and download speed cards
- Today's upload and download totals
- Usage totals for today, the last seven days, the current month, and the current year
- Live upload/download graph
- Hourly usage chart
- Connected Wi-Fi details
- Wi-Fi generation, frequency, channel, and signal information
- A complete list of detected network adapters
- Physical, virtual, Ethernet, Wi-Fi, and disconnected adapter states

<p align="center">
  <img src="Screenshots/Dashboard.png" alt="Real-time network dashboard" width="900">
</p>

---

### Data Usage Tracking

Network usage is recorded in a local SQLite database with batched writes and WAL mode.

- Today, 7-day, monthly, yearly, and all-time totals
- Separate upload and download statistics
- Hourly usage breakdown
- Historical daily records
- Monthly chart views
- Automatic daily rollover at midnight
- One-click CSV export
- Automatic adapter-change handling

The application stores usage locally on the PC. It does not require a cloud account or external data subscription.

---

### Internet Speed Test

The Speed Test tab runs a real internet performance test using public Cloudflare or LibreSpeed infrastructure.

- Download and upload testing
- Ping and jitter measurement
- Packet-loss reporting
- Animated speed gauge
- Automatic server selection
- Manual server selection
- Cancel and rerun controls
- Saved test history in SQLite
- Historical result clearing

---

### Network Diagnostics

The Network tab provides detailed Wi-Fi and adapter visibility.

- Available Wi-Fi network discovery
- 2.4 GHz, 5 GHz, and 6 GHz filtering
- Security filtering
- Search by SSID or BSSID
- Signal-strength sorting
- Alphabetical and channel sorting
- Expandable access-point details
- Saved-network indicators
- Adapter type and category filtering
- MAC address, IPv4, IPv6, gateway, DNS, and link-speed details
- Copyable network information

<p align="center">
  <img src="Screenshots/Network.png" alt="Wi-Fi and network adapter diagnostics" width="900">
</p>

---

### Text and Unit Customization

The Text & Units settings section controls how speed values appear on the taskbar indicator.

- Select any installed Windows font
- Adjustable font size and font weight
- Regular, Medium, and Bold styles
- Automatic bytes or bits
- Fixed KB/s, MB/s, Kbps, and Mbps modes
- 0–2 decimal places
- Classic, triangle, outline, bold, letter, or custom arrows
- Live preview of every change

<p align="center">
  <img src="Screenshots/Text.png" alt="Text and unit settings" width="900">
</p>

---

### Layout and Appearance

The indicator can be adapted to fit the taskbar or a preferred desktop position.

- Width and height controls
- Line spacing
- Horizontal alignment: left, center, or right
- Vertical alignment: top, center, or bottom
- Adjustable corner radius
- Dashboard and Settings application font
- Light, dark, minimal, colorful, or custom appearance themes

---

### Colors and Dynamic Thresholds

Colors can be customized independently for every visual element of the indicator.

- Upload text color
- Download text color
- Upload arrow color
- Download arrow color
- Background color
- Background transparency
- Overall indicator opacity
- Independent upload and download threshold tiers
- Dynamic colors applied to text, arrows, or both
- Resettable threshold presets

<p align="center">
  <img src="Screenshots/Colors.png" alt="Color and dynamic threshold settings" width="900">
</p>

Default dynamic thresholds:

| Tier | Speed Range | Default Role |
|---|---:|---|
| 1 | 0–100 KB/s | Low |
| 2 | 100 KB/s–1 MB/s | Medium |
| 3 | 1–5 MB/s | High |
| 4 | Above 5 MB/s | Very high |

---

### Behavior and Position Controls

The Behavior settings provide direct control over the floating taskbar widget.

- Show or hide the indicator
- Keep the indicator above other windows
- Lock the indicator position
- Restore the indicator to the default taskbar location
- Live preview with live or simulated speeds
- Light or dark preview background

<p align="center">
  <img src="Screenshots/Behavior.png" alt="Taskbar indicator behavior settings" width="900">
</p>

---

### Network and Startup Settings

- Select the network adapter used for monitoring
- Adjust the network polling interval
- Enable or disable Windows startup
- Enable or disable startup from the tray menu
- Review the monitored Wi-Fi or Ethernet connection

The configuration is saved automatically and changes are applied to the live indicator without restarting the application.

---

### System and Tray Integration

- Native system tray icon
- Open Dashboard
- Open Settings
- Lock or unlock indicator position
- Reset indicator position
- Start with Windows
- Exit the application
- Single-instance protection
- Clean shutdown behavior

---

## How It Works

The application combines Windows native APIs and lightweight Rust libraries:

| Component | Purpose |
|---|---|
| Windows IP Helper API | Enumerates adapters and reads 64-bit network counters |
| Native Win32 layered window | Renders the transparent taskbar indicator |
| GDI+/Direct2D rendering | Draws the indicator text and symbols |
| egui/eframe | Provides the Dashboard and Settings windows |
| SQLite | Stores data usage and speed test history |
| tray-icon | Provides Windows system tray integration |
| Windows Registry | Saves the optional Start with Windows setting |

The taskbar indicator is an independent, borderless top-level window positioned over the taskbar area. It does not inject code into Explorer or replace Windows taskbar components.

---

## Installation

### Windows Installer

A ready-to-install package is included:

```text
dist\InternetSpeedIndicator-Setup-1.0.0.exe
```

Run the installer and choose the optional desktop icon and startup tasks during setup.

### Build from Source

#### Prerequisites

- Windows 10 or Windows 11
- Rust 1.78 or newer
- One of the following toolchains:
  - Visual Studio Build Tools with C++ and the MSVC x86-64 toolchain
  - MinGW-w64 with the GNU x86-64 toolchain

#### Release Build

From the project root:

```powershell
cargo build --release
```

For the GNU toolchain:

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release
```

The executable is created at:

```text
target\release\internet-speed-indicator.exe
```

#### Build the Installer

Install Inno Setup 6, then run:

```powershell
powershell -ExecutionPolicy Bypass -File .\installer\build-installer.ps1
```

To rebuild the executable and then compile the installer:

```powershell
powershell -ExecutionPolicy Bypass -File .\installer\build-installer.ps1 -Rebuild
```

---

## Running the Application

Start the executable directly or use the Windows installer:

```powershell
.\target\release\internet-speed-indicator.exe
```

On launch:

1. The live taskbar indicator appears.
2. Left-click the indicator to open the Dashboard.
3. Right-click the indicator or system tray icon for settings and actions.
4. Use the Settings window to customize text, layout, colors, behavior, network, and startup options.

---

## Data and Configuration

The application stores configuration and data under the Windows roaming application-data directory:

| Item | Location |
|---|---|
| Configuration | `%APPDATA%\NetSpeedMonitor\NetSpeedMonitor\config\config.toml` |
| SQLite usage database | `%APPDATA%\NetSpeedMonitor\NetSpeedMonitor\config\usage.db` |

The installer also provides an uninstall prompt for optionally removing saved settings and usage history.

---

## Project Structure

```text
Internet Speed Indicator/
├── Cargo.toml
├── README.md
├── Screenshots/
│   ├── Dashboard.png
│   ├── Network.png
│   ├── Text.png
│   ├── Colors.png
│   ├── Behavior.png
│   └── Taskbar indicator.png
├── dist/
│   └── InternetSpeedIndicator-Setup-1.0.0.exe
├── installer/
│   ├── InternetSpeedIndicator.iss
│   └── build-installer.ps1
└── src/
    ├── main.rs
    ├── system.rs
    ├── system_info.rs
    ├── config/
    ├── network/
    ├── storage/
    ├── tray/
    └── ui/
        ├── dashboard.rs
        ├── speed_test.rs
        ├── network_section.rs
        ├── settings.rs
        ├── overlay.rs
        └── about_system.rs
```

---

## Development

Run tests:

```powershell
cargo test
```

Format source code:

```powershell
cargo fmt
```

Check for lint issues:

```powershell
cargo clippy
```

---

## Privacy

- Network usage and speed test history are stored locally in SQLite.
- Configuration is stored locally in TOML.
- No account is required.
- No cloud synchronization is built into the application.
- Internet speed tests communicate with selected public test infrastructure.
