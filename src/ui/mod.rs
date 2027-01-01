pub mod about;
pub mod about_system;
pub mod dashboard;
pub mod icons;
pub mod network_section;
pub mod overlay;
pub mod settings;
pub mod speed_test;

use crate::app_icon::load_app_icon_rgba;
use crate::config::AppConfig;
use crate::network::diagnostics::{collect_network_diagnostics, NetworkDiagnosticsSnapshot};
use crate::network::{AdapterInfo, NetworkMonitor};
use crate::storage::{DailyRecord, HourlyRecord, MonthlyRecord, UsageDatabase, UsageSummary};
use crate::system::{find_windows_font_file, list_system_fonts, UI_WINDOW_TITLE};
use crate::system_info::{fetch_system_info, SystemHardwareInfo};
use chrono::{Local, Timelike};
use eframe::egui;
use std::collections::{HashMap, VecDeque};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Dashboard,
    SpeedTest,
    Network,
    NetworkInfo,
    History,
    AboutSystem,
    Settings,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryChartMode {
    TodayHourly,
    Last7Days,
    Last30Days,
    Monthly,
}

pub struct UiApp {
    pub active_tab: ActiveTab,
    pub prev_active_tab: ActiveTab,
    pub config: AppConfig,
    pub monitor: NetworkMonitor,
    pub db: Option<UsageDatabase>,
    pub system_fonts: Vec<String>,
    pub app_logo_tex: Option<egui::TextureHandle>,
    pub windows_version: String,

    // Live telemetry
    pub upload_bps: f64,
    pub download_bps: f64,
    pub adapter_speeds: HashMap<String, (f64, f64)>,
    pub is_connected: bool,
    pub active_adapter_name: String,
    pub adapters: Vec<AdapterInfo>,
    pub connected_since: Option<(String, Instant)>,
    pub inspected_adapter_id: Option<String>,
    /// On-demand revealed Wi-Fi password `(ssid, password_or_error)` — cleared when hidden or leaving page.
    pub revealed_wifi_password: Option<(String, Result<String, String>)>,
    pub speed_history_up: VecDeque<f64>,
    pub speed_history_down: VecDeque<f64>,
    pub last_sample: Instant,

    // Raw SQLite snapshots (reconciled periodically without double-counting)
    pub db_usage_summary: UsageSummary,
    pub db_hourly_today: Vec<HourlyRecord>,
    pub db_daily_7: Vec<DailyRecord>,
    pub db_daily_30: Vec<DailyRecord>,
    pub db_monthly: Vec<MonthlyRecord>,
    pub db_all_records: Vec<DailyRecord>,
    pub live_date: String,
    pub live_adapter_filter: Option<String>,
    pub unsaved_today_up: u64,
    pub unsaved_today_down: u64,
    pub unsaved_hourly: [(u64, u64); 24],

    // Live combined views (SQLite baseline + unsaved deltas, updated every second)
    pub usage_summary: UsageSummary,
    pub hourly_today: Vec<HourlyRecord>,
    pub daily_7: Vec<DailyRecord>,
    pub daily_30: Vec<DailyRecord>,
    pub monthly: Vec<MonthlyRecord>,
    pub all_records: Vec<DailyRecord>,
    pub last_db_refresh: Instant,
    pub history_chart_mode: HistoryChartMode,
    pub status_message: Option<(String, Instant)>,

    // Settings UI state
    pub settings_section: settings::SettingsSection,
    pub settings_search: String,
    pub preview_dark_taskbar: bool,
    pub preview_sim_upload_kbs: f32,
    pub preview_sim_download_kbs: f32,
    pub preview_use_live_speed: bool,
    pub font_search: String,
    pub ui_font_search: String,

    // Network diagnostics, Speed Test & About System async state
    pub speed_test: speed_test::SpeedTestUiState,
    pub net_section: network_section::NetworkSectionState,
    pub network_diag: Option<NetworkDiagnosticsSnapshot>,
    pub network_diag_loading: bool,
    pub network_diag_rx: Option<mpsc::Receiver<NetworkDiagnosticsSnapshot>>,
    pub last_active_scan: Option<Instant>,
    pub system_info: Option<SystemHardwareInfo>,
    pub system_info_error: Option<String>,
    pub system_info_loading: bool,
    pub system_info_rx: Option<mpsc::Receiver<Result<SystemHardwareInfo, String>>>,
}

