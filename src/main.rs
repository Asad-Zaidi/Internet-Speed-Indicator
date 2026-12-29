#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_icon;
mod config;
mod network;
mod storage;
mod system;
mod system_info;
mod tray;
mod ui;

use crate::system::{
    acquire_single_instance, enable_dpi_awareness, enable_system_menu_theme, log_error,
    log_error_and_notify,
};
use crate::ui::UiRendererMode;

fn main() {
    // Enable Per-Monitor DPI Awareness v2 dynamically (safe on all Windows 10/11 builds).
    enable_dpi_awareness();
    // Make Win32 tray & overlay context menus follow Windows system Light/Dark mode.
    enable_system_menu_theme();

    let args: Vec<String> = std::env::args().collect();

    // On-demand Dashboard / Settings UI mode (spawned when user clicks overlay or tray)
    if let Some(pos) = args.iter().position(|a| a == "--ui") {
        let tab = args.get(pos + 1).map(String::as_str).unwrap_or("dashboard");
        let mode = if args.iter().any(|a| a == "--warp") {
            UiRendererMode::WgpuWarp
        } else if args.iter().any(|a| a == "--glow") {
            UiRendererMode::Glow
        } else {
            UiRendererMode::WgpuAuto
        };

        let ui_guard = match acquire_single_instance("Local\\NetSpeedMonitor_UI_Instance") {
            Some(h) => h,
            None => return,
        };

        if let Err(e) = ui::run_ui_window(tab, mode) {
            log_error("Internet Speed Indicator — Renderer Fallback", &e);

            let next_flag = match mode {
                UiRendererMode::WgpuAuto => Some("--warp"),
                UiRendererMode::WgpuWarp => Some("--glow"),
                UiRendererMode::Glow => None,
            };

            if let Some(flag) = next_flag {
                // Release single-instance mutex and retry in a fresh EventLoop with fallback renderer
                unsafe {
                    let _ = windows::Win32::Foundation::CloseHandle(ui_guard);
                }
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe)
                        .args(["--ui", tab, flag])
                        .spawn();
                    return;
                }
            }
            log_error_and_notify("Internet Speed Indicator — UI Error", &e);
        }
        return;
    }

    // Default: Lightweight background taskbar overlay + system tray + network monitor daemon
    let _daemon_guard = match acquire_single_instance("Local\\NetSpeedMonitor_Daemon_Instance") {
        Some(h) => h,
        None => {
            // Already running in background: open dashboard for convenience
            system::open_ui_window("dashboard");
            return;
        }
    };

    if let Err(e) = ui::overlay::run_overlay_daemon() {
        log_error_and_notify("Internet Speed Indicator — Startup Error", &e);
    }
}
