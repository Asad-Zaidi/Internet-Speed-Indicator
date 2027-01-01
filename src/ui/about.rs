use crate::config::AppConfig;
use crate::system::open_external_target;
use crate::ui::UiApp;
use egui::{Color32, CursorIcon, RichText, Rounding, Stroke, Ui, Vec2};

const APP_NAME: &str = "Internet Speed Indicator";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_DATE: &str = env!("APP_BUILD_DATE");
const BUILD_NUMBER: &str = env!("APP_BUILD_NUMBER");
const BUILD_PROFILE: &str = env!("APP_BUILD_PROFILE");
const TARGET_ARCH: &str = env!("APP_TARGET_ARCH");
const GIT_HASH: &str = env!("APP_GIT_HASH");
const RUSTC_VERSION: &str = env!("APP_RUSTC_VERSION");
const LICENSE_TEXT: &str = include_str!("../../LICENSE");

const DEVELOPER_LINE: &str = "Asad, Full-Stack Web Developer";
const CONTACT_EMAIL: &str = "syedasad2080@gmail.com";
const GITHUB_LABEL: &str = "github.com/Asad-Zaidi";
const GITHUB_URL: &str = "https://github.com/Asad-Zaidi";
const COPYRIGHT_LINE: &str = "© 2027 Asad. All rights reserved.";

const LIBRARIES: &[(&str, &str)] = &[
    ("windows (0.58)", "Native Win32, IP Helper, WLAN, Direct2D & DirectWrite APIs"),
    ("eframe / egui / egui_plot (0.29)", "Native UI framework, live charts & analog gauge"),
    ("wgpu (22.1)", "DirectX 12 / Vulkan GPU & WARP software rendering"),
    ("tray-icon (0.19)", "Windows system tray icon & context menu"),
    ("rusqlite (0.32)", "Bundled SQLite storage engine (WAL mode)"),
    ("serde / serde_json / toml", "Configuration & data serialization"),
    ("chrono (0.4)", "Local calendar dates, timestamps & rollover"),
    ("directories (5.0)", "Windows AppData directory discovery"),
    ("rfd (0.15)", "Native CSV export save dialog"),
    ("ureq (2.10)", "Pure-Rust HTTPS client for on-demand Speed Test"),
];

pub fn parse_license_name(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

pub fn release_channel_from_version(version: &str) -> &'static str {
    let lower = version.to_ascii_lowercase();
    if lower.contains("-dev") || lower.contains("-alpha") {
        "Development"
    } else if lower.contains("-beta") || lower.contains("-rc") {
        "Beta"
    } else {
        "Stable"
    }
}

pub fn build_bug_report_info(win_version: &str) -> String {
    let mut lines = vec![
        format!("App: {APP_NAME}"),
        format!("Version: {APP_VERSION}"),
        format!("Release Channel: {}", release_channel_from_version(APP_VERSION)),
        format!("Build Configuration: {BUILD_PROFILE}"),
        format!("Target Architecture: {TARGET_ARCH}"),
        format!("Build Date: {BUILD_DATE}"),
    ];
    if !BUILD_NUMBER.is_empty() {
        lines.push(format!("Build Number: {BUILD_NUMBER}"));
    }
    if !GIT_HASH.is_empty() {
        lines.push(format!("Git Commit: {GIT_HASH}"));
    }
    if !RUSTC_VERSION.is_empty() {
        lines.push(format!("Rust Compiler: {RUSTC_VERSION}"));
    }
    lines.push(format!("OS: {win_version}"));
    lines.join("\n")
}

struct AboutPalette {
    card_bg: Color32,
    border: Color32,
    text_primary: Color32,
    text_muted: Color32,
    accent: Color32,
    accent_green: Color32,
    accent_purple: Color32,
}

impl AboutPalette {
    fn from_ui(ui: &Ui) -> Self {
        if ui.visuals().dark_mode {
            Self {
                card_bg: Color32::from_rgb(28, 32, 42),
                border: Color32::from_rgb(48, 56, 72),
                text_primary: Color32::WHITE,
                text_muted: Color32::from_rgb(156, 163, 175),
                accent: Color32::from_rgb(56, 189, 248),
                accent_green: Color32::from_rgb(74, 222, 128),
                accent_purple: Color32::from_rgb(167, 139, 250),
            }
        } else {
            Self {
                card_bg: Color32::from_rgb(246, 248, 252),
                border: Color32::from_rgb(203, 213, 225),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_muted: Color32::from_rgb(100, 116, 139),
                accent: Color32::from_rgb(2, 132, 199),
                accent_green: Color32::from_rgb(22, 163, 74),
                accent_purple: Color32::from_rgb(124, 58, 237),
            }
        }
    }

