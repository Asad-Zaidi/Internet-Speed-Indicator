use crate::network::speedtest::{
    fetch_server_list, run_speed_test_worker, SpeedTestEvent, SpeedTestPhase, SpeedTestServer,
};
use crate::storage::SpeedTestRecord;
use crate::ui::{icons, UiApp};
use egui::{Align2, Color32, FontId, Pos2, ProgressBar, RichText, Rounding, Sense, Shape, Stroke, Ui, Vec2};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// Adaptive speedometer ceiling tiers (in Mbps).
const SCALE_TIERS: [f64; 6] = [10.0, 50.0, 100.0, 500.0, 1000.0, 2500.0];

pub fn pick_adaptive_scale(speed_mbps: f64, current_max: f64) -> f64 {
    let needed = speed_mbps.max(0.0);
    for &tier in &SCALE_TIERS {
        if needed <= tier * 0.92 {
            return tier.max(current_max);
        }
    }
    2500.0
}

pub fn format_speed_mbps(mbps: f64) -> (String, &'static str) {
    if mbps >= 1000.0 {
        (format!("{:.2}", mbps / 1000.0), "Gbps")
    } else if mbps >= 100.0 {
        (format!("{:.1}", mbps), "Mbps")
    } else {
        (format!("{:.2}", mbps), "Mbps")
    }
}

pub struct SpeedTestUiState {
    pub phase: SpeedTestPhase,
    pub progress: f32,
    pub error_message: Option<String>,

    // Live & final metrics
    pub target_speed_mbps: f64,
    pub displayed_speed_mbps: f64,
    pub needle_velocity: f64,
    pub scale_max_mbps: f64,
    pub last_anim_frame: Instant,

    pub final_download_mbps: Option<f64>,
    pub final_upload_mbps: Option<f64>,
    pub final_ping_ms: Option<f64>,
    pub final_jitter_ms: Option<f64>,
    pub final_packet_loss_pct: Option<f64>,
    pub final_duration_secs: Option<f64>,

    // Server management
    pub auto_select_server: bool,
    pub servers: Vec<SpeedTestServer>,
    pub selected_server_idx: usize,
    pub servers_loading: bool,
    pub servers_rx: Option<mpsc::Receiver<Result<Vec<SpeedTestServer>, String>>>,

    // Worker channels
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub event_rx: Option<mpsc::Receiver<SpeedTestEvent>>,

    // Persistent history from SQLite
    pub history: Vec<SpeedTestRecord>,
}

impl Default for SpeedTestUiState {
    fn default() -> Self {
        Self {
            phase: SpeedTestPhase::Idle,
            progress: 0.0,
            error_message: None,
            target_speed_mbps: 0.0,
            displayed_speed_mbps: 0.0,
            needle_velocity: 0.0,
            scale_max_mbps: 100.0,
            last_anim_frame: Instant::now(),
            final_download_mbps: None,
            final_upload_mbps: None,
            final_ping_ms: None,
            final_jitter_ms: None,
            final_packet_loss_pct: None,
            final_duration_secs: None,
            auto_select_server: true,
            servers: vec![SpeedTestServer::cloudflare_default()],
            selected_server_idx: 0,
            servers_loading: false,
            servers_rx: None,
            cancel_flag: None,
            event_rx: None,
            history: Vec::new(),
        }
    }
}

impl SpeedTestUiState {
    pub fn selected_server(&self) -> SpeedTestServer {
        self.servers
            .get(self.selected_server_idx)
            .cloned()
            .unwrap_or_else(SpeedTestServer::cloudflare_default)
    }

