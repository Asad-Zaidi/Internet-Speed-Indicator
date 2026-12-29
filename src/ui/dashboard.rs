use crate::config::{format_bytes, format_speed};
use crate::network::wifi::query_wifi_password;
use crate::ui::{icons, ActiveTab, HistoryChartMode, UiApp};
use egui::{Color32, RichText, Rounding, Sense, Stroke, Ui};
use egui_plot::{Bar, BarChart, Legend, Line, Plot, PlotPoints};

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(Color32::from_rgb(28, 32, 42))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(48, 56, 72)))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(10.0))
}

pub fn render_dashboard(app: &mut UiApp, ui: &mut Ui) {
        let avail_w = ui.available_width();

        // Live Speed Cards (Upload & Download) — 2 columns on wide, stacked on narrow
        let draw_upload_card = |ui: &mut Ui| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let up_col = app
                    .config
                    .dynamic_colors
                    .color_for_speed(app.upload_bps)
                    .map(|c| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 255))
                    .unwrap_or(Color32::from_rgb(56, 189, 248));
                ui.horizontal(|ui| {
                    icons::draw_upload_arrow(ui, 14.0, up_col);
                    ui.label(RichText::new("UPLOAD SPEED").small().color(Color32::GRAY));
                });
                let up_str = format_speed(
                    app.upload_bps,
                    app.config.appearance.speed_unit,
                    app.config.appearance.decimal_places,
                );
                ui.horizontal(|ui| {
                    icons::draw_upload_arrow(ui, 22.0, up_col);
                    ui.label(RichText::new(up_str).size(24.0).strong().color(up_col));
                });
                ui.label(
                    RichText::new(format!(
                        "Today: {}",
                        format_bytes(app.usage_summary.today.upload_bytes)
                    ))
                    .small()
                    .color(Color32::LIGHT_GRAY),
                );
            });
        };

        let draw_download_card = |ui: &mut Ui| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let down_col = app
                    .config
                    .dynamic_colors
                    .color_for_speed(app.download_bps)
                    .map(|c| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 255))
                    .unwrap_or(Color32::from_rgb(74, 222, 128));
                ui.horizontal(|ui| {
                    icons::draw_download_arrow(ui, 14.0, down_col);
                    ui.label(RichText::new("DOWNLOAD SPEED").small().color(Color32::GRAY));
                });
                let down_str = format_speed(
                    app.download_bps,
                    app.config.appearance.speed_unit,
                    app.config.appearance.decimal_places,
                );
                ui.horizontal(|ui| {
                    icons::draw_download_arrow(ui, 22.0, down_col);
                    ui.label(RichText::new(down_str).size(24.0).strong().color(down_col));
                });
                ui.label(
                    RichText::new(format!(
                        "Today: {}",
                        format_bytes(app.usage_summary.today.download_bytes)
                    ))
                    .small()
                    .color(Color32::LIGHT_GRAY),
                );
            });
        };

        if avail_w >= 520.0 {
            ui.columns(2, |cols| {
                draw_upload_card(&mut cols[0]);
                draw_download_card(&mut cols[1]);
            });
        } else {
            draw_upload_card(ui);
            ui.add_space(8.0);
            draw_download_card(ui);
        }

        ui.add_space(8.0);

        // Today / Week / Month / Year Summary Strip (4 cols -> 2x2 -> 1 col)
        let summaries = [
            ("Today Total", app.usage_summary.today),
            ("Last 7 Days", app.usage_summary.week),
            ("This Month", app.usage_summary.month),
            ("This Year", app.usage_summary.year),
        ];
        let draw_summary_card =
            |ui: &mut Ui, title: &str, totals: crate::storage::database::UsageTotals| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_data_usage_icon(ui, 12.0, Color32::from_rgb(148, 163, 184));
                    ui.label(RichText::new(title).small().color(Color32::GRAY));
                });
                ui.label(
                    RichText::new(format_bytes(totals.total_bytes()))
                        .size(16.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(format!(
                        "↑ {}  ↓ {}",
                        format_bytes(totals.upload_bytes),
                        format_bytes(totals.download_bytes)
                    ))
                    .size(10.5)
                    .color(Color32::LIGHT_GRAY),
                );
            });
        };

        if avail_w >= 680.0 {
            ui.columns(4, |cols| {
                for (i, (title, totals)) in summaries.iter().enumerate() {
                    draw_summary_card(&mut cols[i], title, *totals);
                }
            });
        } else if avail_w >= 360.0 {
            ui.columns(2, |cols| {
                draw_summary_card(&mut cols[0], summaries[0].0, summaries[0].1);
                draw_summary_card(&mut cols[1], summaries[1].0, summaries[1].1);
            });
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                draw_summary_card(&mut cols[0], summaries[2].0, summaries[2].1);
                draw_summary_card(&mut cols[1], summaries[3].0, summaries[3].1);
            });
        } else {
            for (i, (title, totals)) in summaries.iter().enumerate() {
                if i > 0 {
                    ui.add_space(6.0);
                }
                draw_summary_card(ui, title, *totals);
            }
        }

        ui.add_space(10.0);

        // Active Wi-Fi Details Card (Generation SVG icon, Band, Frequency, Channel, Signal)
        let active_wifi = app
            .adapters
            .iter()
            .find(|a| a.is_connected && a.wifi.is_some())
            .and_then(|a| {
                a.wifi
                    .as_ref()
                    .map(|w| (a.id.clone(), a.alias.clone(), w.clone()))
            });

        if let Some((adapter_id, alias, wifi)) = active_wifi {
            let card_resp = card_frame()
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        icons::draw_wifi_activity_icon(
                            ui,
                            34.0,
                            true,
                            wifi.signal_quality,
                            Some(wifi.generation),
                            app.download_bps > 512.0,
                            app.upload_bps > 512.0,
                        );
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                let ssid_label = if wifi.ssid.is_empty() {
                                    alias.as_str()
                                } else {
                                    wifi.ssid.as_str()
                                };
                                ui.label(
                                    RichText::new(ssid_label)
                                        .strong()
                                        .size(14.0)
                                        .color(Color32::WHITE),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({})",
                                        wifi.generation.short_label(),
                                        wifi.generation.standard_label()
                                    ))
                                    .small()
                                    .color(Color32::from_rgb(56, 189, 248)),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("Details ›")
                                                .small()
                                                .color(Color32::from_rgb(148, 163, 184)),
                                        );
                                    },
                                );
                            });

                            ui.horizontal_wrapped(|ui| {
                                let freq_text = match wifi.frequency_mhz {
                                    Some(mhz) => format!("{} ({mhz} MHz)", wifi.band),
                                    None => wifi.band.clone(),
                                };
                                ui.label(
                                    RichText::new(format!("Frequency: {freq_text}"))
                                        .small()
                                        .color(Color32::LIGHT_GRAY),
                                );
                                ui.label(RichText::new("•").small().color(Color32::DARK_GRAY));
                                let ch_text = match wifi.channel {
                                    Some(ch) => format!("Channel {ch}"),
                                    None => "Channel —".to_string(),
                                };
                                ui.label(RichText::new(ch_text).small().color(Color32::LIGHT_GRAY));
                                ui.label(RichText::new("•").small().color(Color32::DARK_GRAY));
                                let (sig_col, _) =
                                    icons::signal_color_and_bars(wifi.signal_quality);
                                ui.label(
                                    RichText::new(format!("Signal: {}%", wifi.signal_quality))
                                        .small()
                                        .color(sig_col),
                                );
                                if wifi.rx_rate_mbps > 0 || wifi.tx_rate_mbps > 0 {
                                    ui.label(RichText::new("•").small().color(Color32::DARK_GRAY));
                                    ui.label(
                                        RichText::new(format!(
                                            "Link: ↓{} / ↑{} Mbps",
                                            wifi.rx_rate_mbps, wifi.tx_rate_mbps
                                        ))
                                        .small()
                                        .color(Color32::LIGHT_GRAY),
                                    );
                                }
                            });
                        });
                    });
                })
                .response
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Click to view full IP, Gateway, DNS, and MAC details");

            if card_resp.clicked() {
                app.inspected_adapter_id = Some(adapter_id);
                app.active_tab = ActiveTab::NetworkInfo;
            }
            ui.add_space(10.0);
        }

        // Live Speed Graph (rolling 60 seconds)
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Live Speed (KB/s)").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Adapter: {}", app.active_adapter_name))
                            .small()
                            .color(Color32::LIGHT_GRAY),
                    );
                });
            });

            let up_points: PlotPoints = app
                .speed_history_up
                .iter()
                .enumerate()
                .map(|(i, &bps)| [i as f64, bps / 1024.0])
                .collect();
            let down_points: PlotPoints = app
                .speed_history_down
                .iter()
                .enumerate()
                .map(|(i, &bps)| [i as f64, bps / 1024.0])
                .collect();

            Plot::new("live_speed_plot")
                .height(145.0)
                .legend(Legend::default())
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .include_y(0.0)
                .show(ui, |plot_ui| {
                    plot_ui.line(
                        Line::new(down_points)
                            .name("Download (KB/s)")
                            .color(Color32::from_rgb(74, 222, 128))
                            .fill(0.0_f32),
                    );
                    plot_ui.line(
                        Line::new(up_points)
                            .name("Upload (KB/s)")
                            .color(Color32::from_rgb(56, 189, 248))
                            .fill(0.0_f32),
                    );
                });
        });

        ui.add_space(10.0);

        // Compact Daily Usage Graph (Today Hourly)
        card_frame().show(ui, |ui| {
            ui.label(RichText::new("Today's Hourly Usage (MB)").strong());
            let mut down_bars = Vec::with_capacity(24);
            let mut up_bars = Vec::with_capacity(24);
            for h in &app.hourly_today {
                let x = h.hour as f64;
                let down_mb = h.download_bytes as f64 / (1024.0 * 1024.0);
                let up_mb = h.upload_bytes as f64 / (1024.0 * 1024.0);
                down_bars.push(
                    Bar::new(x - 0.18, down_mb)
                        .width(0.35)
                        .fill(Color32::from_rgb(74, 222, 128)),
                );
                up_bars.push(
                    Bar::new(x + 0.18, up_mb)
                        .width(0.35)
                        .fill(Color32::from_rgb(56, 189, 248)),
                );
            }

            Plot::new("today_hourly_plot")
                .height(120.0)
                .legend(Legend::default())
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .include_x(-0.5)
                .include_x(23.5)
                .include_y(0.0)
                .show(ui, |plot_ui| {
                    plot_ui.bar_chart(BarChart::new(down_bars).name("Download (MB)"));
                    plot_ui.bar_chart(BarChart::new(up_bars).name("Upload (MB)"));
                });
        });

        ui.add_space(10.0);

        // Network Adapters Info Panel
        let mut open_adapter_id: Option<String> = None;
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Network Adapters").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Click any adapter for IP & MAC details")
                            .small()
                            .color(Color32::GRAY),
                    );
                });
            });
            ui.add_space(4.0);
            if app.adapters.is_empty() {
                ui.label(RichText::new("No active network adapters detected.").color(Color32::GRAY));
            } else {
                egui::Grid::new("adapters_grid")
                    .num_columns(5)
                    .spacing([12.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Adapter").strong().small());
                        ui.label(RichText::new("Type").strong().small());
                        ui.label(RichText::new("Band / Channel").strong().small());
                        ui.label(RichText::new("Link Speed").strong().small());
                        ui.label(RichText::new("Status").strong().small());
                        ui.end_row();

                        for a in &app.adapters {
                            ui.horizontal(|ui| {
                                let col = if a.is_connected {
                                    Color32::from_rgb(56, 189, 248)
                                } else {
                                    Color32::GRAY
                                };
                                if let Some(w) = &a.wifi {
                                    icons::draw_wifi_signal_bars(ui, 15.0, a.is_connected, w.signal_quality);
                                } else {
                                    icons::draw_adapter_icon(ui, 14.0, a.kind, col);
                                }
                                let resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(&a.alias)
                                                .color(Color32::from_rgb(186, 230, 253)),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(format!(
                                        "{}\nClick for complete network details",
                                        a.description
                                    ));
                                if resp.clicked() {
                                    open_adapter_id = Some(a.id.clone());
                                }
                            });
                            if let Some(w) = &a.wifi {
                                ui.label(w.generation.short_label());
                                let band_ch = match (w.frequency_mhz, w.channel) {
                                    (Some(mhz), Some(ch)) => {
                                        format!("{} · Ch {ch} ({mhz} MHz)", w.band)
                                    }
                                    (None, Some(ch)) => format!("{} · Ch {ch}", w.band),
                                    (Some(mhz), None) => format!("{} ({mhz} MHz)", w.band),
                                    (None, None) => w.band.clone(),
                                };
                                ui.label(band_ch);
                            } else {
                                ui.label(a.kind.label());
                                ui.label("—");
                            }
                            let link_mbps = a.link_speed_bps / 1_000_000;
                            if link_mbps >= 1000 {
                                ui.label(format!("{:.1} Gbps", link_mbps as f64 / 1000.0));
                            } else if link_mbps > 0 {
                                ui.label(format!("{link_mbps} Mbps"));
                            } else {
                                ui.label("—");
                            }
                            ui.horizontal(|ui| {
                                if a.is_connected {
                                    icons::draw_status_dot(
                                        ui,
                                        10.0,
                                        Color32::from_rgb(74, 222, 128),
                                    );
                                    ui.label(
                                        RichText::new("Connected")
                                            .color(Color32::from_rgb(74, 222, 128)),
                                    );
                                } else {
                                    icons::draw_status_dot(ui, 10.0, Color32::GRAY);
                                    ui.label(RichText::new("Disconnected").color(Color32::GRAY));
                                }
                            });
                            ui.end_row();
                        }
                    });
            }
        });

        if let Some(id) = open_adapter_id {
            app.inspected_adapter_id = Some(id);
            app.active_tab = ActiveTab::NetworkInfo;
        }
}