impl UiApp {
    pub fn new(ctx: &egui::Context, initial_tab: ActiveTab) -> Self {
        let config = AppConfig::load();
        let mut monitor = NetworkMonitor::new();
        let snap = monitor.sample(config.network.selected_adapter.as_deref());
        let db = UsageDatabase::open(&AppConfig::db_path()).ok();
        let app_logo_tex = load_app_icon_rgba(128).map(|(rgba, w, h)| {
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            ctx.load_texture("app_logo_icon", img, egui::TextureOptions::LINEAR)
        });

        let initial_date = Local::now().format("%Y-%m-%d").to_string();
        let initial_adapter_filter = config
            .network
            .selected_adapter
            .clone()
            .filter(|s| !s.is_empty());

        let mut app = Self {
            active_tab: initial_tab,
            prev_active_tab: initial_tab,
            config,
            monitor,
            db,
            system_fonts: list_system_fonts(),
            app_logo_tex,
            windows_version: crate::system::get_windows_version_string(),
            upload_bps: snap.upload_bps,
            download_bps: snap.download_bps,
            adapter_speeds: snap.adapter_speeds,
            is_connected: snap.is_connected,
            active_adapter_name: snap.active_adapter_name.clone(),
            adapters: snap.adapters,
            connected_since: if snap.is_connected {
                Some((snap.active_adapter_name, Instant::now()))
            } else {
                None
            },
            inspected_adapter_id: None,
            revealed_wifi_password: None,
            speed_history_up: VecDeque::from(vec![0.0; 60]),
            speed_history_down: VecDeque::from(vec![0.0; 60]),
            last_sample: Instant::now(),
            db_usage_summary: UsageSummary::default(),
            db_hourly_today: Vec::new(),
            db_daily_7: Vec::new(),
            db_daily_30: Vec::new(),
            db_monthly: Vec::new(),
            db_all_records: Vec::new(),
            live_date: initial_date,
            live_adapter_filter: initial_adapter_filter,
            unsaved_today_up: 0,
            unsaved_today_down: 0,
            unsaved_hourly: [(0, 0); 24],
            usage_summary: UsageSummary::default(),
            hourly_today: Vec::new(),
            daily_7: Vec::new(),
            daily_30: Vec::new(),
            monthly: Vec::new(),
            all_records: Vec::new(),
            last_db_refresh: Instant::now() - Duration::from_secs(60),
            history_chart_mode: HistoryChartMode::Last7Days,
            status_message: None,
            settings_section: settings::SettingsSection::TextAndUnits,
            settings_search: String::new(),
            preview_dark_taskbar: true,
            preview_sim_upload_kbs: 45.0,
            preview_sim_download_kbs: 1450.0,
            preview_use_live_speed: false,
            font_search: String::new(),
            ui_font_search: String::new(),
            speed_test: speed_test::SpeedTestUiState::default(),
            net_section: network_section::NetworkSectionState::default(),
            network_diag: None,
            network_diag_loading: false,
            network_diag_rx: None,
            last_active_scan: None,
            system_info: None,
            system_info_error: None,
            system_info_loading: false,
            system_info_rx: None,
        };
        app.refresh_db();
        app
    }

    pub fn refresh_db(&mut self) {
        let today = Local::now().format("%Y-%m-%d").to_string();
        let sel = self
            .config
            .network
            .selected_adapter
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if let Some(db) = &self.db {
            let sel_ref = sel.as_deref();
            let same_bucket = today == self.live_date && sel == self.live_adapter_filter;

            let prev_today = self.db_usage_summary.today;
            let prev_hourly = self.db_hourly_today.clone();

            let new_summary = db.query_summary(sel_ref);
            let new_hourly = db.query_hourly(&today, sel_ref);
            let new_daily_7 = db.query_daily_history(7, sel_ref);
            let new_daily_30 = db.query_daily_history(30, sel_ref);
            let new_monthly = db.query_monthly_history(sel_ref);
            let new_all_records = db.query_all_daily_records(sel_ref);

            if same_bucket {
                self.unsaved_today_up = reconcile_flushed_bytes(
                    prev_today.upload_bytes,
                    new_summary.today.upload_bytes,
                    self.unsaved_today_up,
                );
                self.unsaved_today_down = reconcile_flushed_bytes(
                    prev_today.download_bytes,
                    new_summary.today.download_bytes,
                    self.unsaved_today_down,
                );
                for h in 0..24 {
                    if let (Some(prev_h), Some(new_h)) = (prev_hourly.get(h), new_hourly.get(h)) {
                        self.unsaved_hourly[h].0 = reconcile_flushed_bytes(
                            prev_h.upload_bytes,
                            new_h.upload_bytes,
                            self.unsaved_hourly[h].0,
                        );
                        self.unsaved_hourly[h].1 = reconcile_flushed_bytes(
                            prev_h.download_bytes,
                            new_h.download_bytes,
                            self.unsaved_hourly[h].1,
                        );
                    }
                }
            } else {
                // Midnight rollover or selected adapter changed: reset unsaved live deltas.
                self.unsaved_today_up = 0;
                self.unsaved_today_down = 0;
                self.unsaved_hourly = [(0, 0); 24];
                self.live_date = today;
                self.live_adapter_filter = sel;
            }

            self.db_usage_summary = new_summary;
            self.db_hourly_today = new_hourly;
            self.db_daily_7 = new_daily_7;
            self.db_daily_30 = new_daily_30;
            self.db_monthly = new_monthly;
            self.db_all_records = new_all_records;
        } else if today != self.live_date || sel != self.live_adapter_filter {
            self.unsaved_today_up = 0;
            self.unsaved_today_down = 0;
            self.unsaved_hourly = [(0, 0); 24];
            self.live_date = today;
            self.live_adapter_filter = sel;
        }

        self.last_db_refresh = Instant::now();
        self.rebuild_live_usage();
    }

