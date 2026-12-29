use crate::config::{format_bytes, format_speed};
use crate::network::diagnostics::{
    AdapterCategory, AvailableAccessPoint, ConnectionType, DetailedAdapterInfo,
    NetworkDiagnosticsSnapshot, WifiBand, WlanHardwareStatus,
};
use crate::ui::{icons, UiApp};
use egui::{Color32, RichText, Rounding, Sense, Stroke, Ui};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandFilter {
    All,
    Band24,
    Band5,
    Band6,
}

impl BandFilter {
    pub fn label(self) -> &'static str {
        match self {
            BandFilter::All => "All Networks",
            BandFilter::Band24 => "2.4 GHz",
            BandFilter::Band5 => "5 GHz",
            BandFilter::Band6 => "6 GHz",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityFilter {
    All,
    Wpa3,
    Wpa2,
    Wpa,
    Wep,
    Open,
}

impl SecurityFilter {
    pub const ALL: [SecurityFilter; 6] = [
        SecurityFilter::All,
        SecurityFilter::Wpa3,
        SecurityFilter::Wpa2,
        SecurityFilter::Wpa,
        SecurityFilter::Wep,
        SecurityFilter::Open,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SecurityFilter::All => "All Security",
            SecurityFilter::Wpa3 => "WPA3",
            SecurityFilter::Wpa2 => "WPA2",
            SecurityFilter::Wpa => "WPA",
            SecurityFilter::Wep => "WEP",
            SecurityFilter::Open => "Open",
        }
    }

    fn matches(self, sec: &str) -> bool {
        let s = sec.to_ascii_lowercase();
        match self {
            SecurityFilter::All => true,
            SecurityFilter::Wpa3 => s.contains("wpa3"),
            SecurityFilter::Wpa2 => s.contains("wpa2"),
            SecurityFilter::Wpa => s.contains("wpa-") && !s.contains("wpa2") && !s.contains("wpa3"),
            SecurityFilter::Wep => s.contains("wep"),
            SecurityFilter::Open => s == "open" || s.contains("unsecured"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiSortMode {
    SignalDesc,
    NameAsc,
    ChannelAsc,
}

impl WifiSortMode {
    pub const ALL: [WifiSortMode; 3] = [
        WifiSortMode::SignalDesc,
        WifiSortMode::NameAsc,
        WifiSortMode::ChannelAsc,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WifiSortMode::SignalDesc => "Sort: Signal Strength",
            WifiSortMode::NameAsc => "Sort: Alphabetical",
            WifiSortMode::ChannelAsc => "Sort: Channel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterFilterMode {
    All,
    PhysicalOnly,
    VirtualOnly,
}

pub struct NetworkSectionState {
    pub showing_connected_details: bool,
    pub band_filter: BandFilter,
    pub security_filter: SecurityFilter,
    pub sort_mode: WifiSortMode,
    pub search_query: String,
    pub expanded_bssids: HashSet<String>,
    pub adapter_filter: AdapterFilterMode,
    pub selected_adapter_id: Option<String>,
}

impl Default for NetworkSectionState {
    fn default() -> Self {
        Self {
            showing_connected_details: false,
            band_filter: BandFilter::All,
            security_filter: SecurityFilter::All,
            sort_mode: WifiSortMode::SignalDesc,
            search_query: String::new(),
            expanded_bssids: HashSet::new(),
            adapter_filter: AdapterFilterMode::All,
            selected_adapter_id: None,
        }
    }
}

struct Palette {
    card_bg: Color32,
    subcard_bg: Color32,
    border: Color32,
    text_primary: Color32,
    text_muted: Color32,
}

impl Palette {
    fn from_ui(ui: &Ui) -> Self {
        if ui.visuals().dark_mode {
            Self {
                card_bg: Color32::from_rgb(28, 32, 42),
                subcard_bg: Color32::from_rgb(22, 25, 34),
                border: Color32::from_rgb(48, 56, 72),
                text_primary: Color32::WHITE,
                text_muted: Color32::from_rgb(156, 163, 175),
            }
        } else {
            Self {
                card_bg: Color32::from_rgb(246, 248, 252),
                subcard_bg: Color32::from_rgb(236, 240, 246),
                border: Color32::from_rgb(203, 213, 225),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_muted: Color32::from_rgb(100, 116, 139),
            }
        }
    }

    fn card_frame(&self) -> egui::Frame {
        egui::Frame::none()
            .fill(self.card_bg)
            .stroke(Stroke::new(1.0_f32, self.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::same(12.0))
    }

    fn subcard_frame(&self) -> egui::Frame {
        egui::Frame::none()
            .fill(self.subcard_bg)
            .stroke(Stroke::new(1.0_f32, self.border))
            .rounding(Rounding::same(6.0))
            .inner_margin(egui::Margin::same(10.0))
    }
}

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 95),
        ))
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(6.0, 1.5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        });
}

fn format_link_speed(bps: u64) -> String {
    let mbps = bps / 1_000_000;
    if mbps >= 1000 {
        format!("{:.1} Gbps", mbps as f64 / 1000.0)
    } else if mbps > 0 {
        format!("{mbps} Mbps")
    } else {
        "Not Available".to_string()
    }
}

fn format_duration(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m {s}s")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

fn kv_row(ui: &mut Ui, pal: &Palette, label: &str, value: &str) {
    ui.label(RichText::new(label).size(12.0).color(pal.text_muted));
    let is_meta = value == "Not Available" || value == "Not Applicable";
    let col = if is_meta {
        pal.text_muted
    } else {
        pal.text_primary
    };
    let rt = if is_meta {
        RichText::new(value).size(12.0).italics().color(col)
    } else {
        RichText::new(value).size(12.0).strong().color(col)
    };
    ui.label(rt);
    ui.end_row();
}

fn band_color(band: WifiBand) -> Color32 {
    match band {
        WifiBand::Band24Ghz => Color32::from_rgb(56, 189, 248),
        WifiBand::Band5Ghz => Color32::from_rgb(167, 139, 250),
        WifiBand::Band6Ghz => Color32::from_rgb(244, 114, 182),
        WifiBand::Unknown => Color32::GRAY,
    }
}

fn security_color(sec: &str) -> Color32 {
    let s = sec.to_ascii_lowercase();
    if s.contains("wpa3") {
        Color32::from_rgb(74, 222, 128)
    } else if s.contains("wpa2") {
        Color32::from_rgb(56, 189, 248)
    } else if s.contains("open") {
        Color32::from_rgb(248, 113, 113)
    } else if s.contains("wep") || s.contains("wpa-") {
        Color32::from_rgb(250, 204, 21)
    } else {
        Color32::GRAY
    }
}

pub fn render_network_section(app: &mut UiApp, ui: &mut Ui) {
    // Trigger an active non-blocking Wi-Fi scan on first open so nearby networks populate automatically
    if app.network_diag.is_none() && !app.network_diag_loading {
        app.trigger_network_diag_scan(true);
    }

    let pal = Palette::from_ui(ui);

    // Top action bar
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Network Diagnostics")
                .size(16.0)
                .strong()
                .color(pal.text_primary),
        );
        if app.network_diag_loading {
            ui.add_space(6.0);
            ui.spinner();
            ui.label(RichText::new("Scanning...").small().color(pal.text_muted));
        } else if let Some(snap) = &app.network_diag {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("Last scan: {}", snap.scanned_at))
                    .small()
                    .color(pal.text_muted),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let can_scan = !app.network_diag_loading && app.can_trigger_active_scan();
            let btn = ui.add_enabled(can_scan, egui::Button::new("Refresh Scan"));
            if btn
                .on_disabled_hover_text(if app.network_diag_loading {
                    "Scan in progress..."
                } else {
                    "Throttled briefly to avoid Windows WLAN scan congestion"
                })
                .clicked()
            {
                app.trigger_network_diag_scan(true);
            }
        });
    });

    ui.add_space(8.0);

    if app.network_diag_loading && app.network_diag.is_none() {
        pal.card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add_space(6.0);
                ui.label("Querying Windows WLAN interfaces, access points, and network adapters...");
            });
        });
        return;
    }

    let Some(snap) = app.network_diag.clone() else {
        return;
    };

    let mut copied_toast: Option<String> = None;

    if app.net_section.showing_connected_details {
        ui.horizontal(|ui| {
            if ui.button("← Back to Network").clicked() {
                app.net_section.showing_connected_details = false;
            }
        });
        ui.add_space(6.0);
        render_connected_network(app, &snap, &pal, ui);
        return;
    }

    // Available Wi-Fi Networks (clicking the Connected Wi-Fi navigates to Connected Network details)
    render_available_wifi(app, &snap, &pal, ui, &mut copied_toast);
    ui.add_space(12.0);

    // Network Adapters
    render_adapters_section(app, &snap, &pal, ui, &mut copied_toast);

    if let Some(msg) = copied_toast {
        app.set_status(msg);
    }
}