fn info_row_copyable(ui: &mut Ui, label: &str, value: &str, copied_msg: &mut Option<String>) {
    ui.label(RichText::new(label).color(Color32::from_rgb(156, 163, 175)));
    ui.horizontal(|ui| {
        ui.label(RichText::new(value).color(Color32::WHITE).strong());
        if value != "—" && !value.is_empty() {
            if ui
                .small_button("Copy")
                .on_hover_text(format!("Copy {label}"))
                .clicked()
            {
                ui.output_mut(|o| o.copied_text = value.to_string());
                *copied_msg = Some(format!("Copied {label}: {value}"));
            }
        }
    });
    ui.end_row();
}

fn format_link_speed(bps: u64) -> String {
    let mbps = bps / 1_000_000;
    if mbps >= 1000 {
        format!("{:.1} Gbps", mbps as f64 / 1000.0)
    } else if mbps > 0 {
        format!("{mbps} Mbps")
    } else {
        "—".to_string()
    }
}

pub fn render_network_info(app: &mut UiApp, ui: &mut Ui) {
    let mut copied_msg: Option<String> = None;

    // Header bar with Back button + adapter switcher
    ui.horizontal(|ui| {
        if ui.button("← Back to Dashboard").clicked() {
            app.active_tab = ActiveTab::Dashboard;
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Network Information").size(16.0).strong());

        if !app.adapters.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let current_id = app
                    .inspected_adapter_id
                    .clone()
                    .or_else(|| app.adapters.first().map(|a| a.id.clone()))
                    .unwrap_or_default();
                let current_name = app
                    .adapters
                    .iter()
                    .find(|a| a.id == current_id)
                    .map(|a| a.alias.clone())
                    .unwrap_or_else(|| "Select Adapter".to_string());

                egui::ComboBox::from_id_salt("inspect_adapter_combo")
                    .selected_text(current_name)
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for a in &app.adapters {
                            let mut sel = current_id.clone();
                            let lbl = format!(
                                "{} ({})",
                                a.alias,
                                if a.is_connected { "Connected" } else { "Offline" }
                            );
                            if ui.selectable_value(&mut sel, a.id.clone(), lbl).changed() {
                                app.inspected_adapter_id = Some(sel);
                                app.revealed_wifi_password = None;
                            }
                        }
                    });
            });
        }
    });

    ui.add_space(8.0);

    let adapter = app
        .inspected_adapter_id
        .as_deref()
        .and_then(|id| app.adapters.iter().find(|a| a.id == id))
        .or_else(|| app.adapters.first())
        .cloned();

    let Some(adapter) = adapter else {
        card_frame().show(ui, |ui| {
            ui.label(RichText::new("No network adapter found.").color(Color32::GRAY));
        });
        return;
    };

    // Overview Banner Card
    card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let icon_col = if adapter.is_connected {
                    Color32::from_rgb(56, 189, 248)
                } else {
                    Color32::GRAY
                };
                if let Some(w) = &adapter.wifi {
                    icons::draw_wifi_activity_icon(
                        ui,
                        36.0,
                        adapter.is_connected,
                        w.signal_quality,
                        Some(w.generation),
                        app.download_bps > 512.0,
                        app.upload_bps > 512.0,
                    );
                } else {
                    icons::draw_adapter_icon(ui, 32.0, adapter.kind, icon_col);
                }
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let title = adapter
                            .wifi
                            .as_ref()
                            .filter(|w| !w.ssid.is_empty())
                            .map(|w| format!("{}  ({})", w.ssid, adapter.alias))
                            .unwrap_or_else(|| adapter.alias.clone());
                        ui.label(RichText::new(title).size(16.0).strong().color(Color32::WHITE));
                        let (st_col, st_txt) = if adapter.is_connected {
                            (Color32::from_rgb(74, 222, 128), "Connected")
                        } else {
                            (Color32::from_rgb(248, 113, 113), "Disconnected")
                        };
                        icons::draw_status_dot(ui, 10.0, st_col);
                        ui.label(RichText::new(st_txt).color(st_col).strong());
                    });
                    ui.label(
                        RichText::new(&adapter.description)
                            .small()
                            .color(Color32::LIGHT_GRAY),
                    );
                });
            });
        });

        ui.add_space(8.0);

        // Top Row: 2-Column Grid (IP & Routing | Hardware & Link) — stacks on narrow windows
        let wide_info = ui.available_width() >= 640.0;
        let draw_ip_card = |ui: &mut Ui, copied_msg: &mut Option<String>| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if wide_info {
                    ui.set_min_height(195.0);
                }
                ui.label(
                    RichText::new("IP & Routing")
                        .strong()
                        .color(Color32::from_rgb(56, 189, 248)),
                );
                ui.add_space(6.0);

                egui::Grid::new("net_ip_grid")
                    .num_columns(2)
                    .spacing([18.0, 6.0])
                    .striped(true)
                    .show(ui, |ui| {
                        if adapter.ip_details.ipv4_addresses.is_empty() {
                            info_row_copyable(ui, "IPv4 Address", "—", copied_msg);
                            info_row_copyable(ui, "Subnet Mask", "—", copied_msg);
                        } else {
                            for (idx, (ip, mask)) in
                                adapter.ip_details.ipv4_addresses.iter().enumerate()
                            {
                                let lbl = if idx == 0 {
                                    "IPv4 Address".to_string()
                                } else {
                                    format!("IPv4 Address #{}", idx + 1)
                                };
                                info_row_copyable(ui, &lbl, ip, copied_msg);
                                info_row_copyable(ui, "Subnet Mask", mask, copied_msg);
                            }
                        }

                        let gw_str = if adapter.ip_details.gateways.is_empty() {
                            "—".to_string()
                        } else {
                            adapter.ip_details.gateways.join(", ")
                        };
                        info_row_copyable(ui, "Default Gateway", &gw_str, copied_msg);

                        let dns_str = if adapter.ip_details.dns_servers.is_empty() {
                            "—".to_string()
                        } else {
                            adapter.ip_details.dns_servers.join(", ")
                        };
                        info_row_copyable(ui, "DNS Servers", &dns_str, copied_msg);

                        if adapter.ip_details.ipv6_addresses.is_empty() {
                            info_row_copyable(ui, "IPv6 Address", "—", copied_msg);
                        } else {
                            for (idx, ip6) in adapter.ip_details.ipv6_addresses.iter().enumerate()
                            {
                                let lbl = if idx == 0 {
                                    "IPv6 Address".to_string()
                                } else {
                                    format!("IPv6 Address #{}", idx + 1)
                                };
                                info_row_copyable(ui, &lbl, ip6, copied_msg);
                            }
                        }

                        info_row_copyable(
                            ui,
                            "DHCP Enabled",
                            if adapter.ip_details.dhcp_enabled {
                                "Yes"
                            } else {
                                "No"
                            },
                            copied_msg,
                        );
                        if let Some(dhcp) = &adapter.ip_details.dhcp_server {
                            info_row_copyable(ui, "DHCP Server", dhcp, copied_msg);
                        }
                        if !adapter.ip_details.dns_suffix.is_empty() {
                            info_row_copyable(
                                ui,
                                "DNS Suffix",
                                &adapter.ip_details.dns_suffix,
                                copied_msg,
                            );
                        }
                    });
            });
        };

        let draw_hw_card = |ui: &mut Ui, copied_msg: &mut Option<String>| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if wide_info {
                    ui.set_min_height(195.0);
                }
                ui.label(
                    RichText::new("Hardware & Link")
                        .strong()
                        .color(Color32::from_rgb(74, 222, 128)),
                );
                ui.add_space(6.0);

                egui::Grid::new("net_hw_grid")
                    .num_columns(2)
                    .spacing([18.0, 6.0])
                    .striped(true)
                    .show(ui, |ui| {
                        let mac = if adapter.ip_details.mac_address.is_empty() {
                            "—"
                        } else {
                            adapter.ip_details.mac_address.as_str()
                        };
                        info_row_copyable(ui, "MAC Address", mac, copied_msg);
                        info_row_copyable(
                            ui,
                            "Adapter Type",
                            adapter.kind.label(),
                            copied_msg,
                        );
                        info_row_copyable(
                            ui,
                            "Receive Link Speed",
                            &format_link_speed(adapter.rx_link_speed_bps),
                            copied_msg,
                        );
                        info_row_copyable(
                            ui,
                            "Transmit Link Speed",
                            &format_link_speed(adapter.tx_link_speed_bps),
                            copied_msg,
                        );
                        let mtu_str = if adapter.ip_details.mtu > 0 {
                            format!("{} bytes", adapter.ip_details.mtu)
                        } else {
                            "—".to_string()
                        };
                        info_row_copyable(ui, "MTU", &mtu_str, copied_msg);
                        info_row_copyable(
                            ui,
                            "Bytes Received (Boot)",
                            &format_bytes(adapter.in_octets),
                            copied_msg,
                        );
                        info_row_copyable(
                            ui,
                            "Bytes Sent (Boot)",
                            &format_bytes(adapter.out_octets),
                            copied_msg,
                        );
                    });
            });
        };

        if wide_info {
            ui.columns(2, |cols| {
                draw_ip_card(&mut cols[0], &mut copied_msg);
                draw_hw_card(&mut cols[1], &mut copied_msg);
            });
        } else {
            draw_ip_card(ui, &mut copied_msg);
            ui.add_space(8.0);
            draw_hw_card(ui, &mut copied_msg);
        }

        // Bottom Row: Wi-Fi Radio Details Card (Full Width Below)
        if let Some(w) = &adapter.wifi {
            ui.add_space(8.0);
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("Wi-Fi Radio Details")
                        .strong()
                        .color(Color32::from_rgb(250, 204, 21)),
                );
                ui.add_space(6.0);

                egui::Grid::new("net_wifi_grid")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .striped(true)
                    .show(ui, |ui| {
                        info_row_copyable(
                            ui,
                            "SSID",
                            if w.ssid.is_empty() { "—" } else { &w.ssid },
                            &mut copied_msg,
                        );

                        // Wi-Fi Password with Show / Hide / Copy controls
                        ui.label(
                            RichText::new("Wi-Fi Password")
                                .color(Color32::from_rgb(156, 163, 175)),
                        );
                        ui.horizontal(|ui| {
                            let is_revealed_for_ssid = app
                                .revealed_wifi_password
                                .as_ref()
                                .map(|(s, _)| s == &w.ssid)
                                .unwrap_or(false);

                            if is_revealed_for_ssid {
                                let revealed = app
                                    .revealed_wifi_password
                                    .as_ref()
                                    .map(|(_, r)| r.clone());
                                match revealed {
                                    Some(Ok(pwd)) => {
                                        ui.label(
                                            RichText::new(&pwd)
                                                .color(Color32::from_rgb(74, 222, 128))
                                                .strong(),
                                        );
                                        if ui.small_button("Hide").clicked() {
                                            app.revealed_wifi_password = None;
                                        }
                                        if ui.small_button("Copy").clicked() {
                                            ui.output_mut(|o| o.copied_text = pwd);
                                            copied_msg =
                                                Some("Copied Wi-Fi Password to clipboard.".to_string());
                                        }
                                    }
                                    Some(Err(err)) => {
                                        ui.label(
                                            RichText::new(err)
                                                .color(Color32::from_rgb(248, 113, 113))
                                                .small(),
                                        );
                                        if ui.small_button("Hide").clicked() {
                                            app.revealed_wifi_password = None;
                                        }
                                    }
                                    None => {}
                                }
                            } else {
                                ui.label(
                                    RichText::new("••••••••••••")
                                        .color(Color32::from_rgb(180, 186, 198)),
                                );
                                if ui
                                    .small_button("Show")
                                    .on_hover_text("Reveal saved Wi-Fi security key")
                                    .clicked()
                                {
                                    let res = query_wifi_password(&w.ssid);
                                    app.revealed_wifi_password = Some((w.ssid.clone(), res));
                                }
                            }
                        });
                        ui.end_row();

                        info_row_copyable(ui, "Router BSSID (MAC)", &w.bssid, &mut copied_msg);
                        info_row_copyable(
                            ui,
                            "Wi-Fi Standard",
                            &format!(
                                "{} ({})",
                                w.generation.short_label(),
                                w.generation.standard_label()
                            ),
                            &mut copied_msg,
                        );
                        let freq_str = match w.frequency_mhz {
                            Some(mhz) => format!("{} ({mhz} MHz)", w.band),
                            None => w.band.clone(),
                        };
                        info_row_copyable(ui, "Frequency Band", &freq_str, &mut copied_msg);
                        let ch_str = w
                            .channel
                            .map(|c| format!("Channel {c}"))
                            .unwrap_or_else(|| "—".to_string());
                        info_row_copyable(ui, "Channel", &ch_str, &mut copied_msg);

                        ui.label(
                            RichText::new("Signal Quality")
                                .color(Color32::from_rgb(156, 163, 175)),
                        );
                        ui.horizontal(|ui| {
                            let (sig_col, _) = icons::signal_color_and_bars(w.signal_quality);
                            icons::draw_wifi_signal_bars(ui, 16.0, true, w.signal_quality);
                            ui.label(
                                RichText::new(format!("{}%", w.signal_quality))
                                    .color(sig_col)
                                    .strong(),
                            );
                        });
                        ui.end_row();
                    });
            });
        }

    if let Some(msg) = copied_msg {
        app.set_status(msg);
    }
}