    pub fn rebuild_live_usage(&mut self) {
        self.usage_summary = self.db_usage_summary.clone();
        self.hourly_today = self.db_hourly_today.clone();
        self.daily_7 = self.db_daily_7.clone();
        self.daily_30 = self.db_daily_30.clone();
        self.monthly = self.db_monthly.clone();
        self.all_records = self.db_all_records.clone();

        apply_live_deltas(
            &self.live_date,
            self.unsaved_today_up,
            self.unsaved_today_down,
            &self.unsaved_hourly,
            &mut self.usage_summary,
            &mut self.hourly_today,
            &mut self.daily_7,
            &mut self.daily_30,
            &mut self.monthly,
            &mut self.all_records,
        );
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    pub fn trigger_system_info_refresh(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.system_info_loading = true;
        self.system_info_error = None;
        self.system_info_rx = Some(rx);
        std::thread::spawn(move || {
            let res = fetch_system_info();
            let _ = tx.send(res);
        });
    }

    pub fn can_trigger_active_scan(&self) -> bool {
        self.last_active_scan
            .map(|t| t.elapsed() >= Duration::from_secs(3))
            .unwrap_or(true)
    }

    /// Spawn a background worker thread to collect Windows WLAN + IP Helper diagnostics
    /// without blocking the egui rendering thread. Prevents duplicate concurrent scans.
    pub fn trigger_network_diag_scan(&mut self, active_scan: bool) {
        if self.network_diag_loading {
            return;
        }
        if active_scan {
            self.last_active_scan = Some(Instant::now());
        }
        let (tx, rx) = mpsc::channel();
        self.network_diag_loading = true;
        self.network_diag_rx = Some(rx);
        std::thread::spawn(move || {
            let snapshot = collect_network_diagnostics(active_scan);
            let _ = tx.send(snapshot);
        });
    }
}

impl eframe::App for UiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Sample network speed & live byte counters at least once every second
        let interval =
            Duration::from_millis(self.config.network.update_interval_ms.clamp(250, 1000));
        if self.last_sample.elapsed() >= interval {
            let now_local = Local::now();
            let today_str = now_local.format("%Y-%m-%d").to_string();
            let sel = self
                .config
                .network
                .selected_adapter
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            // Handle midnight rollover or adapter selection changes immediately
            if today_str != self.live_date || sel != self.live_adapter_filter {
                self.refresh_db();
            }

            let snap = self
                .monitor
                .sample(self.config.network.selected_adapter.as_deref());
            self.upload_bps = snap.upload_bps;
            self.download_bps = snap.download_bps;
            self.adapter_speeds = snap.adapter_speeds;
            self.is_connected = snap.is_connected;
            if snap.is_connected {
                let changed = self
                    .connected_since
                    .as_ref()
                    .map(|(name, _)| name != &snap.active_adapter_name)
                    .unwrap_or(true);
                if changed {
                    self.connected_since = Some((snap.active_adapter_name.clone(), Instant::now()));
                }
            } else {
                self.connected_since = None;
            }
            self.active_adapter_name = snap.active_adapter_name;
            self.adapters = snap.adapters;

            // Accumulate unsaved per-adapter byte deltas matching the active SQLite filter
            let mut step_up = 0u64;
            let mut step_down = 0u64;
            for d in &snap.adapter_deltas {
                let matches = match sel.as_deref() {
                    Some(aid) => d.adapter_id == aid,
                    None => true,
                };
                if matches {
                    step_up = step_up.saturating_add(d.upload_bytes);
                    step_down = step_down.saturating_add(d.download_bytes);
                }
            }
            if step_up > 0 || step_down > 0 {
                self.unsaved_today_up = self.unsaved_today_up.saturating_add(step_up);
                self.unsaved_today_down = self.unsaved_today_down.saturating_add(step_down);
                let hr = (now_local.hour() as usize).min(23);
                self.unsaved_hourly[hr].0 = self.unsaved_hourly[hr].0.saturating_add(step_up);
                self.unsaved_hourly[hr].1 = self.unsaved_hourly[hr].1.saturating_add(step_down);
                self.rebuild_live_usage();
            }

            if self.speed_history_up.len() >= 60 {
                self.speed_history_up.pop_front();
            }
            if self.speed_history_down.len() >= 60 {
                self.speed_history_down.pop_front();
            }
            self.speed_history_up.push_back(self.upload_bps);
            self.speed_history_down.push_back(self.download_bps);
            self.last_sample = Instant::now();
        }