fn render_connected_network(
    app: &UiApp,
    snap: &NetworkDiagnosticsSnapshot,
    pal: &Palette,
    ui: &mut Ui,
) {
    let conn = &snap.connected;
    pal.card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());

        // Section Header
        ui.horizontal(|ui| {
            if !conn.is_connected {
                icons::draw_wifi_signal_bars(ui, 22.0, false, 0);
            } else if conn.connection_type == ConnectionType::WiFi {
                let sig = conn.signal_percent.unwrap_or(0);
                icons::draw_wifi_activity_icon(
                    ui,
                    26.0,
                    true,
                    sig,
                    conn.wifi_generation,
                    app.download_bps > 512.0,
                    app.upload_bps > 512.0,
                );
            } else {
                icons::draw_adapter_icon(
                    ui,
                    20.0,
                    crate::network::adapter::AdapterKind::Ethernet,
                    Color32::from_rgb(74, 222, 128),
                );
            }

            ui.add_space(4.0);
            ui.label(
                RichText::new("Connected Network Details")
                    .size(14.5)
                    .strong()
                    .color(Color32::from_rgb(56, 189, 248)),
            );

            let status_col = if conn.is_connected {
                Color32::from_rgb(74, 222, 128)
            } else {
                Color32::from_rgb(248, 113, 113)
            };
            badge(ui, &conn.status_label, status_col);
            if conn.is_connected {
                badge(
                    ui,
                    conn.connection_type.label(),
                    Color32::from_rgb(56, 189, 248),
                );
                if let Some(band) = conn.band {
                    if band != WifiBand::Unknown {
                        badge(ui, band.label(), band_color(band));
                    }
                }
                if let Some(sec) = &conn.security_type {
                    if sec != "Not Available" {
                        badge(ui, sec, security_color(sec));
                    }
                }
            }

            if conn.is_connected && conn.connection_type == ConnectionType::WiFi {
                if let Some(sig) = conn.signal_percent {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (sig_col, _) = icons::signal_color_and_bars(sig);
                        let q_lbl = conn
                            .signal_quality
                            .map(|q| q.label())
                            .unwrap_or("Not Available");
                        ui.label(
                            RichText::new(format!("{sig}% ({q_lbl})"))
                                .strong()
                                .color(sig_col),
                        );
                        icons::draw_wifi_signal_bars(ui, 18.0, true, sig);
                    });
                }
            }
        });

        ui.add_space(6.0);

        if !conn.is_connected {
            ui.label(
                RichText::new("No active Wi-Fi or Ethernet connection detected.")
                    .color(pal.text_muted),
            );
            return;
        }

        // Real-Time Activity Strip (reusing UiApp's existing NetworkMonitor — distinct from Link Speed!)
        let (live_up, live_down) = conn
            .adapter_id
            .as_deref()
            .and_then(|id| app.adapter_speeds.get(id).copied())
            .unwrap_or((app.upload_bps, app.download_bps));

        pal.subcard_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Live Activity:")
                        .small()
                        .strong()
                        .color(pal.text_muted),
                );
                ui.label(
                    RichText::new(format!(
                        "↓ {}",
                        format_speed(
                            live_down,
                            app.config.appearance.speed_unit,
                            app.config.appearance.decimal_places
                        )
                    ))
                    .strong()
                    .color(Color32::from_rgb(74, 222, 128)),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "↑ {}",
                        format_speed(
                            live_up,
                            app.config.appearance.speed_unit,
                            app.config.appearance.decimal_places
                        )
                    ))
                    .strong()
                    .color(Color32::from_rgb(56, 189, 248)),
                );
                ui.add_space(14.0);
                ui.label(
                    RichText::new(format!(
                        "Total Received: {}   |   Total Sent: {}",
                        format_bytes(conn.in_octets),
                        format_bytes(conn.out_octets)
                    ))
                    .small()
                    .color(pal.text_muted),
                );
            });
        });

        ui.add_space(8.0);

        let is_wifi = conn.connection_type == ConnectionType::WiFi;
        let wifi_or_na = |val: Option<String>| -> String {
            if !is_wifi {
                "Not Applicable".to_string()
            } else {
                val.unwrap_or_else(|| "Not Available".to_string())
            }
        };

        // 2-Column Grid: Connection Info | IP Configuration (stacked on narrow windows)
        let draw_conn_left = |ui: &mut Ui| {
            pal.subcard_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("Connection Information")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(56, 189, 248)),
                );
                ui.add_space(4.0);
                egui::Grid::new("conn_net_left_grid")
                    .num_columns(2)
                    .spacing([14.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        kv_row(ui, pal, "Adapter", &conn.adapter_name);
                        if !conn.adapter_description.is_empty() {
                            kv_row(ui, pal, "Hardware", &conn.adapter_description);
                        }
                        kv_row(ui, pal, "Connection Status", &conn.status_label);
                        kv_row(ui, pal, "Connection Type", conn.connection_type.label());
                        kv_row(
                            ui,
                            pal,
                            "SSID",
                            &wifi_or_na(conn.ssid.clone()),
                        );
                        kv_row(
                            ui,
                            pal,
                            "BSSID",
                            &wifi_or_na(conn.bssid.clone()),
                        );
                        let sig_str = if !is_wifi {
                            "Not Applicable".to_string()
                        } else {
                            match (conn.signal_percent, conn.rssi_dbm) {
                                (Some(p), Some(dbm)) => format!("{p}% ({dbm} dBm)"),
                                (Some(p), None) => format!("{p}%"),
                                _ => "Not Available".to_string(),
                            }
                        };
                        kv_row(ui, pal, "Signal Strength", &sig_str);
                        kv_row(
                            ui,
                            pal,
                            "Signal Quality",
                            &wifi_or_na(conn.signal_quality.map(|q| q.label().to_string())),
                        );
                        let link_str = if conn.rx_link_speed_bps > 0 || conn.tx_link_speed_bps > 0 {
                            format!(
                                "↓ {} / ↑ {} (Link)",
                                format_link_speed(conn.rx_link_speed_bps),
                                format_link_speed(conn.tx_link_speed_bps)
                            )
                        } else {
                            "Not Available".to_string()
                        };
                        kv_row(ui, pal, "Current Link Speed", &link_str);
                        kv_row(
                            ui,
                            pal,
                            "Wi-Fi Frequency",
                            &wifi_or_na(conn.frequency_mhz.map(|f| format!("{f} MHz"))),
                        );
                        kv_row(
                            ui,
                            pal,
                            "Wi-Fi Band",
                            &wifi_or_na(conn.band.map(|b| b.label().to_string())),
                        );
                        kv_row(
                            ui,
                            pal,
                            "Channel Number",
                            &wifi_or_na(conn.channel.map(|c| format!("Channel {c}"))),
                        );
                        kv_row(ui, pal, "Radio Type", &wifi_or_na(conn.radio_type.clone()));
                        kv_row(
                            ui,
                            pal,
                            "Channel Width",
                            &wifi_or_na(conn.channel_width_mhz.map(|w| format!("{w} MHz"))),
                        );
                        kv_row(
                            ui,
                            pal,
                            "Active Security / Auth",
                            &wifi_or_na(match (&conn.security_type, &conn.auth_method) {
                                (Some(s), Some(a)) if s != a => Some(format!("{s} ({a})")),
                                (Some(s), _) => Some(s.clone()),
                                _ => None,
                            }),
                        );
                        kv_row(
                            ui,
                            pal,
                            "Encryption Algorithm",
                            &wifi_or_na(conn.encryption_cipher.clone()),
                        );
                    });
            });
        };

        let draw_conn_right = |ui: &mut Ui| {
            pal.subcard_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("IP Configuration")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(74, 222, 128)),
                );
                ui.add_space(4.0);
                egui::Grid::new("conn_net_right_grid")
                    .num_columns(2)
                    .spacing([14.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        let ipv4 = if conn.ipv4_addresses.is_empty() {
                            "Not Available".to_string()
                        } else {
                            conn.ipv4_addresses
                                .iter()
                                .map(|(ip, _, _)| ip.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        kv_row(ui, pal, "IPv4 Address", &ipv4);

                        let mask = if conn.ipv4_addresses.is_empty() {
                            "Not Available".to_string()
                        } else {
                            conn.ipv4_addresses
                                .iter()
                                .map(|(_, m, p)| format!("{m} (/{p})"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        kv_row(ui, pal, "Subnet Mask / Prefix", &mask);

                        let ipv6 = if conn.ipv6_addresses.is_empty() {
                            "Not Available".to_string()
                        } else {
                            conn.ipv6_addresses.first().cloned().unwrap_or_default()
                        };
                        kv_row(ui, pal, "IPv6 Address", &ipv6);

                        let gw = if conn.default_gateways.is_empty() {
                            "Not Available".to_string()
                        } else {
                            conn.default_gateways.join(", ")
                        };
                        kv_row(ui, pal, "Default Gateway", &gw);

                        let dns = if conn.dns_servers.is_empty() {
                            "Not Available".to_string()
                        } else {
                            conn.dns_servers.join(", ")
                        };
                        kv_row(ui, pal, "DNS Servers", &dns);

                        let dhcp = match conn.dhcp_enabled {
                            Some(true) => "Enabled",
                            Some(false) => "Disabled",
                            None => "Not Available",
                        };
                        kv_row(ui, pal, "DHCP", dhcp);
                        kv_row(
                            ui,
                            pal,
                            "DHCP Server",
                            conn.dhcp_server.as_deref().unwrap_or("Not Available"),
                        );
                        kv_row(
                            ui,
                            pal,
                            "MAC Address",
                            conn.mac_address.as_deref().unwrap_or("Not Available"),
                        );
                        let dur_str = app
                            .connected_since
                            .as_ref()
                            .map(|(_, t)| format_duration(t.elapsed().as_secs()))
                            .unwrap_or_else(|| "Not Available".to_string());
                        kv_row(ui, pal, "Session Connected", &dur_str);
                    });
            });
        };

        if ui.available_width() >= 640.0 {
            ui.columns(2, |cols| {
                draw_conn_left(&mut cols[0]);
                draw_conn_right(&mut cols[1]);
            });
        } else {
            draw_conn_left(ui);
            ui.add_space(8.0);
            draw_conn_right(ui);
        }
    });
}