    pub fn trigger_server_refresh(&mut self) {
        if self.servers_loading {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.servers_loading = true;
        self.servers_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(fetch_server_list());
        });
    }

    pub fn start_test(&mut self) {
        if self.phase.is_running() {
            return;
        }
        self.phase = SpeedTestPhase::Connecting;
        self.progress = 0.02;
        self.error_message = None;
        self.target_speed_mbps = 0.0;
        self.scale_max_mbps = 100.0;
        self.final_download_mbps = None;
        self.final_upload_mbps = None;
        self.final_ping_ms = None;
        self.final_jitter_ms = None;
        self.final_packet_loss_pct = None;
        self.final_duration_secs = None;

        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.cancel_flag = Some(Arc::clone(&cancel));
        self.event_rx = Some(rx);

        let chosen = self.selected_server();
        let auto_list = if self.auto_select_server && self.servers.len() > 1 {
            Some(self.servers.clone())
        } else {
            None
        };

        std::thread::spawn(move || {
            run_speed_test_worker(chosen, auto_list, cancel, tx);
        });
    }

    pub fn cancel_test(&mut self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Spring-damper physics step for smooth, natural automotive needle motion.
    pub fn step_needle_animation(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_anim_frame)
            .as_secs_f64()
            .clamp(0.001, 0.05);
        self.last_anim_frame = now;

        // Critically-damped spring constants for responsive, zero-overshoot motion
        let stiffness = 28.0;
        let damping = 10.5;
        let diff = self.target_speed_mbps - self.displayed_speed_mbps;
        let accel = stiffness * diff - damping * self.needle_velocity;
        self.needle_velocity += accel * dt;
        self.displayed_speed_mbps = (self.displayed_speed_mbps + self.needle_velocity * dt).max(0.0);

        if diff.abs() < 0.02 && self.needle_velocity.abs() < 0.05 {
            self.displayed_speed_mbps = self.target_speed_mbps;
            self.needle_velocity = 0.0;
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}

pub fn poll_speed_test_events(app: &mut UiApp) {
    // Poll server list refresh
    if let Some(rx) = &app.speed_test.servers_rx {
        if let Ok(res) = rx.try_recv() {
            app.speed_test.servers_loading = false;
            app.speed_test.servers_rx = None;
            match res {
                Ok(list) if !list.is_empty() => {
                    let prev_id = app.speed_test.selected_server().id;
                    app.speed_test.servers = list;
                    app.speed_test.selected_server_idx = app
                        .speed_test
                        .servers
                        .iter()
                        .position(|s| s.id == prev_id)
                        .unwrap_or(0);
                    app.set_status(format!(
                        "Loaded {} speed test servers.",
                        app.speed_test.servers.len()
                    ));
                }
                Ok(_) => {}
                Err(e) => app.set_status(format!("Server refresh failed: {e}")),
            }
        }
    }

    // Drain speed test worker events
    let mut events = Vec::new();
    if let Some(rx) = &app.speed_test.event_rx {
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
    }

    for ev in events {
        match ev {
            SpeedTestEvent::PhaseChanged { phase, progress } => {
                app.speed_test.phase = phase;
                app.speed_test.progress = progress;
                if matches!(phase, SpeedTestPhase::Ping | SpeedTestPhase::Jitter) {
                    app.speed_test.target_speed_mbps = 0.0;
                }
            }
            SpeedTestEvent::ServerResolved { server } => {
                if let Some(idx) = app
                    .speed_test
                    .servers
                    .iter()
                    .position(|s| s.id == server.id)
                {
                    app.speed_test.servers[idx] = server;
                    app.speed_test.selected_server_idx = idx;
                } else {
                    app.speed_test.servers.insert(0, server);
                    app.speed_test.selected_server_idx = 0;
                }
            }
            SpeedTestEvent::PingMeasured { ping_ms, jitter_ms } => {
                app.speed_test.final_ping_ms = Some(ping_ms);
                app.speed_test.final_jitter_ms = Some(jitter_ms);
            }
            SpeedTestEvent::LiveSpeed {
                phase,
                mbps,
                progress,
            } => {
                app.speed_test.phase = phase;
                app.speed_test.progress = progress;
                app.speed_test.target_speed_mbps = mbps;
                app.speed_test.scale_max_mbps =
                    pick_adaptive_scale(mbps, app.speed_test.scale_max_mbps);
            }
            SpeedTestEvent::Completed {
                download_mbps,
                upload_mbps,
                ping_ms,
                jitter_ms,
                packet_loss_pct,
                duration_secs,
                server,
                timestamp,
            } => {
                app.speed_test.phase = SpeedTestPhase::Completed;
                app.speed_test.progress = 1.0;
                app.speed_test.final_download_mbps = Some(download_mbps);
                app.speed_test.final_upload_mbps = Some(upload_mbps);
                app.speed_test.final_ping_ms = Some(ping_ms);
                app.speed_test.final_jitter_ms = Some(jitter_ms);
                app.speed_test.final_packet_loss_pct = packet_loss_pct;
                app.speed_test.final_duration_secs = Some(duration_secs);
                app.speed_test.target_speed_mbps = 0.0;
                app.speed_test.scale_max_mbps =
                    pick_adaptive_scale(download_mbps.max(upload_mbps), app.speed_test.scale_max_mbps);
                app.speed_test.event_rx = None;
                app.speed_test.cancel_flag = None;

                let rec = SpeedTestRecord {
                    id: 0,
                    timestamp,
                    download_mbps,
                    upload_mbps,
                    ping_ms,
                    jitter_ms,
                    packet_loss_pct,
                    server_name: server.name.clone(),
                    server_location: server.location.clone(),
                    adapter_name: app.active_adapter_name.clone(),
                    duration_secs,
                };
                if let Some(db) = &app.db {
                    let _ = db.insert_speed_test(&rec);
                    app.speed_test.history = db.query_speed_tests(50);
                }
                app.set_status("Speed test completed and saved to history.");
            }
            SpeedTestEvent::Cancelled => {
                app.speed_test.phase = SpeedTestPhase::Cancelled;
                app.speed_test.progress = 0.0;
                app.speed_test.target_speed_mbps = 0.0;
                app.speed_test.event_rx = None;
                app.speed_test.cancel_flag = None;
                app.set_status("Speed test cancelled.");
            }
            SpeedTestEvent::Error(msg) => {
                app.speed_test.phase = SpeedTestPhase::Error;
                app.speed_test.progress = 0.0;
                app.speed_test.target_speed_mbps = 0.0;
                app.speed_test.error_message = Some(msg);
                app.speed_test.event_rx = None;
                app.speed_test.cancel_flag = None;
            }
        }
    }
}

struct GaugePalette {
    card_bg: Color32,
    border: Color32,
    dial_outer: Color32,
    dial_face: Color32,
    dial_inner_ring: Color32,
    tick_major: Color32,
    tick_minor: Color32,
    label_text: Color32,
    value_text: Color32,
    muted_text: Color32,
    needle_body: Color32,
    pivot_outer: Color32,
    pivot_inner: Color32,
}

impl GaugePalette {
    fn from_ui(ui: &Ui) -> Self {
        if ui.visuals().dark_mode {
            Self {
                card_bg: Color32::from_rgb(28, 32, 42),
                border: Color32::from_rgb(48, 56, 72),
                dial_outer: Color32::from_rgb(38, 44, 58),
                dial_face: Color32::from_rgb(18, 21, 29),
                dial_inner_ring: Color32::from_rgb(32, 37, 48),
                tick_major: Color32::from_rgb(226, 232, 240),
                tick_minor: Color32::from_rgb(100, 112, 132),
                label_text: Color32::from_rgb(203, 213, 225),
                value_text: Color32::WHITE,
                muted_text: Color32::from_rgb(148, 163, 184),
                needle_body: Color32::from_rgb(248, 113, 113),
                pivot_outer: Color32::from_rgb(71, 85, 105),
                pivot_inner: Color32::from_rgb(226, 232, 240),
            }
        } else {
            Self {
                card_bg: Color32::from_rgb(246, 248, 252),
                border: Color32::from_rgb(203, 213, 225),
                dial_outer: Color32::from_rgb(215, 222, 232),
                dial_face: Color32::from_rgb(252, 253, 255),
                dial_inner_ring: Color32::from_rgb(226, 232, 240),
                tick_major: Color32::from_rgb(30, 41, 59),
                tick_minor: Color32::from_rgb(148, 163, 184),
                label_text: Color32::from_rgb(51, 65, 85),
                value_text: Color32::from_rgb(15, 23, 42),
                muted_text: Color32::from_rgb(100, 116, 139),
                needle_body: Color32::from_rgb(220, 38, 38),
                pivot_outer: Color32::from_rgb(100, 116, 139),
                pivot_inner: Color32::from_rgb(30, 41, 59),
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
}

fn draw_arc_polyline(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    segments: usize,
    stroke: Stroke,
) {
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = start_rad + (end_rad - start_rad) * t;
        pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    painter.add(Shape::line(pts, stroke));
}

/// Custom automotive-inspired analog speedometer gauge rendered with `egui::Painter`.
fn draw_analog_speedometer(
    ui: &mut Ui,
    pal: &GaugePalette,
    speed_mbps: f64,
    max_mbps: f64,
    phase: SpeedTestPhase,
) {
    let s = (ui.available_width() / 360.0).clamp(0.72, 1.0);
    let gauge_size = Vec2::new(340.0 * s, 275.0 * s);
    let (rect, _) = ui.allocate_exact_size(gauge_size, Sense::hover());
    let p = ui.painter_at(rect);

    let center = Pos2::new(rect.center().x, rect.top() + 158.0 * s);
    let r_outer = 142.0_f32 * s;
    let r_dial = 132.0_f32 * s;
    let r_zone = 122.0_f32 * s;
    let r_tick_outer = 118.0_f32 * s;
    let r_label = 90.0_f32 * s;

    // 240-degree sweep: from 150 deg (bottom-left) clockwise to 390 deg (bottom-right)
    // In screen coordinates (+x right, +y down), 150 deg is bottom-left, 270 deg is top, 390 deg is bottom-right.
    let start_deg = 150.0_f32;
    let sweep_deg = 240.0_f32;
    let to_rad = |deg: f32| deg * PI / 180.0;

    // 1. Subtle drop shadow & brushed metallic bezel
    p.circle_filled(
        Pos2::new(center.x, center.y + 4.0),
        r_outer + 3.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 75),
    );
    p.circle_filled(center, r_outer, pal.dial_outer);
    p.circle_stroke(
        center,
        r_outer,
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );

    // 2. Instrument dial face + inner recessed depth rings
    p.circle_filled(center, r_dial, pal.dial_face);
    p.circle_stroke(center, r_dial, Stroke::new(2.0_f32, pal.dial_inner_ring));
    p.circle_stroke(
        center,
        r_dial - 4.0,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 60)),
    );

    // 3. Colored performance zone tracks (Low = muted red, Medium = amber, High = green)
    let zone_red = Color32::from_rgba_unmultiplied(220, 76, 76, 130);
    let zone_amber = Color32::from_rgba_unmultiplied(234, 179, 8, 135);
    let zone_green = Color32::from_rgba_unmultiplied(34, 197, 94, 145);

    draw_arc_polyline(
        &p,
        center,
        r_zone,
        to_rad(start_deg),
        to_rad(start_deg + sweep_deg * 0.25),
        18,
        Stroke::new(5.0_f32, zone_red),
    );
    draw_arc_polyline(
        &p,
        center,
        r_zone,
        to_rad(start_deg + sweep_deg * 0.25),
        to_rad(start_deg + sweep_deg * 0.60),
        24,
        Stroke::new(5.0_f32, zone_amber),
    );
    draw_arc_polyline(
        &p,
        center,
        r_zone,
        to_rad(start_deg + sweep_deg * 0.60),
        to_rad(start_deg + sweep_deg),
        28,
        Stroke::new(5.0_f32, zone_green),
    );

    // 4. Illuminated active sweep trail behind needle
    let frac = (speed_mbps / max_mbps.max(1.0)).clamp(0.0, 1.0) as f32;
    let needle_deg = start_deg + sweep_deg * frac;
    if frac > 0.004 {
        let trail_col = match phase {
            SpeedTestPhase::Upload => Color32::from_rgb(56, 189, 248),
            _ => {
                if frac < 0.25 {
                    Color32::from_rgb(248, 113, 113)
                } else if frac < 0.60 {
                    Color32::from_rgb(250, 204, 21)
                } else {
                    Color32::from_rgb(74, 222, 128)
                }
            }
        };
        draw_arc_polyline(
            &p,
            center,
            r_zone,
            to_rad(start_deg),
            to_rad(needle_deg),
            ((frac * 60.0) as usize).max(4),
            Stroke::new(5.5_f32, trail_col),
        );
    }

    // 5. Major & minor tick marks + numeric scale labels
    let major_divisions = 10usize;
    let minor_per_major = 4usize;
    let total_ticks = major_divisions * minor_per_major;

    for i in 0..=total_ticks {
        let t = i as f32 / total_ticks as f32;
        let deg = start_deg + sweep_deg * t;
        let rad = to_rad(deg);
        let dir = Vec2::new(rad.cos(), rad.sin());
        let is_major = i % minor_per_major == 0;

        let inner_r = if is_major {
            r_tick_outer - 13.0
        } else {
            r_tick_outer - 6.5
        };
        let stroke = if is_major {
            Stroke::new(2.0_f32, pal.tick_major)
        } else {
            Stroke::new(1.0_f32, pal.tick_minor)
        };
        p.line_segment(
            [center + dir * inner_r, center + dir * r_tick_outer],
            stroke,
        );

        if is_major {
            let val = max_mbps * (t as f64);
            let lbl = if val >= 1000.0 {
                if (val % 1000.0).abs() < 0.5 {
                    format!("{}G", (val / 1000.0).round() as u32)
                } else {
                    format!("{:.1}G", val / 1000.0)
                }
            } else {
                format!("{}", val.round() as u32)
            };
            let pos = center + dir * r_label;
            p.text(
                pos,
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(11.5),
                pal.label_text,
            );
        }
    }

    // 6. Tapered Automotive Needle + Drop Shadow
    let needle_rad = to_rad(needle_deg);
    let forward = Vec2::new(needle_rad.cos(), needle_rad.sin());
    let perp = Vec2::new(-needle_rad.sin(), needle_rad.cos());

    let tip = center + forward * (r_tick_outer - 8.0);
    let tail = center - forward * 22.0;
    let base_l = center + perp * 4.5;
    let base_r = center - perp * 4.5;
    let tip_l = tip + perp * 0.9;
    let tip_r = tip - perp * 0.9;

    // Shadow offset
    let sh = Vec2::new(0.0, 3.0);
    p.add(Shape::convex_polygon(
        vec![tail + sh, base_l + sh, tip_l + sh, tip_r + sh, base_r + sh],
        Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        Stroke::NONE,
    ));

    let needle_col = match phase {
        SpeedTestPhase::Upload => Color32::from_rgb(56, 189, 248),
        SpeedTestPhase::Download => Color32::from_rgb(74, 222, 128),
        _ => pal.needle_body,
    };
    p.add(Shape::convex_polygon(
        vec![tail, base_l, tip_l, tip_r, base_r],
        needle_col,
        Stroke::NONE,
    ));

    // 7. Layered metallic central pivot cap
    p.circle_filled(center, 11.5, pal.pivot_outer);
    p.circle_stroke(
        center,
        11.5,
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)),
    );
    p.circle_filled(center, 5.5, pal.pivot_inner);

    // 8. Digital Speed Readout inside lower dial aperture
    let (val_str, unit_str) = format_speed_mbps(speed_mbps);
    p.text(
        Pos2::new(center.x, center.y + 52.0 * s),
        Align2::CENTER_CENTER,
        val_str,
        FontId::proportional(32.0 * s),
        pal.value_text,
    );
    p.text(
        Pos2::new(center.x, center.y + 78.0 * s),
        Align2::CENTER_CENTER,
        unit_str,
        FontId::proportional(13.0 * s),
        pal.muted_text,
    );

    // Phase subtitle pill inside upper dial
    let phase_tag = match phase {
        SpeedTestPhase::Download => "DOWNLOAD",
        SpeedTestPhase::Upload => "UPLOAD",
        SpeedTestPhase::Ping => "PING",
        SpeedTestPhase::Jitter => "JITTER",
        SpeedTestPhase::Connecting => "CONNECTING",
        SpeedTestPhase::Completed => "COMPLETE",
        SpeedTestPhase::Cancelled => "CANCELLED",
        SpeedTestPhase::Error => "ERROR",
        SpeedTestPhase::Idle => "READY",
    };
    p.text(
        Pos2::new(center.x, center.y - 36.0 * s),
        Align2::CENTER_CENTER,
        phase_tag,
        FontId::proportional(10.5 * s),
        pal.muted_text,
    );
}