        // Refresh SQLite every 2 seconds to reconcile daemon flushes without double-counting
        if self.last_db_refresh.elapsed() >= Duration::from_secs(2) {
            self.refresh_db();
        }

        // Poll background About System hardware query
        if let Some(rx) = &self.system_info_rx {
            if let Ok(res) = rx.try_recv() {
                self.system_info_loading = false;
                match res {
                    Ok(info) => {
                        self.system_info = Some(info);
                        self.system_info_error = None;
                    }
                    Err(e) => {
                        self.system_info_error = Some(e);
                    }
                }
                self.system_info_rx = None;
            }
        }

        // Poll Speed Test background worker & server list
        speed_test::poll_speed_test_events(self);

        // Poll background Network Diagnostics scan worker
        if let Some(rx) = &self.network_diag_rx {
            if let Ok(snapshot) = rx.try_recv() {
                self.network_diag = Some(snapshot);
                self.network_diag_loading = false;
                self.network_diag_rx = None;
            }
        }

        // Two-finger pinch-to-zoom (Precision Touchpad) & Ctrl+Scroll zoom, just like a web page
        let zoom_delta = ctx.input(|i| i.zoom_delta());
        if (zoom_delta - 1.0).abs() > 0.001 {
            let next = (ctx.zoom_factor() * zoom_delta).clamp(0.65, 2.25);
            ctx.set_zoom_factor(next);
            self.set_status(format!("Zoom: {:.0}%  (Ctrl+0 to reset)", next * 100.0));
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Num0)) {
            ctx.set_zoom_factor(1.0);
            self.set_status("Zoom reset to 100%");
        }

        // Clear transient status toast after 4 seconds
        if let Some((_, t)) = &self.status_message {
            if t.elapsed() >= Duration::from_secs(4) {
                self.status_message = None;
            }
        }

        // Request repaint at ~4 Hz so live charts stay smooth with minimal CPU
        ctx.request_repaint_after(Duration::from_millis(250));

        // Top Navigation Bar (50px left/right padding; large colorful brand header filling the top area)
        let nav_frame = egui::Frame::side_top_panel(&ctx.style())
            .inner_margin(egui::Margin {
                left: 50.0,
                right: 50.0,
                top: 16.0,
                bottom: 12.0,
            });
        egui::TopBottomPanel::top("top_nav")
            .frame(nav_frame)
            .show(ctx, |ui| {
            // Row 1: Large App Logo + Bold Geometric Logo Wordmark on left, Connection Status on right
            let narrow_header = ui.available_width() < 620.0;
            let brand_font =
                egui::FontId::new(26.0, egui::FontFamily::Name("brand_logo".into()));
            let render_brand = |ui: &mut egui::Ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(tex) = &self.app_logo_tex {
                        ui.add(egui::Image::new((tex.id(), egui::Vec2::splat(40.0))));
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Internet")
                            .font(brand_font.clone())
                            .strong()
                            .color(egui::Color32::from_rgb(56, 189, 248)),
                    );
                    ui.label(
                        egui::RichText::new("Speed")
                            .font(brand_font.clone())
                            .strong()
                            .color(egui::Color32::from_rgb(74, 222, 128)),
                    );
                    ui.label(
                        egui::RichText::new("Indicator")
                            .font(brand_font.clone())
                            .strong()
                            .color(egui::Color32::from_rgb(250, 204, 21)),
                    );
                });
            };

            let mut render_status = |ui: &mut egui::Ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let active_wifi = self
                        .adapters
                        .iter()
                        .find(|a| a.is_connected && a.wifi.is_some())
                        .and_then(|a| a.wifi.as_ref());

                    if !self.is_connected {
                        let red = egui::Color32::from_rgb(248, 113, 113);
                        ui.label(egui::RichText::new("Disconnected").color(red).strong());
                        icons::draw_wifi_signal_bars(ui, 17.0, false, 0);
                    } else if let Some(wifi) = active_wifi {
                        let (sig_col, _) = icons::signal_color_and_bars(wifi.signal_quality);
                        let tooltip = format!(
                            "{} • {} • {}{} • Signal: {}%",
                            if wifi.ssid.is_empty() {
                                "Wi-Fi"
                            } else {
                                wifi.ssid.as_str()
                            },
                            wifi.generation.short_label(),
                            wifi.band,
                            wifi.channel
                                .map(|c| format!(" (Ch {c})"))
                                .unwrap_or_default(),
                            wifi.signal_quality
                        );

                        let status_resp = ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new("Connected").color(sig_col).strong(),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!("{tooltip}\nClick for complete network details"));
                        if status_resp.clicked() {
                            if let Some(a) = self
                                .adapters
                                .iter()
                                .find(|a| a.is_connected && a.wifi.is_some())
                            {
                                self.inspected_adapter_id = Some(a.id.clone());
                                self.active_tab = ActiveTab::NetworkInfo;
                            }
                        }

                        icons::draw_wifi_activity_icon(
                            ui,
                            22.0,
                            true,
                            wifi.signal_quality,
                            Some(wifi.generation),
                            self.download_bps > 512.0,
                            self.upload_bps > 512.0,
                        );

                        // Compact Wi-Fi Band pill badge (never stretches vertically)
                        if wifi.band != "Unknown" {
                            let pill = egui::Button::new(
                                egui::RichText::new(&wifi.band)
                                    .size(10.5)
                                    .strong()
                                    .color(sig_col),
                            )
                            .fill(egui::Color32::from_rgba_unmultiplied(
                                sig_col.r(),
                                sig_col.g(),
                                sig_col.b(),
                                28,
                            ))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgba_unmultiplied(
                                    sig_col.r(),
                                    sig_col.g(),
                                    sig_col.b(),
                                    90,
                                ),
                            ))
                            .rounding(egui::Rounding::same(4.0))
                            .sense(egui::Sense::hover());
                            ui.add(pill).on_hover_text(&tooltip);
                        }
                    } else {
                        let green = egui::Color32::from_rgb(74, 222, 128);
                        ui.label(egui::RichText::new("Connected").color(green).strong());
                        icons::draw_adapter_icon(
                            ui,
                            16.0,
                            crate::network::adapter::AdapterKind::Ethernet,
                            green,
                        );
                    }
                });
            };

            if narrow_header {
                render_brand(ui);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    render_status(ui);
                });
            } else {
                ui.horizontal(|ui| {
                    render_brand(ui);
                    render_status(ui);
                });
            }

            ui.add_space(4.0);

            // Row 2: Clean Navigation Tab Strip
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;

                let dash_selected = self.active_tab == ActiveTab::Dashboard;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_dashboard_icon(
                        ui,
                        15.0,
                        if dash_selected {
                            egui::Color32::from_rgb(56, 189, 248)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        },
                    );
                    ui.selectable_value(&mut self.active_tab, ActiveTab::Dashboard, "Dashboard");
                });

                let st_selected = self.active_tab == ActiveTab::SpeedTest;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_dashboard_icon(
                        ui,
                        15.0,
                        if st_selected {
                            egui::Color32::from_rgb(74, 222, 128)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        },
                    );
                    ui.selectable_value(&mut self.active_tab, ActiveTab::SpeedTest, "Speed Test");
                });

                let net_selected = self.active_tab == ActiveTab::Network;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_connection_icon(
                        ui,
                        15.0,
                        true,
                        if net_selected {
                            egui::Color32::from_rgb(56, 189, 248)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        },
                    );
                    ui.selectable_value(&mut self.active_tab, ActiveTab::Network, "Network");
                });

                let hist_selected = self.active_tab == ActiveTab::History;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_data_usage_icon(
                        ui,
                        15.0,
                        if hist_selected {
                            egui::Color32::from_rgb(74, 222, 128)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        },
                    );
                    ui.selectable_value(&mut self.active_tab, ActiveTab::History, "Data Usage");
                });

                let sys_selected = self.active_tab == ActiveTab::AboutSystem;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_system_icon(
                        ui,
                        15.0,
                        if sys_selected {
                            egui::Color32::from_rgb(167, 139, 250)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        },
                    );
                    ui.selectable_value(&mut self.active_tab, ActiveTab::AboutSystem, "About System");
                });

                let set_selected = self.active_tab == ActiveTab::Settings;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_settings_icon(
                        ui,
                        15.0,
                        if set_selected {
                            egui::Color32::from_rgb(250, 204, 21)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        },
                    );
                    ui.selectable_value(&mut self.active_tab, ActiveTab::Settings, "Settings");
                });

                let about_selected = self.active_tab == ActiveTab::About;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icons::draw_info_icon(
                        ui,
                        15.0,
                        if about_selected {
                            egui::Color32::from_rgb(56, 189, 248)
                        } else {
                            egui::Color32::LIGHT_GRAY
                        },
                    );
                    ui.selectable_value(&mut self.active_tab, ActiveTab::About, "About");
                });
            });
            ui.add_space(4.0);
        });

        // Optional status footer (aligned with 50px horizontal padding)
        if let Some((msg, _)) = &self.status_message {
            let status_frame = egui::Frame::side_top_panel(&ctx.style()).inner_margin(
                egui::Margin {
                    left: 50.0,
                    right: 50.0,
                    top: 6.0,
                    bottom: 10.0,
                },
            );
            egui::TopBottomPanel::bottom("status_bar")
                .frame(status_frame)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(msg)
                            .small()
                            .color(egui::Color32::from_rgb(125, 211, 252)),
                    );
                });
        }

        // Main Workspace: zero panel margin so scrollbars sit flush at the right window edge,
        // with 50px left/right content padding and 0 bottom padding.
        let central_frame =
            egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::ZERO);
        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ctx, |ui| {
                // Whenever the user switches to the Network tab, automatically trigger an active
                // background Wi-Fi scan (respecting the 3s throttle) so nearby APs appear immediately.
                if self.active_tab == ActiveTab::Network && self.prev_active_tab != ActiveTab::Network
                {
                    if self.can_trigger_active_scan() {
                        self.trigger_network_diag_scan(true);
                    }
                }
                self.prev_active_tab = self.active_tab;

                if self.active_tab != ActiveTab::NetworkInfo {
                    self.revealed_wifi_password = None;
                }

                if self.active_tab == ActiveTab::Settings {
                    settings::render_settings(self, ui);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt(("main_page_scroll", self.active_tab as u8))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .inner_margin(egui::Margin {
                                    left: 50.0,
                                    right: 50.0,
                                    top: 18.0,
                                    bottom: 0.0,
                                })
                                .show(ui, |ui| match self.active_tab {
                                    ActiveTab::Dashboard => dashboard::render_dashboard(self, ui),
                                    ActiveTab::SpeedTest => speed_test::render_speed_test(self, ui),
                                    ActiveTab::Network => {
                                        network_section::render_network_section(self, ui)
                                    }
                                    ActiveTab::NetworkInfo => {
                                        dashboard::render_network_info(self, ui)
                                    }
                                    ActiveTab::History => dashboard::render_history(self, ui),
                                    ActiveTab::AboutSystem => {
                                        about_system::render_about_system(self, ui)
                                    }
                                    ActiveTab::About => about::render_about(self, ui),
                                    ActiveTab::Settings => unreachable!(),
                                });
                        });
                }
            });
    }
}