fn render_available_wifi(
    app: &mut UiApp,
    snap: &NetworkDiagnosticsSnapshot,
    pal: &Palette,
    ui: &mut Ui,
    copied_toast: &mut Option<String>,
) {
    pal.card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Available Wi-Fi Networks")
                    .size(14.5)
                    .strong()
                    .color(Color32::from_rgb(167, 139, 250)),
            );
            badge(
                ui,
                &format!("{} APs", snap.access_points.len()),
                Color32::from_rgb(167, 139, 250),
            );
        });

        ui.add_space(6.0);

        // Handle unavailable / disabled / permission WLAN states cleanly
        match &snap.wlan_status {
            WlanHardwareStatus::NoWirelessAdapter => {
                ui.label(
                    RichText::new("No wireless network adapter was detected on this system.")
                        .color(pal.text_muted),
                );
                return;
            }
            WlanHardwareStatus::AdapterDisabled => {
                ui.label(
                    RichText::new("Wireless adapter radio is currently disabled (Wi-Fi turned off).")
                        .color(Color32::from_rgb(250, 204, 21)),
                );
                return;
            }
            WlanHardwareStatus::PermissionDenied(msg)
            | WlanHardwareStatus::ServiceUnavailable(msg) => {
                ui.label(RichText::new(msg).color(Color32::from_rgb(248, 113, 113)));
                return;
            }
            WlanHardwareStatus::Ready => {}
        }

        if let Some(warn) = &snap.scan_warning {
            ui.label(
                RichText::new(warn)
                    .small()
                    .color(Color32::from_rgb(250, 204, 21)),
            );
            ui.add_space(4.0);
        }

        // Filter & Sort Controls Row
        let st = &mut app.net_section;
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut st.search_query)
                    .hint_text("Search SSID or BSSID...")
                    .desired_width(160.0),
            );

            for bf in [
                BandFilter::All,
                BandFilter::Band24,
                BandFilter::Band5,
                BandFilter::Band6,
            ] {
                ui.selectable_value(&mut st.band_filter, bf, bf.label());
            }

            egui::ComboBox::from_id_salt("wifi_sec_filter")
                .selected_text(st.security_filter.label())
                .width(105.0)
                .show_ui(ui, |ui| {
                    for sf in SecurityFilter::ALL {
                        ui.selectable_value(&mut st.security_filter, sf, sf.label());
                    }
                });

            egui::ComboBox::from_id_salt("wifi_sort_mode")
                .selected_text(st.sort_mode.label())
                .width(145.0)
                .show_ui(ui, |ui| {
                    for sm in WifiSortMode::ALL {
                        ui.selectable_value(&mut st.sort_mode, sm, sm.label());
                    }
                });
        });

        // Filter + Sort APs (each BSSID remains an independent entry)
        let q = app.net_section.search_query.trim().to_ascii_lowercase();
        let mut filtered: Vec<&AvailableAccessPoint> = snap
            .access_points
            .iter()
            .filter(|ap| {
                let band_ok = match app.net_section.band_filter {
                    BandFilter::All => true,
                    BandFilter::Band24 => ap.band == WifiBand::Band24Ghz,
                    BandFilter::Band5 => ap.band == WifiBand::Band5Ghz,
                    BandFilter::Band6 => ap.band == WifiBand::Band6Ghz,
                };
                let sec_ok = app.net_section.security_filter.matches(&ap.security_type);
                let search_ok = q.is_empty()
                    || ap.display_ssid().to_ascii_lowercase().contains(&q)
                    || ap.bssid.to_ascii_lowercase().contains(&q);
                band_ok && sec_ok && search_ok
            })
            .collect();

        match app.net_section.sort_mode {
            WifiSortMode::SignalDesc => {
                filtered.sort_by(|a, b| {
                    b.signal_percent
                        .cmp(&a.signal_percent)
                        .then_with(|| b.is_connected.cmp(&a.is_connected))
                        .then_with(|| a.display_ssid().cmp(b.display_ssid()))
                });
            }
            WifiSortMode::NameAsc => {
                filtered.sort_by(|a, b| {
                    a.display_ssid()
                        .to_ascii_lowercase()
                        .cmp(&b.display_ssid().to_ascii_lowercase())
                        .then_with(|| b.signal_percent.cmp(&a.signal_percent))
                });
            }
            WifiSortMode::ChannelAsc => {
                filtered.sort_by(|a, b| {
                    a.channel
                        .unwrap_or(u32::MAX)
                        .cmp(&b.channel.unwrap_or(u32::MAX))
                        .then_with(|| b.signal_percent.cmp(&a.signal_percent))
                });
            }
        }

        // Expand / Collapse All row
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Showing {} of {} detected access points (click any row to inspect)",
                    filtered.len(),
                    snap.access_points.len()
                ))
                .small()
                .color(pal.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Collapse All").clicked() {
                    app.net_section.expanded_bssids.clear();
                }
                if ui.small_button("Expand All").clicked() {
                    for ap in &filtered {
                        app.net_section.expanded_bssids.insert(ap.bssid.clone());
                    }
                }
            });
        });

        ui.add_space(6.0);

        if filtered.is_empty() {
            ui.label(
                RichText::new(if snap.access_points.is_empty() {
                    "No nearby Wi-Fi access points detected. Click Refresh Scan to scan again."
                } else {
                    "No access points match the current filters."
                })
                .color(pal.text_muted),
            );
            return;
        }

        let total_rows = filtered.len();
        pal.subcard_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            for (idx, ap) in filtered.into_iter().enumerate() {
                if idx > 0 {
                    ui.separator();
                }

                let is_expanded = app.net_section.expanded_bssids.contains(&ap.bssid);
                let mut toggle_this = false;

                ui.add_space(3.0);
                // Compact Summary Row (no individual border)
                let row_resp = ui
                    .horizontal(|ui| {
                        let (sig_col, _) = icons::signal_color_and_bars(ap.signal_percent);
                        icons::draw_wifi_signal_bars(ui, 17.0, true, ap.signal_percent);

                        let ssid_rt = if ap.is_hidden() {
                            RichText::new("Hidden Network")
                                .italics()
                                .color(pal.text_muted)
                        } else {
                            RichText::new(ap.display_ssid())
                                .strong()
                                .color(pal.text_primary)
                        };
                        ui.label(ssid_rt);

                        if ap.is_connected {
                            badge(ui, "Connected", Color32::from_rgb(74, 222, 128));
                        }
                        if ap.has_saved_profile {
                            badge(ui, "Saved", Color32::from_rgb(56, 189, 248));
                        }
                        if ap.band != WifiBand::Unknown {
                            badge(ui, ap.band.label(), band_color(ap.band));
                        }
                        badge(ui, &ap.security_type, security_color(&ap.security_type));

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ap.is_connected {
                                ui.label(
                                    RichText::new("Details ›")
                                        .small()
                                        .color(Color32::from_rgb(56, 189, 248)),
                                );
                            } else {
                                ui.label(
                                    RichText::new(if is_expanded { "▾" } else { "▸" })
                                        .color(pal.text_muted),
                                );
                            }
                            let ch_str = ap
                                .channel
                                .map(|c| format!("Ch {c}"))
                                .unwrap_or_else(|| "Ch —".to_string());
                            ui.label(RichText::new(ch_str).small().color(pal.text_muted));
                            let sig_txt = match ap.rssi_dbm {
                                Some(dbm) => format!("{}% ({dbm} dBm)", ap.signal_percent),
                                None => format!("{}%", ap.signal_percent),
                            };
                            ui.label(RichText::new(sig_txt).small().strong().color(sig_col));
                            ui.label(
                                RichText::new(&ap.bssid)
                                    .small()
                                    .monospace()
                                    .color(pal.text_muted),
                            );
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);

                if row_resp.clicked() {
                    if ap.is_connected {
                        app.net_section.showing_connected_details = true;
                    } else {
                        toggle_this = true;
                    }
                }

                // Expanded Access Point Details Panel
                if is_expanded {
                    ui.add_space(6.0);
                    ui.columns(2, |cols| {
                        egui::Grid::new(format!("ap_det_l_{}", ap.bssid))
                            .num_columns(2)
                            .spacing([12.0, 4.0])
                            .show(&mut cols[0], |ui| {
                                kv_row(ui, pal, "SSID", ap.display_ssid());
                                ui.label(RichText::new("BSSID").size(12.0).color(pal.text_muted));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&ap.bssid)
                                            .size(12.0)
                                            .strong()
                                            .monospace()
                                            .color(pal.text_primary),
                                    );
                                    if ui.small_button("Copy").clicked() {
                                        ui.output_mut(|o| o.copied_text = ap.bssid.clone());
                                        *copied_toast =
                                            Some(format!("Copied BSSID {}", ap.bssid));
                                    }
                                });
                                ui.end_row();

                                kv_row(
                                    ui,
                                    pal,
                                    "Signal Strength",
                                    &format!("{}%", ap.signal_percent),
                                );
                                kv_row(
                                    ui,
                                    pal,
                                    "Signal (dBm)",
                                    &ap.rssi_dbm
                                        .map(|d| format!("{d} dBm"))
                                        .unwrap_or_else(|| "Not Available".to_string()),
                                );
                                kv_row(ui, pal, "Signal Quality", ap.signal_quality.label());
                                kv_row(
                                    ui,
                                    pal,
                                    "Frequency",
                                    &ap.frequency_mhz
                                        .map(|f| format!("{f} MHz"))
                                        .unwrap_or_else(|| "Not Available".to_string()),
                                );
                                kv_row(ui, pal, "Wi-Fi Band", ap.band.label());
                            });

                        egui::Grid::new(format!("ap_det_r_{}", ap.bssid))
                            .num_columns(2)
                            .spacing([12.0, 4.0])
                            .show(&mut cols[1], |ui| {
                                kv_row(
                                    ui,
                                    pal,
                                    "Channel",
                                    &ap.channel
                                        .map(|c| format!("Channel {c}"))
                                        .unwrap_or_else(|| "Not Available".to_string()),
                                );
                                kv_row(
                                    ui,
                                    pal,
                                    "Channel Width",
                                    &ap.channel_width_mhz
                                        .map(|w| format!("{w} MHz"))
                                        .unwrap_or_else(|| "Not Available".to_string()),
                                );
                                kv_row(ui, pal, "Radio Type", &ap.radio_type);
                                kv_row(
                                    ui,
                                    pal,
                                    "Advertised Security",
                                    &ap.security_type,
                                );
                                kv_row(ui, pal, "Authentication", &ap.auth_method);
                                kv_row(ui, pal, "Encryption / Cipher", &ap.encryption_cipher);
                                kv_row(
                                    ui,
                                    pal,
                                    "Connection Status",
                                    if ap.is_connected {
                                        "Connected"
                                    } else {
                                        "Available (Not Connected)"
                                    },
                                );
                                let prof_str = if ap.has_saved_profile {
                                    match &ap.profile_name {
                                        Some(p) => format!("Saved ({p})"),
                                        None => "Saved Profile".to_string(),
                                    }
                                } else {
                                    "Not Saved".to_string()
                                };
                                kv_row(ui, pal, "Saved Profile", &prof_str);
                                if let Some(bi) = ap.beacon_interval_ms {
                                    kv_row(ui, pal, "Beacon Interval", &format!("{bi} TU"));
                                }
                            });
                    });
                    ui.add_space(4.0);
                }

                if idx + 1 < total_rows {
                    ui.add_space(3.0);
                }

                if toggle_this {
                    if is_expanded {
                        app.net_section.expanded_bssids.remove(&ap.bssid);
                    } else {
                        app.net_section.expanded_bssids.insert(ap.bssid.clone());
                    }
                }
            }
        });
    });
}