pub fn render_speed_test(app: &mut UiApp, ui: &mut Ui) {
    // Load history from SQLite on first visit
    if app.speed_test.history.is_empty() {
        if let Some(db) = &app.db {
            app.speed_test.history = db.query_speed_tests(50);
        }
    }

    // Advance smooth needle physics
    app.speed_test.step_needle_animation(ui.ctx());
    if app.speed_test.phase.is_running() {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }

    let pal = GaugePalette::from_ui(ui);

    // Header: Title + Connection Status + Selected Server summary
    ui.horizontal(|ui| {
            ui.label(
                RichText::new("Internet Speed Test")
                    .size(18.0)
                    .strong()
                    .color(pal.value_text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (col, txt) = if app.is_connected {
                    (Color32::from_rgb(74, 222, 128), format!("Online ({})", app.active_adapter_name))
                } else {
                    (Color32::from_rgb(248, 113, 113), "Offline".to_string())
                };
                ui.label(RichText::new(txt).small().strong().color(col));
                icons::draw_status_dot(ui, 10.0, col);
            });
        });

        ui.add_space(6.0);

        // Server Selection Card
        pal.card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let sel_srv = app.speed_test.selected_server();
            let is_running = app.speed_test.phase.is_running();

            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Test Server:").strong().color(pal.muted_text));
                ui.add_enabled_ui(!is_running, |ui| {
                    ui.checkbox(&mut app.speed_test.auto_select_server, "Auto-select (lowest latency)");

                    egui::ComboBox::from_id_salt("speedtest_server_combo")
                        .selected_text(format!("{} — {}", sel_srv.name, sel_srv.location))
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for (i, s) in app.speed_test.servers.iter().enumerate() {
                                let ping_tag = s
                                    .measured_ping_ms
                                    .map(|p| format!(" ({p:.0} ms)"))
                                    .unwrap_or_default();
                                let lbl = format!("{} — {}{}", s.name, s.location, ping_tag);
                                if ui
                                    .selectable_value(
                                        &mut app.speed_test.selected_server_idx,
                                        i,
                                        lbl,
                                    )
                                    .changed()
                                {
                                    app.speed_test.auto_select_server = false;
                                }
                            }
                        });

                    if ui
                        .add_enabled(
                            !app.speed_test.servers_loading,
                            egui::Button::new(if app.speed_test.servers_loading {
                                "Refreshing..."
                            } else {
                                "Refresh Servers"
                            }),
                        )
                        .clicked()
                    {
                        app.speed_test.trigger_server_refresh();
                    }
                });
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Provider: {}   •   Location: {}   •   Host: {}",
                        sel_srv.provider, sel_srv.location, sel_srv.hostname
                    ))
                    .small()
                    .color(pal.muted_text),
                );
                if let Some(p) = sel_srv.measured_ping_ms {
                    ui.label(
                        RichText::new(format!("   •   Est. Ping: {p:.1} ms"))
                            .small()
                            .color(Color32::from_rgb(74, 222, 128)),
                    );
                }
            });
        });

        ui.add_space(10.0);

        // Centerpiece: Analog Speedometer Card + Controls
        pal.card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                draw_analog_speedometer(
                    ui,
                    &pal,
                    app.speed_test.displayed_speed_mbps,
                    app.speed_test.scale_max_mbps,
                    app.speed_test.phase,
                );

                ui.add_space(4.0);

                // Phase status & progress bar
                let phase_col = match app.speed_test.phase {
                    SpeedTestPhase::Completed => Color32::from_rgb(74, 222, 128),
                    SpeedTestPhase::Error => Color32::from_rgb(248, 113, 113),
                    SpeedTestPhase::Cancelled => Color32::from_rgb(250, 204, 21),
                    _ => pal.muted_text,
                };
                ui.label(
                    RichText::new(app.speed_test.phase.label())
                        .strong()
                        .color(phase_col),
                );

                if app.speed_test.phase.is_running() {
                    ui.add_space(4.0);
                    ui.add(
                        ProgressBar::new(app.speed_test.progress)
                            .desired_width(ui.available_width().min(320.0))
                            .desired_height(6.0)
                            .fill(Color32::from_rgb(56, 189, 248)),
                    );
                }

                if let Some(err) = &app.speed_test.error_message {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).small().color(Color32::from_rgb(248, 113, 113)));
                }

                ui.add_space(10.0);

                // Prominent Start / Cancel Button
                if app.speed_test.phase.is_running() {
                    let cancel_btn = egui::Button::new(
                        RichText::new("CANCEL TEST").strong().size(14.0).color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(185, 28, 28))
                    .min_size(Vec2::new(200.0, 38.0))
                    .rounding(Rounding::same(8.0));
                    if ui.add(cancel_btn).clicked() {
                        app.speed_test.cancel_test();
                    }
                } else {
                    let btn_label = if app.speed_test.phase == SpeedTestPhase::Completed {
                        "RUN TEST AGAIN"
                    } else {
                        "START SPEED TEST"
                    };
                    let start_btn = egui::Button::new(
                        RichText::new(btn_label).strong().size(14.0).color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(22, 163, 74))
                    .min_size(Vec2::new(210.0, 38.0))
                    .rounding(Rounding::same(8.0));
                    if ui.add_enabled(app.is_connected, start_btn).clicked() {
                        app.speed_test.start_test();
                    }
                }

                ui.add_space(4.0);
            });
        });

        ui.add_space(10.0);

        // Three Result Cards: Download | Upload | Ping (3 columns on wide, stacked on narrow)
        let draw_dl_card = |ui: &mut Ui| {
            pal.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let green = Color32::from_rgb(74, 222, 128);
                ui.horizontal(|ui| {
                    icons::draw_download_arrow(ui, 15.0, green);
                    ui.label(RichText::new("DOWNLOAD").small().strong().color(pal.muted_text));
                });
                let (v, u) = app
                    .speed_test
                    .final_download_mbps
                    .map(format_speed_mbps)
                    .unwrap_or_else(|| ("—".to_string(), "Mbps"));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(v).size(24.0).strong().color(green));
                    ui.label(RichText::new(u).small().color(pal.muted_text));
                });
            });
        };
        let draw_ul_card = |ui: &mut Ui| {
            pal.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let blue = Color32::from_rgb(56, 189, 248);
                ui.horizontal(|ui| {
                    icons::draw_upload_arrow(ui, 15.0, blue);
                    ui.label(RichText::new("UPLOAD").small().strong().color(pal.muted_text));
                });
                let (v, u) = app
                    .speed_test
                    .final_upload_mbps
                    .map(format_speed_mbps)
                    .unwrap_or_else(|| ("—".to_string(), "Mbps"));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(v).size(24.0).strong().color(blue));
                    ui.label(RichText::new(u).small().color(pal.muted_text));
                });
            });
        };
        let draw_ping_card = |ui: &mut Ui| {
            pal.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let amber = Color32::from_rgb(250, 204, 21);
                ui.horizontal(|ui| {
                    icons::draw_dashboard_icon(ui, 15.0, amber);
                    ui.label(RichText::new("PING").small().strong().color(pal.muted_text));
                });
                let v = app
                    .speed_test
                    .final_ping_ms
                    .map(|p| format!("{p:.1}"))
                    .unwrap_or_else(|| "—".to_string());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(v).size(24.0).strong().color(amber));
                    ui.label(RichText::new("ms").small().color(pal.muted_text));
                });
            });
        };

        if ui.available_width() >= 540.0 {
            ui.columns(3, |cols| {
                draw_dl_card(&mut cols[0]);
                draw_ul_card(&mut cols[1]);
                draw_ping_card(&mut cols[2]);
            });
        } else {
            draw_dl_card(ui);
            ui.add_space(6.0);
            draw_ul_card(ui);
            ui.add_space(6.0);
            draw_ping_card(ui);
        }

        ui.add_space(8.0);

        // Secondary Metrics Strip: Jitter | Packet Loss | Test Duration
        pal.card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let jitter = app
                    .speed_test
                    .final_jitter_ms
                    .map(|j| format!("{j:.1} ms"))
                    .unwrap_or_else(|| "—".to_string());
                let loss = app
                    .speed_test
                    .final_packet_loss_pct
                    .map(|l| format!("{l:.1}%"))
                    .unwrap_or_else(|| "Not Available (TCP/HTTP)".to_string());
                let dur = app
                    .speed_test
                    .final_duration_secs
                    .map(|d| format!("{d:.1} s"))
                    .unwrap_or_else(|| "—".to_string());

                ui.label(RichText::new("Jitter:").color(pal.muted_text));
                ui.label(RichText::new(jitter).strong().color(pal.value_text));
                ui.add_space(16.0);

                ui.label(RichText::new("Packet Loss:").color(pal.muted_text));
                ui.label(RichText::new(loss).strong().color(pal.muted_text));
                ui.add_space(16.0);

                ui.label(RichText::new("Test Duration:").color(pal.muted_text));
                ui.label(RichText::new(dur).strong().color(pal.value_text));
            });
        });

        ui.add_space(10.0);

        // Test Results History Section
        pal.card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Test History")
                        .size(14.5)
                        .strong()
                        .color(pal.value_text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !app.speed_test.history.is_empty() && ui.small_button("Clear History").clicked()
                    {
                        if let Some(db) = &app.db {
                            let _ = db.clear_speed_tests();
                        }
                        app.speed_test.history.clear();
                        app.set_status("Cleared speed test history.");
                    }
                });
            });

            ui.add_space(6.0);

            if app.speed_test.history.is_empty() {
                ui.label(
                    RichText::new("No speed tests recorded yet. Run a test above to build your history.")
                        .color(pal.muted_text),
                );
                return;
            }

            // Summary KPIs: Best / Average Download & Upload
            let n = app.speed_test.history.len() as f64;
            let best_dl = app
                .speed_test
                .history
                .iter()
                .map(|r| r.download_mbps)
                .fold(0.0_f64, f64::max);
            let best_ul = app
                .speed_test
                .history
                .iter()
                .map(|r| r.upload_mbps)
                .fold(0.0_f64, f64::max);
            let avg_dl = app
                .speed_test
                .history
                .iter()
                .map(|r| r.download_mbps)
                .sum::<f64>()
                / n;
            let avg_ul = app
                .speed_test
                .history
                .iter()
                .map(|r| r.upload_mbps)
                .sum::<f64>()
                / n;

            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Best Download:").small().color(pal.muted_text));
                ui.label(
                    RichText::new(format!("{best_dl:.1} Mbps"))
                        .small()
                        .strong()
                        .color(Color32::from_rgb(74, 222, 128)),
                );
                ui.add_space(12.0);
                ui.label(RichText::new("Avg Download:").small().color(pal.muted_text));
                ui.label(
                    RichText::new(format!("{avg_dl:.1} Mbps"))
                        .small()
                        .strong()
                        .color(pal.value_text),
                );
                ui.add_space(16.0);
                ui.label(RichText::new("Best Upload:").small().color(pal.muted_text));
                ui.label(
                    RichText::new(format!("{best_ul:.1} Mbps"))
                        .small()
                        .strong()
                        .color(Color32::from_rgb(56, 189, 248)),
                );
                ui.add_space(12.0);
                ui.label(RichText::new("Avg Upload:").small().color(pal.muted_text));
                ui.label(
                    RichText::new(format!("{avg_ul:.1} Mbps"))
                        .small()
                        .strong()
                        .color(pal.value_text),
                );
            });

            ui.add_space(8.0);

            // Historical Results Chart (oldest -> newest left-to-right)
            let dl_pts: PlotPoints = app
                .speed_test
                .history
                .iter()
                .rev()
                .enumerate()
                .map(|(i, r)| [(i + 1) as f64, r.download_mbps])
                .collect();
            let ul_pts: PlotPoints = app
                .speed_test
                .history
                .iter()
                .rev()
                .enumerate()
                .map(|(i, r)| [(i + 1) as f64, r.upload_mbps])
                .collect();

            Plot::new("speed_test_history_plot")
                .height(130.0)
                .legend(Legend::default())
                .include_y(0.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .show(ui, |plot_ui| {
                    plot_ui.line(
                        Line::new(dl_pts)
                            .name("Download (Mbps)")
                            .color(Color32::from_rgb(74, 222, 128))
                            .width(2.0_f32),
                    );
                    plot_ui.line(
                        Line::new(ul_pts)
                            .name("Upload (Mbps)")
                            .color(Color32::from_rgb(56, 189, 248))
                            .width(2.0_f32),
                    );
                });

            ui.add_space(8.0);

            // Historical Records Table
            egui::ScrollArea::both()
                .id_salt("speed_test_history_table_scroll")
                .max_height(180.0)
                .show(ui, |ui| {
                    egui::Grid::new("speed_test_history_grid")
                        .num_columns(7)
                        .spacing([14.0, 4.0])
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Date & Time").strong().small());
                            ui.label(RichText::new("Download").strong().small());
                            ui.label(RichText::new("Upload").strong().small());
                            ui.label(RichText::new("Ping").strong().small());
                            ui.label(RichText::new("Jitter").strong().small());
                            ui.label(RichText::new("Server").strong().small());
                            ui.label(RichText::new("Adapter").strong().small());
                            ui.end_row();

                            for r in &app.speed_test.history {
                                ui.label(RichText::new(&r.timestamp).small());
                                ui.label(
                                    RichText::new(format!("{:.1} Mbps", r.download_mbps))
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(74, 222, 128)),
                                );
                                ui.label(
                                    RichText::new(format!("{:.1} Mbps", r.upload_mbps))
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(56, 189, 248)),
                                );
                                ui.label(RichText::new(format!("{:.1} ms", r.ping_ms)).small());
                                ui.label(RichText::new(format!("{:.1} ms", r.jitter_ms)).small());
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({})",
                                        r.server_name, r.server_location
                                    ))
                                    .small(),
                                );
                                ui.label(RichText::new(&r.adapter_name).small());
                                ui.end_row();
                            }
                        });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adaptive_scale_selection() {
        assert_eq!(pick_adaptive_scale(5.0, 10.0), 10.0);
        assert_eq!(pick_adaptive_scale(28.0, 10.0), 50.0);
        assert_eq!(pick_adaptive_scale(85.0, 50.0), 100.0);
        assert_eq!(pick_adaptive_scale(320.0, 100.0), 500.0);
        assert_eq!(pick_adaptive_scale(850.0, 100.0), 1000.0);
        assert_eq!(pick_adaptive_scale(1400.0, 1000.0), 2500.0);
    }

    #[test]
    fn test_format_speed_mbps_and_gbps() {
        assert_eq!(format_speed_mbps(42.346), ("42.35".to_string(), "Mbps"));
        assert_eq!(format_speed_mbps(245.67), ("245.7".to_string(), "Mbps"));
        assert_eq!(format_speed_mbps(1250.0), ("1.25".to_string(), "Gbps"));
    }
}