/// Apply the user's chosen Windows UI font to the Dashboard & Settings window,
/// keeping Segoe UI & Segoe UI Symbol as fallbacks so Unicode arrows/symbols always render cleanly.
pub fn apply_ui_font(ctx: &egui::Context, font_family: &str) {
    let mut fonts = egui::FontDefinitions::default();

    // 1. User-selected primary UI font
    if let Some(path) = find_windows_font_file(font_family) {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert("user_ui_font".to_owned(), egui::FontData::from_owned(bytes));
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.insert(0, "user_ui_font".to_owned());
            }
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                fam.insert(0, "user_ui_font".to_owned());
            }
        }
    }

    // 2. Windows native Segoe UI & Segoe UI Symbol fallbacks for arrows and glyphs
    let fallbacks = [
        ("segoe_ui", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("segoe_sym", "C:\\Windows\\Fonts\\seguisym.ttf"),
    ];

    for (name, path) in fallbacks {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(bytes));
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.push(name.to_owned());
            }
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                fam.push(name.to_owned());
            }
        }
    }

    // 3. Dedicated bold geometric brand/logo font (Century Gothic Bold -> Segoe UI Black -> Arial Black)
    let brand_candidates = [
        ("brand_gothic_bold", "C:\\Windows\\Fonts\\GOTHICB.TTF"),
        ("brand_segoe_black", "C:\\Windows\\Fonts\\seguibl.ttf"),
        ("brand_arial_black", "C:\\Windows\\Fonts\\ariblk.ttf"),
    ];
    let mut brand_chain: Vec<String> = Vec::new();
    for (name, path) in brand_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(bytes));
            brand_chain.push(name.to_owned());
            break;
        }
    }
    if let Some(prop) = fonts.families.get(&egui::FontFamily::Proportional) {
        brand_chain.extend(prop.iter().cloned());
    }
    fonts.families.insert(
        egui::FontFamily::Name("brand_logo".into()),
        brand_chain,
    );

    ctx.set_fonts(fonts);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiRendererMode {
    WgpuAuto,
    WgpuWarp,
    Glow,
}