fn render_adapters_section(
    app: &mut UiApp,
    snap: &NetworkDiagnosticsSnapshot,
    pal: &Palette,
    ui: &mut Ui,
    copied_toast: &mut Option<String>,
) {
    let phys_count = snap.adapters.iter().filter(|a| a.is_physical).count();
    let virt_count = snap.adapters.len().saturating_sub(phys_count);

    pal.card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Network Adapters")
                    .size(14.5)
                    .strong()
                    .color(Color32::from_rgb(74, 222, 128)),
            );
            badge(
                ui,
                &format!("{} Physical", phys_count),
                Color32::from_rgb(74, 222, 128),
            );
            badge(
                ui,
                &format!("{} Virtual", virt_count),
                Color32::from_rgb(251, 146, 60),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.selectable_value(
                    &mut app.net_section.adapter_filter,
                    AdapterFilterMode::VirtualOnly,
                    "Virtual",
                );
                ui.selectable_value(
                    &mut app.net_section.adapter_filter,
                    AdapterFilterMode::PhysicalOnly,
                    "Physical",
                );
                ui.selectable_value(
                    &mut app.net_section.adapter_filter,
                    AdapterFilterMode::All,
                    "All",
                );
            });
        });

        ui.add_space(6.0);

        let visible_adapters: Vec<&DetailedAdapterInfo> = snap
            .adapters
            .iter()
            .filter(|a| match app.net_section.adapter_filter {
                AdapterFilterMode::All => true,
                AdapterFilterMode::PhysicalOnly => a.is_physical,
                AdapterFilterMode::VirtualOnly => !a.is_physical,
            })
            .collect();

        if visible_adapters.is_empty() {
            ui.label(RichText::new("No network adapters match the selected filter.").color(pal.text_muted));
            return;
        }

        // Default select the active connected adapter (preferring connected physical) if none selected yet
        if app.net_section.selected_adapter_id.is_none()
            || !visible_adapters
                .iter()
                .any(|a| Some(&a.id) == app.net_section.selected_adapter_id.as_ref())
        {
            let default_sel = visible_adapters
                .iter()
                .find(|a| a.is_connected && a.is_physical)
                .or_else(|| visible_adapters.iter().find(|a| a.is_connected))
                .or_else(|| visible_adapters.first());
            app.net_section.selected_adapter_id = default_sel.map(|a| a.id.clone());
        }

        // Equal-height side-by-side on wide screens; stacked cleanly on narrow screens
        let wide_adapters = ui.available_width() >= 640.0;
        let panel_h = if wide_adapters { 315.0_f32 } else { 220.0_f32 };

        let draw_adapter_list = |app: &mut UiApp, ui: &mut Ui| {
            pal.subcard_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(panel_h);
                ui.set_max_height(panel_h);

                ui.label(
                    RichText::new(format!("Adapters ({})", visible_adapters.len()))
                        .small()
                        .strong()
                        .color(pal.text_muted),
                );
                ui.add_space(4.0);

                egui::ScrollArea::vertical()
                    .id_salt("adapters_list_scroll")
                    .max_height(panel_h - 26.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (idx, a) in visible_adapters.iter().enumerate() {
                            if idx > 0 {
                                ui.separator();
                            }
                            let selected =
                                app.net_section.selected_adapter_id.as_deref() == Some(a.id.as_str());

                            let row_bg = if selected {
                                Color32::from_rgba_unmultiplied(56, 189, 248, 28)
                            } else {
                                Color32::TRANSPARENT
                            };

                            let resp = egui::Frame::none()
                                .fill(row_bg)
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(6.0, 5.0))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        let dot_col = if a.is_connected {
                                            Color32::from_rgb(74, 222, 128)
                                        } else {
                                            Color32::GRAY
                                        };
                                        icons::draw_status_dot(ui, 10.0, dot_col);
                                        ui.label(
                                            RichText::new(&a.name)
                                                .strong()
                                                .color(if selected {
                                                    Color32::from_rgb(56, 189, 248)
                                                } else {
                                                    pal.text_primary
                                                }),
                                        );
                                        badge(
                                            ui,
                                            if a.is_physical { "Physical" } else { "Virtual" },
                                            if a.is_physical {
                                                Color32::from_rgb(74, 222, 128)
                                            } else {
                                                Color32::from_rgb(251, 146, 60)
                                            },
                                        );
                                        badge(
                                            ui,
                                            a.category.label(),
                                            match a.category {
                                                AdapterCategory::WiFi => {
                                                    Color32::from_rgb(56, 189, 248)
                                                }
                                                AdapterCategory::Ethernet => {
                                                    Color32::from_rgb(74, 222, 128)
                                                }
                                                AdapterCategory::Vpn => {
                                                    Color32::from_rgb(244, 114, 182)
                                                }
                                                AdapterCategory::HyperV => {
                                                    Color32::from_rgb(167, 139, 250)
                                                }
                                                _ => Color32::GRAY,
                                            },
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(&a.oper_status)
                                                        .small()
                                                        .color(dot_col),
                                                );
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);

                            if resp.clicked() {
                                app.net_section.selected_adapter_id = Some(a.id.clone());
                            }
                        }
                    });
            });
        };

        let mut draw_adapter_detail = |app: &UiApp, ui: &mut Ui| {
            pal.subcard_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(panel_h);
                if wide_adapters {
                    ui.set_max_height(panel_h);
                }

                if let Some(sel) = app
                    .net_section
                    .selected_adapter_id
                    .as_deref()
                    .and_then(|id| snap.adapters.iter().find(|a| a.id == id))
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(&sel.name)
                                .strong()
                                .color(Color32::from_rgb(56, 189, 248)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some((up, down)) = app.adapter_speeds.get(&sel.id).copied() {
                                ui.label(
                                    RichText::new(format!(
                                        "↓ {}  ↑ {}",
                                        format_speed(
                                            down,
                                            app.config.appearance.speed_unit,
                                            app.config.appearance.decimal_places
                                        ),
                                        format_speed(
                                            up,
                                            app.config.appearance.speed_unit,
                                            app.config.appearance.decimal_places
                                        )
                                    ))
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(74, 222, 128)),
                                );
                            }
                        });
                    });
                    ui.add_space(4.0);

                    egui::ScrollArea::vertical()
                        .id_salt("adapter_detail_scroll")
                        .max_height((panel_h - 28.0).max(160.0))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Grid::new("sel_adapter_detail_grid")
                                .num_columns(2)
                                .spacing([12.0, 4.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    kv_row(ui, pal, "Adapter Name", &sel.name);
                                    kv_row(
                                        ui,
                                        pal,
                                        "Manufacturer",
                                        sel.manufacturer.as_deref().unwrap_or("Not Available"),
                                    );
                                    kv_row(ui, pal, "Description", &sel.description);
                                    kv_row(ui, pal, "Interface Type", &sel.interface_type_label);
                                    kv_row(
                                        ui,
                                        pal,
                                        "Classification",
                                        if sel.is_physical {
                                            "Physical Hardware Adapter"
                                        } else {
                                            "Virtual / Software Adapter"
                                        },
                                    );
                                    kv_row(ui, pal, "Operational Status", &sel.oper_status);
                                    kv_row(ui, pal, "Connection State", &sel.connection_state);

                                    ui.label(
                                        RichText::new("MAC Address")
                                            .size(12.0)
                                            .color(pal.text_muted),
                                    );
                                    ui.horizontal(|ui| {
                                        let mac =
                                            sel.mac_address.as_deref().unwrap_or("Not Available");
                                        ui.label(
                                            RichText::new(mac)
                                                .size(12.0)
                                                .strong()
                                                .color(pal.text_primary),
                                        );
                                        if let Some(m) = &sel.mac_address {
                                            if ui.small_button("Copy").clicked() {
                                                ui.output_mut(|o| o.copied_text = m.clone());
                                                *copied_toast = Some(format!("Copied MAC {m}"));
                                            }
                                        }
                                    });
                                    ui.end_row();

                                    let link = if sel.rx_link_speed_bps > 0
                                        || sel.tx_link_speed_bps > 0
                                    {
                                        format!(
                                            "↓ {} / ↑ {}",
                                            format_link_speed(sel.rx_link_speed_bps),
                                            format_link_speed(sel.tx_link_speed_bps)
                                        )
                                    } else {
                                        "Not Available".to_string()
                                    };
                                    kv_row(ui, pal, "Link Speed", &link);

                                    let v4 = if sel.ipv4_addresses.is_empty() {
                                        "Not Available".to_string()
                                    } else {
                                        sel.ipv4_addresses
                                            .iter()
                                            .map(|(ip, _, p)| format!("{ip}/{p}"))
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    };
                                    kv_row(ui, pal, "IPv4", &v4);

                                    let v6 = sel
                                        .ipv6_addresses
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| "Not Available".to_string());
                                    kv_row(ui, pal, "IPv6", &v6);

                                    let gw = if sel.gateways.is_empty() {
                                        "Not Available".to_string()
                                    } else {
                                        sel.gateways.join(", ")
                                    };
                                    kv_row(ui, pal, "Gateway", &gw);

                                    let dns = if sel.dns_servers.is_empty() {
                                        "Not Available".to_string()
                                    } else {
                                        sel.dns_servers.join(", ")
                                    };
                                    kv_row(ui, pal, "DNS Servers", &dns);

                                    kv_row(
                                        ui,
                                        pal,
                                        "Driver Version",
                                        sel.driver_version.as_deref().unwrap_or("Not Available"),
                                    );
                                    kv_row(
                                        ui,
                                        pal,
                                        "Interface Index",
                                        &sel.interface_index.to_string(),
                                    );
                                    kv_row(
                                        ui,
                                        pal,
                                        "MTU",
                                        &sel.mtu
                                            .map(|m| format!("{m} bytes"))
                                            .unwrap_or_else(|| "Not Available".to_string()),
                                    );
                                    kv_row(
                                        ui,
                                        pal,
                                        "Received / Sent",
                                        &format!(
                                            "{} / {}",
                                            format_bytes(sel.in_octets),
                                            format_bytes(sel.out_octets)
                                        ),
                                    );
                                });
                        });
                } else {
                    ui.label(
                        RichText::new("Select an adapter to inspect its details.")
                            .color(pal.text_muted),
                    );
                }
            });
        };

        if wide_adapters {
            ui.columns(2, |cols| {
                draw_adapter_list(app, &mut cols[0]);
                draw_adapter_detail(app, &mut cols[1]);
            });
        } else {
            draw_adapter_list(app, ui);
            ui.add_space(8.0);
            draw_adapter_detail(app, ui);
        }
    });
}