    fn card(&self) -> egui::Frame {
        egui::Frame::none()
            .fill(self.card_bg)
            .stroke(Stroke::new(1.0_f32, self.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::same(14.0))
    }
}

fn kv_row(ui: &mut Ui, pal: &AboutPalette, label: &str, value: &str) {
    ui.label(RichText::new(label).color(pal.text_muted));
    ui.label(RichText::new(value).color(pal.text_primary).strong());
    ui.end_row();
}

fn pill(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 95),
        ))
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(color));
        });
}

fn link_label(ui: &mut Ui, text: &str, color: Color32) -> bool {
    ui.add(
        egui::Label::new(RichText::new(text).color(color).underline().strong())
            .sense(egui::Sense::click()),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}

pub fn render_about(app: &mut UiApp, ui: &mut Ui) {
    let pal = AboutPalette::from_ui(ui);
    let channel = release_channel_from_version(APP_VERSION);
    let channel_color = match channel {
        "Stable" => pal.accent_green,
        "Beta" => Color32::from_rgb(250, 204, 21),
        _ => Color32::from_rgb(251, 146, 60),
    };
    let license_name = parse_license_name(LICENSE_TEXT);

    // 1. Hero / Overview Card
    pal.card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            if let Some(tex) = &app.app_logo_tex {
                ui.add(egui::Image::new((tex.id(), Vec2::splat(52.0))));
                ui.add_space(10.0);
            }
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(APP_NAME)
                            .size(20.0)
                            .strong()
                            .color(pal.text_primary),
                    );
                    pill(ui, &format!("v{APP_VERSION}"), pal.accent);
                    pill(ui, channel, channel_color);
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Real-time upload and download speed monitoring for Windows, with a taskbar overlay and usage history.",
                    )
                    .color(pal.text_muted),
                );
            });
        });

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open data folder").clicked() {
                let dir = AppConfig::data_dir();
                if let Err(e) = open_external_target(&dir.to_string_lossy()) {
                    app.set_status(e);
                }
            }
            if ui.button("Copy app info").clicked() {
                let info = build_bug_report_info(&app.windows_version);
                ui.output_mut(|o| o.copied_text = info);
                app.set_status("Copied application and Windows version info to clipboard.");
            }
        });
    });

    ui.add_space(10.0);

    // 2. Two-column responsive row: Application Information | Developer & License
    let wide = ui.available_width() >= 640.0;
    let mut pending_status: Option<String> = None;

    let draw_app_info = |ui: &mut Ui| {
        pal.card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if wide {
                ui.set_min_height(175.0);
            }
            ui.label(
                RichText::new("Application Information")
                    .strong()
                    .color(pal.accent),
            );
            ui.add_space(6.0);
            egui::Grid::new("about_app_info_grid")
                .num_columns(2)
                .spacing([18.0, 5.0])
                .striped(true)
                .show(ui, |ui| {
                    kv_row(ui, &pal, "Application Version", APP_VERSION);
                    if !BUILD_NUMBER.is_empty() {
                        kv_row(ui, &pal, "Build Number", BUILD_NUMBER);
                    }
                    kv_row(ui, &pal, "Build Date", BUILD_DATE);
                    kv_row(ui, &pal, "Release Channel", channel);
                    if !GIT_HASH.is_empty() {
                        kv_row(ui, &pal, "Git Commit", GIT_HASH);
                    }
                    kv_row(ui, &pal, "Build Configuration", BUILD_PROFILE);
                    kv_row(ui, &pal, "Target Architecture", TARGET_ARCH);
                    if !RUSTC_VERSION.is_empty() {
                        kv_row(ui, &pal, "Rust Compiler", RUSTC_VERSION);
                    }
                    kv_row(ui, &pal, "Windows Version", &app.windows_version);
                });
        });
    };

    let draw_dev_info = |ui: &mut Ui, pending_status: &mut Option<String>| {
        pal.card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if wide {
                ui.set_min_height(175.0);
            }
            ui.label(
                RichText::new("Developer & License")
                    .strong()
                    .color(pal.accent_purple),
            );
            ui.add_space(6.0);
            egui::Grid::new("about_dev_grid")
                .num_columns(2)
                .spacing([18.0, 5.0])
                .striped(true)
                .show(ui, |ui| {
                    kv_row(ui, &pal, "Developer", DEVELOPER_LINE);

                    ui.label(RichText::new("Contact Email").color(pal.text_muted));
                    if link_label(ui, CONTACT_EMAIL, pal.accent) {
                        if let Err(e) = open_external_target(&format!("mailto:{CONTACT_EMAIL}")) {
                            *pending_status = Some(e);
                        }
                    }
                    ui.end_row();

                    ui.label(RichText::new("GitHub").color(pal.text_muted));
                    if link_label(ui, GITHUB_LABEL, pal.accent) {
                        if let Err(e) = open_external_target(GITHUB_URL) {
                            *pending_status = Some(e);
                        }
                    }
                    ui.end_row();

                    if let Some(lic) = license_name {
                        kv_row(ui, &pal, "License", lic);
                    }

                    kv_row(ui, &pal, "Copyright", COPYRIGHT_LINE);
                });

            ui.add_space(6.0);
            ui.collapsing("View full license", |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("about_license_scroll")
                    .max_height(150.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(LICENSE_TEXT.trim())
                                .small()
                                .monospace()
                                .color(pal.text_muted),
                        );
                    });
            });
        });
    };

    if wide {
        ui.columns(2, |cols| {
            draw_app_info(&mut cols[0]);
            draw_dev_info(&mut cols[1], &mut pending_status);
        });
    } else {
        draw_app_info(ui);
        ui.add_space(10.0);
        draw_dev_info(ui, &mut pending_status);
    }

    ui.add_space(10.0);

    // 3. Built With Card
    pal.card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new("Built With").strong().color(pal.accent_green));
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Written in Rust using native Windows APIs and the following libraries from Cargo.toml:",
            )
            .small()
            .color(pal.text_muted),
        );
        ui.add_space(6.0);
        egui::Grid::new("about_libs_grid")
            .num_columns(2)
            .spacing([18.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for &(name, purpose) in LIBRARIES {
                    ui.label(RichText::new(name).monospace().strong().color(pal.text_primary));
                    ui.label(RichText::new(purpose).color(pal.text_muted));
                    ui.end_row();
                }
            });
    });

    ui.add_space(10.0);

    // 4. Privacy & Data Storage Card
    let db_path = AppConfig::db_path();
    let cfg_path = AppConfig::config_path();
    pal.card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new("Privacy & Data Storage")
                .strong()
                .color(Color32::from_rgb(250, 204, 21)),
        );
        ui.add_space(6.0);

        egui::Grid::new("about_paths_grid")
            .num_columns(2)
            .spacing([16.0, 5.0])
            .striped(true)
            .show(ui, |ui| {
                let db_str = db_path.to_string_lossy().to_string();
                ui.label(RichText::new("Usage Database").color(pal.text_muted));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&db_str).monospace().color(pal.text_primary));
                    if ui.small_button("Copy").clicked() {
                        ui.output_mut(|o| o.copied_text = db_str);
                        pending_status = Some("Copied database path to clipboard.".to_string());
                    }
                });
                ui.end_row();

                let cfg_str = cfg_path.to_string_lossy().to_string();
                ui.label(RichText::new("Settings File").color(pal.text_muted));
                ui.label(RichText::new(&cfg_str).monospace().color(pal.text_primary));
                ui.end_row();
            });

        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "All network speed monitoring, adapter/Wi-Fi diagnostics, and data usage tracking run locally on this PC and are stored only in the SQLite database above. The application collects no telemetry or analytics and never sends your usage data over the network.",
            )
            .color(pal.text_muted),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "The only outbound network requests occur when you manually run a test or refresh servers in the Speed Test tab (connecting to speed.cloudflare.com or the librespeed.org server list solely to measure throughput and latency).",
            )
            .color(pal.text_muted),
        );
    });

    if let Some(msg) = pending_status {
        app.set_status(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_license_name() {
        assert_eq!(parse_license_name(LICENSE_TEXT), Some("MIT License"));
        assert_eq!(parse_license_name("\n  \nApache-2.0\nBody"), Some("Apache-2.0"));
        assert_eq!(parse_license_name("   "), None);
    }

    #[test]
    fn test_release_channel_from_version() {
        assert_eq!(release_channel_from_version("1.0.0"), "Stable");
        assert_eq!(release_channel_from_version("1.1.0-beta.1"), "Beta");
        assert_eq!(release_channel_from_version("1.1.0-rc.2"), "Beta");
        assert_eq!(release_channel_from_version("1.2.0-dev"), "Development");
        assert_eq!(release_channel_from_version("1.2.0-alpha.1"), "Development");
    }

    #[test]
    fn test_build_bug_report_info_contains_cargo_version_and_os() {
        let info = build_bug_report_info("Windows 11 Pro 24H2 (Build 26100.1)");
        assert!(info.contains(env!("CARGO_PKG_VERSION")));
        assert!(info.contains("Windows 11 Pro 24H2 (Build 26100.1)"));
        assert!(info.contains("Target Architecture:"));
    }
}