pub fn run_ui_window(tab: &str, mode: UiRendererMode) -> Result<(), String> {
    let initial_tab = match tab {
        "settings" => ActiveTab::Settings,
        "history" => ActiveTab::History,
        "speedtest" => ActiveTab::SpeedTest,
        "network" => ActiveTab::Network,
        "system" => ActiveTab::AboutSystem,
        "about" => ActiveTab::About,
        _ => ActiveTab::Dashboard,
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(UI_WINDOW_TITLE)
        .with_inner_size([1060.0, 760.0])
        .with_min_inner_size([560.0, 480.0]);

    if let Some((rgba, width, height)) = load_app_icon_rgba(64) {
        viewport = viewport.with_icon(Arc::new(egui::IconData {
            rgba,
            width,
            height,
        }));
    }

    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    wgpu_options.device_descriptor = Arc::new(|adapter| eframe::wgpu::DeviceDescriptor {
        label: Some("system-pulse wgpu device"),
        required_features: eframe::wgpu::Features::default(),
        required_limits: eframe::wgpu::Limits::downlevel_defaults()
            .using_resolution(adapter.limits()),
        memory_hints: eframe::wgpu::MemoryHints::default(),
    });

    let renderer = match mode {
        UiRendererMode::WgpuAuto => {
            wgpu_options.supported_backends =
                eframe::wgpu::Backends::DX12 | eframe::wgpu::Backends::VULKAN;
            wgpu_options.power_preference = eframe::wgpu::PowerPreference::LowPower;
            eframe::Renderer::Wgpu
        }
        UiRendererMode::WgpuWarp => {
            // Force Windows 10/11 built-in DirectX 12 software renderer (Microsoft Basic Render Driver)
            // so PCs without DX12 or OpenGL 3.2+ hardware GPUs still render smoothly.
            std::env::set_var("WGPU_ADAPTER_NAME", "Microsoft Basic Render Driver");
            wgpu_options.supported_backends = eframe::wgpu::Backends::DX12;
            wgpu_options.power_preference = eframe::wgpu::PowerPreference::LowPower;
            wgpu_options.present_mode = eframe::wgpu::PresentMode::Fifo;
            eframe::Renderer::Wgpu
        }
        UiRendererMode::Glow => eframe::Renderer::Glow,
    };

    let options = eframe::NativeOptions {
        viewport,
        renderer,
        wgpu_options,
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        ..Default::default()
    };

    eframe::run_native(
        UI_WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            let cfg = AppConfig::load();
            apply_ui_font(&cc.egui_ctx, &cfg.general.ui_font_family);
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(UiApp::new(&cc.egui_ctx, initial_tab)))
        }),
    )
    .map_err(|e| format!("Failed to launch Internet Speed Indicator UI ({mode:?}): {e}"))
}