pub fn render_history(app: &mut UiApp, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut app.history_chart_mode,
            HistoryChartMode::TodayHourly,
            "Today (Hourly)",
        );
        ui.selectable_value(
            &mut app.history_chart_mode,
            HistoryChartMode::Last7Days,
            "Last 7 Days",
        );
        ui.selectable_value(
            &mut app.history_chart_mode,
            HistoryChartMode::Last30Days,
            "Last 30 Days",
        );
        ui.selectable_value(
            &mut app.history_chart_mode,
            HistoryChartMode::Monthly,
            "Monthly",
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export CSV...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("network_usage_report.csv")
                    .add_filter("CSV", &["csv"])
                    .save_file()
                {
                    if let Some(db) = &app.db {
                        match db.export_csv(
                            &path,
                            app.config.network.selected_adapter.as_deref(),
                        ) {
                            Ok(rows) => app.set_status(format!(
                                "Exported {rows} daily records to {}",
                                path.display()
                            )),
                            Err(e) => app.set_status(format!("Export failed: {e}")),
                        }
                    }
                }
            }
            if ui.button("Refresh").clicked() {
                app.refresh_db();
                app.set_status("Usage history refreshed.");
            }
        });
    });

    ui.add_space(8.0);

    // Chart Card
    card_frame().show(ui, |ui| {
        let mut down_bars = Vec::new();
        let mut up_bars = Vec::new();

        match app.history_chart_mode {
            HistoryChartMode::TodayHourly => {
                ui.label(RichText::new("Today's Hourly Consumption (MB)").strong());
                for h in &app.hourly_today {
                    let x = h.hour as f64;
                    down_bars.push(
                        Bar::new(x - 0.18, h.download_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .fill(Color32::from_rgb(74, 222, 128)),
                    );
                    up_bars.push(
                        Bar::new(x + 0.18, h.upload_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .fill(Color32::from_rgb(56, 189, 248)),
                    );
                }
            }
            HistoryChartMode::Last7Days => {
                ui.label(RichText::new("Last 7 Days Consumption (MB)").strong());
                for (i, d) in app.daily_7.iter().enumerate() {
                    let x = i as f64;
                    down_bars.push(
                        Bar::new(x - 0.18, d.download_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .name(&d.date)
                            .fill(Color32::from_rgb(74, 222, 128)),
                    );
                    up_bars.push(
                        Bar::new(x + 0.18, d.upload_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .name(&d.date)
                            .fill(Color32::from_rgb(56, 189, 248)),
                    );
                }
            }
            HistoryChartMode::Last30Days => {
                ui.label(RichText::new("Last 30 Days Consumption (MB)").strong());
                for (i, d) in app.daily_30.iter().enumerate() {
                    let x = i as f64;
                    down_bars.push(
                        Bar::new(x - 0.18, d.download_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .name(&d.date)
                            .fill(Color32::from_rgb(74, 222, 128)),
                    );
                    up_bars.push(
                        Bar::new(x + 0.18, d.upload_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .name(&d.date)
                            .fill(Color32::from_rgb(56, 189, 248)),
                    );
                }
            }
            HistoryChartMode::Monthly => {
                ui.label(RichText::new("Monthly Consumption (MB)").strong());
                for (i, m) in app.monthly.iter().enumerate() {
                    let x = i as f64;
                    down_bars.push(
                        Bar::new(x - 0.18, m.download_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .name(&m.month)
                            .fill(Color32::from_rgb(74, 222, 128)),
                    );
                    up_bars.push(
                        Bar::new(x + 0.18, m.upload_bytes as f64 / (1024.0 * 1024.0))
                            .width(0.35)
                            .name(&m.month)
                            .fill(Color32::from_rgb(56, 189, 248)),
                    );
                }
            }
        }

        Plot::new("history_usage_plot")
            .height(175.0)
            .legend(Legend::default())
            .include_y(0.0)
            .show(ui, |plot_ui| {
                plot_ui.bar_chart(BarChart::new(down_bars).name("Download (MB)"));
                plot_ui.bar_chart(BarChart::new(up_bars).name("Upload (MB)"));
            });
    });

    ui.add_space(8.0);

    // Historical Daily Records Table
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Historical Daily Records").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "All-Time Total: {}",
                        format_bytes(app.usage_summary.all_time.total_bytes())
                    ))
                    .small()
                    .color(Color32::LIGHT_GRAY),
                );
            });
        });
        ui.add_space(4.0);

        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            if app.all_records.is_empty() {
                ui.label(
                    RichText::new("No recorded usage yet. Data accumulates automatically.")
                        .color(Color32::GRAY),
                );
            } else {
                egui::Grid::new("history_records_grid")
                    .num_columns(4)
                    .spacing([24.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Date").strong());
                        ui.label(RichText::new("Upload").strong());
                        ui.label(RichText::new("Download").strong());
                        ui.label(RichText::new("Total").strong());
                        ui.end_row();

                        for r in &app.all_records {
                            ui.label(&r.date);
                            ui.label(format_bytes(r.upload_bytes));
                            ui.label(format_bytes(r.download_bytes));
                            ui.label(
                                RichText::new(format_bytes(
                                    r.upload_bytes.saturating_add(r.download_bytes),
                                ))
                                .strong(),
                            );
                            ui.end_row();
                        }
                    });
            }
        });
    });
}