/// Reconcile in-memory unsaved bytes against newly flushed SQLite totals so nothing is
/// double-counted when the background daemon commits to disk.
pub fn reconcile_flushed_bytes(prev_db: u64, new_db: u64, unsaved: u64) -> u64 {
    let flushed = new_db.saturating_sub(prev_db);
    unsaved.saturating_sub(flushed)
}

/// Overlay unsaved live byte deltas onto SQLite snapshot views for today's summaries,
/// hourly bars, daily/monthly charts, and Historical Daily Records.
#[allow(clippy::too_many_arguments)]
pub fn apply_live_deltas(
    live_date: &str,
    unsaved_up: u64,
    unsaved_down: u64,
    unsaved_hourly: &[(u64, u64); 24],
    summary: &mut UsageSummary,
    hourly: &mut [HourlyRecord],
    daily_7: &mut [DailyRecord],
    daily_30: &mut [DailyRecord],
    monthly: &mut Vec<MonthlyRecord>,
    all_records: &mut Vec<DailyRecord>,
) {
    // Summaries: today is included in week, month, year, and all-time
    for totals in [
        &mut summary.today,
        &mut summary.week,
        &mut summary.month,
        &mut summary.year,
        &mut summary.all_time,
    ] {
        totals.upload_bytes = totals.upload_bytes.saturating_add(unsaved_up);
        totals.download_bytes = totals.download_bytes.saturating_add(unsaved_down);
    }

    // Hourly bars
    for (h, &(u, d)) in unsaved_hourly.iter().enumerate() {
        if let Some(slot) = hourly.get_mut(h) {
            slot.upload_bytes = slot.upload_bytes.saturating_add(u);
            slot.download_bytes = slot.download_bytes.saturating_add(d);
        }
    }

    // Daily bar charts (7-day & 30-day)
    for r in daily_7.iter_mut() {
        if r.date == live_date {
            r.upload_bytes = r.upload_bytes.saturating_add(unsaved_up);
            r.download_bytes = r.download_bytes.saturating_add(unsaved_down);
        }
    }
    for r in daily_30.iter_mut() {
        if r.date == live_date {
            r.upload_bytes = r.upload_bytes.saturating_add(unsaved_up);
            r.download_bytes = r.download_bytes.saturating_add(unsaved_down);
        }
    }

    // Monthly bar chart
    if let Some(month_key) = live_date.get(0..7) {
        if let Some(m) = monthly.iter_mut().find(|m| m.month == month_key) {
            m.upload_bytes = m.upload_bytes.saturating_add(unsaved_up);
            m.download_bytes = m.download_bytes.saturating_add(unsaved_down);
        } else {
            monthly.push(MonthlyRecord {
                month: month_key.to_string(),
                upload_bytes: unsaved_up,
                download_bytes: unsaved_down,
            });
        }
    }

    // Historical Daily Records (newest first): ensure today's row always exists
    if let Some(first) = all_records.first_mut() {
        if first.date == live_date {
            first.upload_bytes = first.upload_bytes.saturating_add(unsaved_up);
            first.download_bytes = first.download_bytes.saturating_add(unsaved_down);
            return;
        }
    }
    all_records.insert(
        0,
        DailyRecord {
            date: live_date.to_string(),
            upload_bytes: unsaved_up,
            download_bytes: unsaved_down,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reconcile_flushed_bytes_no_double_count() {
        // Partial flush: DB gained 30 of 50 unsaved -> 20 remain unsaved
        assert_eq!(reconcile_flushed_bytes(100, 130, 50), 20);
        // Exact flush: DB gained all 50 -> 0 remain
        assert_eq!(reconcile_flushed_bytes(100, 150, 50), 0);
        // Daemon flushed extra bytes buffered earlier -> clamp to 0
        assert_eq!(reconcile_flushed_bytes(100, 170, 50), 0);
        // No flush yet -> unsaved untouched
        assert_eq!(reconcile_flushed_bytes(100, 100, 50), 50);
    }

    #[test]
    fn test_apply_live_deltas_updates_existing_and_creates_new_day() {
        let mut summary = UsageSummary {
            today: crate::storage::database::UsageTotals {
                upload_bytes: 100,
                download_bytes: 200,
            },
            week: crate::storage::database::UsageTotals {
                upload_bytes: 100,
                download_bytes: 200,
            },
            month: crate::storage::database::UsageTotals {
                upload_bytes: 100,
                download_bytes: 200,
            },
            year: crate::storage::database::UsageTotals {
                upload_bytes: 100,
                download_bytes: 200,
            },
            all_time: crate::storage::database::UsageTotals {
                upload_bytes: 1000,
                download_bytes: 2000,
            },
        };
        let mut hourly: Vec<HourlyRecord> = (0..24)
            .map(|h| HourlyRecord {
                hour: h,
                upload_bytes: 0,
                download_bytes: 0,
            })
            .collect();
        let mut daily_7 = vec![DailyRecord {
            date: "2027-01-01".to_string(),
            upload_bytes: 100,
            download_bytes: 200,
        }];
        let mut daily_30 = daily_7.clone();
        let mut monthly = vec![MonthlyRecord {
            month: "2027-01".to_string(),
            upload_bytes: 100,
            download_bytes: 200,
        }];
        let mut all_records = vec![DailyRecord {
            date: "2026-12-31".to_string(),
            upload_bytes: 900,
            download_bytes: 1800,
        }];

        let mut unsaved_hourly = [(0u64, 0u64); 24];
        unsaved_hourly[14] = (25, 75);

        apply_live_deltas(
            "2027-01-01",
            25,
            75,
            &unsaved_hourly,
            &mut summary,
            &mut hourly,
            &mut daily_7,
            &mut daily_30,
            &mut monthly,
            &mut all_records,
        );

        assert_eq!(summary.today.upload_bytes, 125);
        assert_eq!(summary.today.download_bytes, 275);
        assert_eq!(summary.all_time.upload_bytes, 1025);
        assert_eq!(summary.all_time.download_bytes, 2075);
        assert_eq!(hourly[14].upload_bytes, 25);
        assert_eq!(hourly[14].download_bytes, 75);
        assert_eq!(daily_7[0].upload_bytes, 125);
        assert_eq!(daily_7[0].download_bytes, 275);
        assert_eq!(monthly[0].upload_bytes, 125);
        assert_eq!(monthly[0].download_bytes, 275);
        // Midnight rollover inserted new row for 2027-01-01 at index 0
        assert_eq!(all_records.len(), 2);
        assert_eq!(all_records[0].date, "2027-01-01");
        assert_eq!(all_records[0].upload_bytes, 25);
        assert_eq!(all_records[0].download_bytes, 75);
        assert_eq!(all_records[1].date, "2026-12-31");
    }
}
