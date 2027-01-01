use crate::network::adapter::AdapterKind;
use crate::network::wifi::WifiGeneration;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use std::f32::consts::PI;

/// Helper to draw a thick rounded-cap circular arc.
fn draw_rounded_arc(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    thickness: f32,
    color: Color32,
) {
    let steps = 14usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start_rad + (i as f32 / steps as f32) * (end_rad - start_rad);
        pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    p.add(egui::Shape::line(pts.clone(), Stroke::new(thickness, color)));
    // Smooth rounded caps at both ends
    let cap_r = thickness * 0.5;
    if let Some(&first) = pts.first() {
        p.circle_filled(first, cap_r, color);
    }
    if let Some(&last) = pts.last() {
        p.circle_filled(last, cap_r, color);
    }
}

/// Helper to draw a thick rounded-cap vertical arrow (down or up).
fn draw_thick_arrow(
    p: &egui::Painter,
    center: Pos2,
    half_len: f32,
    head_w: f32,
    thickness: f32,
    point_down: bool,
    color: Color32,
) {
    let cap_r = thickness * 0.5;
    let stroke = Stroke::new(thickness, color);
    let top = Pos2::new(center.x, center.y - half_len);
    let bot = Pos2::new(center.x, center.y + half_len);

    p.line_segment([top, bot], stroke);
    p.circle_filled(top, cap_r, color);
    p.circle_filled(bot, cap_r, color);

    if point_down {
        let left_wing = Pos2::new(center.x - head_w, bot.y - head_w * 0.95);
        let right_wing = Pos2::new(center.x + head_w, bot.y - head_w * 0.95);
        p.line_segment([left_wing, bot], stroke);
        p.line_segment([right_wing, bot], stroke);
        p.circle_filled(left_wing, cap_r, color);
        p.circle_filled(right_wing, cap_r, color);
    } else {
        let left_wing = Pos2::new(center.x - head_w, top.y + head_w * 0.95);
        let right_wing = Pos2::new(center.x + head_w, top.y + head_w * 0.95);
        p.line_segment([left_wing, top], stroke);
        p.line_segment([right_wing, top], stroke);
        p.circle_filled(left_wing, cap_r, color);
        p.circle_filled(right_wing, cap_r, color);
    }
}

/// Modern Wi-Fi icon with 3 bold rounded signal arcs + dot (dynamic signal bars & color),
/// top-right generation number (`4`, `5`, `6`, `6E`, `7`), and bottom-right staggered
/// live download (`↓`) and upload (`↑`) activity arrows.
pub fn draw_wifi_activity_icon(
    ui: &mut Ui,
    size: f32,
    connected: bool,
    signal_quality: u32,
    generation: Option<WifiGeneration>,
    downloading: bool,
    uploading: bool,
) {
    let base_w = size * 1.18;
    let gap = 1.0;
    let w = base_w + gap;
    let h = size;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();

    let inactive_col = Color32::from_rgba_unmultiplied(128, 136, 152, 85);
    let arc_center = Pos2::new(rect.left() + base_w * 0.35, rect.top() + h * 0.68);
    let arc_thickness = (size * 0.095).max(1.6);

    // Sweeps from upper-left (-136 deg) to upper-right (-56 deg) leaving clean space for the number
    let start_rad = -136.0_f32 * PI / 180.0;
    let end_rad = -56.0_f32 * PI / 180.0;

    if !connected {
        let red = Color32::from_rgb(248, 113, 113);
        p.circle_filled(arc_center, (size * 0.085).max(1.6), red);
        for &r in &[size * 0.22, size * 0.39, size * 0.56] {
            draw_rounded_arc(p, arc_center, r, start_rad, end_rad, arc_thickness, inactive_col);
        }
        p.line_segment(
            [
                Pos2::new(rect.left() + w * 0.12, rect.top() + h * 0.14),
                Pos2::new(rect.right() - w * 0.12, rect.bottom() - h * 0.14),
            ],
            Stroke::new((size * 0.10).max(1.6), red),
        );
        return;
    }

    let (active_col, bars) = signal_color_and_bars(signal_quality);

    // Bar 1: solid dot
    p.circle_filled(
        arc_center,
        (size * 0.085).max(1.6),
        if bars >= 1 { active_col } else { inactive_col },
    );

    // Bars 2, 3, 4: three bold rounded arcs
    let radii = [size * 0.22, size * 0.39, size * 0.56];
    for (idx, &r) in radii.iter().enumerate() {
        let bar_num = (idx + 2) as u8;
        let col = if bars >= bar_num {
            active_col
        } else {
            inactive_col
        };
        draw_rounded_arc(p, arc_center, r, start_rad, end_rad, arc_thickness, col);
    }

    // Top-right Wi-Fi generation number (4 / 5 / 6 / 6E / 7)
    if let Some(gen) = generation {
        let gen_txt = match gen {
            WifiGeneration::Wifi7 => Some("7"),
            WifiGeneration::Wifi6E => Some("6E"),
            WifiGeneration::Wifi6 => Some("6"),
            WifiGeneration::Wifi5 => Some("5"),
            WifiGeneration::Wifi4 => Some("4"),
            WifiGeneration::Legacy => None,
        };
        if let Some(lbl) = gen_txt {
            let font_sz = if lbl.len() > 1 {
                (size * 0.27).max(6.5)
            } else {
                (size * 0.35).max(7.5)
            };
            p.text(
                Pos2::new(rect.left() + base_w * 0.76 + gap, rect.top() + h * 0.26),
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(font_sz),
                active_col,
            );
        }
    }

    // Bottom-right staggered live activity arrows: ↓ (left/lower) and ↑ (right/higher)
    // Download active = green, Upload active = orange, Idle = solid light gray.
    let arrow_thick = (size * 0.056).max(1.1);
    let arrow_half = (size * 0.094).max(1.8);
    let arrow_head = (size * 0.068).max(1.35);

    let dl_active_col = Color32::from_rgb(74, 222, 128);
    let ul_active_col = Color32::from_rgb(251, 146, 60);
    let arrow_idle_col = if ui.visuals().dark_mode {
        Color32::from_rgb(176, 184, 196)
    } else {
        Color32::from_rgb(156, 163, 175)
    };

    let dl_col = if downloading {
        dl_active_col
    } else {
        arrow_idle_col
    };
    let ul_col = if uploading {
        ul_active_col
    } else {
        arrow_idle_col
    };

    draw_thick_arrow(
        p,
        Pos2::new(rect.left() + base_w * 0.63 + gap * 0.6 - 2.0, rect.top() + h * 0.76),
        arrow_half,
        arrow_head,
        arrow_thick,
        true,
        dl_col,
    );
    draw_thick_arrow(
        p,
        Pos2::new(rect.left() + base_w * 0.81 + gap * 0.8 - 2.0, rect.top() + h * 0.71),
        arrow_half,
        arrow_head,
        arrow_thick,
        false,
        ul_col,
    );
}

fn alloc_icon(ui: &mut Ui, size: f32) -> (Rect, &egui::Painter) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    (rect, ui.painter())
}

/// Crisp upward arrow icon for Upload Speed.
pub fn draw_upload_arrow(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let c = rect.center();
    let r = size * 0.38;
    let stroke = Stroke::new((size * 0.13).max(1.6), color);

    // Shaft
    p.line_segment([Pos2::new(c.x, c.y + r), Pos2::new(c.x, c.y - r * 0.85)], stroke);
    // Arrowhead
    let tip = Pos2::new(c.x, c.y - r);
    p.line_segment([Pos2::new(c.x - r * 0.72, c.y - r * 0.15), tip], stroke);
    p.line_segment([Pos2::new(c.x + r * 0.72, c.y - r * 0.15), tip], stroke);
}

/// Crisp downward arrow icon for Download Speed.
pub fn draw_download_arrow(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let c = rect.center();
    let r = size * 0.38;
    let stroke = Stroke::new((size * 0.13).max(1.6), color);

    // Shaft
    p.line_segment([Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r * 0.85)], stroke);
    // Arrowhead
    let tip = Pos2::new(c.x, c.y + r);
    p.line_segment([Pos2::new(c.x - r * 0.72, c.y + r * 0.15), tip], stroke);
    p.line_segment([Pos2::new(c.x + r * 0.72, c.y + r * 0.15), tip], stroke);
}

/// Speedometer / gauge icon for the Dashboard tab.
pub fn draw_dashboard_icon(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let c = Pos2::new(rect.center().x, rect.center().y + size * 0.12);
    let r = size * 0.40;
    let stroke = Stroke::new((size * 0.11).max(1.4), color);

    // Semicircular gauge arc
    let steps = 12;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let angle = PI + (i as f32 / steps as f32) * PI;
        pts.push(Pos2::new(c.x + r * angle.cos(), c.y + r * angle.sin()));
    }
    p.add(egui::Shape::line(pts, stroke));

    // Needle pointing up-right
    let needle_angle = -PI * 0.28;
    p.line_segment(
        [
            c,
            Pos2::new(
                c.x + r * 0.75 * needle_angle.cos(),
                c.y + r * 0.75 * needle_angle.sin(),
            ),
        ],
        stroke,
    );
    p.circle_filled(c, (size * 0.10).max(1.5), color);
}

/// Three-bar chart icon for Data Usage tab & usage summaries.
pub fn draw_data_usage_icon(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let left = rect.left() + size * 0.14;
    let bottom = rect.bottom() - size * 0.14;
    let bar_w = size * 0.19;
    let gap = size * 0.08;
    let heights = [size * 0.34, size * 0.68, size * 0.50];

    for (i, h) in heights.iter().enumerate() {
        let x0 = left + i as f32 * (bar_w + gap);
        let r = Rect::from_min_max(Pos2::new(x0, bottom - h), Pos2::new(x0 + bar_w, bottom));
        p.rect_filled(r, Rounding::same(1.5), color);
    }
}

/// Gear icon for the Settings tab.
pub fn draw_settings_icon(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let c = rect.center();
    let r_inner = size * 0.17;
    let r_outer = size * 0.32;
    let r_tooth = size * 0.42;
    let stroke = Stroke::new((size * 0.12).max(1.4), color);

    p.circle_stroke(c, r_outer * 0.88, stroke);
    p.circle_stroke(c, r_inner * 0.75, Stroke::new((size * 0.08).max(1.0), color));

    for i in 0..8 {
        let a = (i as f32) * PI / 4.0;
        let p0 = Pos2::new(c.x + r_outer * 0.85 * a.cos(), c.y + r_outer * 0.85 * a.sin());
        let p1 = Pos2::new(c.x + r_tooth * a.cos(), c.y + r_tooth * a.sin());
        p.line_segment([p0, p1], stroke);
    }
}

/// Map Wi-Fi signal quality (0..=100%) to `(color, active_bars 1..=4)`.
/// - > 80%: Green, 4 bars
/// - 60..=80%: Yellow, 3 bars
/// - 35..=59%: Orange, 2 bars
/// - 0..=34%: Red, 1 bar
pub fn signal_color_and_bars(signal_quality: u32) -> (Color32, u8) {
    if signal_quality > 80 {
        (Color32::from_rgb(74, 222, 128), 4) // Green
    } else if signal_quality >= 60 {
        (Color32::from_rgb(250, 204, 21), 3) // Yellow
    } else if signal_quality >= 35 {
        (Color32::from_rgb(251, 146, 60), 2) // Orange
    } else {
        (Color32::from_rgb(248, 113, 113), 1) // Red
    }
}

/// Dynamic 4-level Wi-Fi signal icon (dot + 3 arcs) colored by signal quality.
pub fn draw_wifi_signal_bars(ui: &mut Ui, size: f32, connected: bool, signal_quality: u32) {
    let (rect, p) = alloc_icon(ui, size);
    let c = Pos2::new(rect.center().x, rect.bottom() - size * 0.16);
    let inactive_col = Color32::from_rgba_unmultiplied(120, 128, 142, 75);
    let stroke_w = (size * 0.105).max(1.4);

    if !connected {
        let red = Color32::from_rgb(248, 113, 113);
        let stroke = Stroke::new(stroke_w, red);
        p.circle_filled(c, (size * 0.095).max(1.5), red);
        for &radius in &[size * 0.25, size * 0.43, size * 0.61] {
            let steps = 10;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let a = -PI * 0.78 + (i as f32 / steps as f32) * (PI * 0.56);
                pts.push(Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin()));
            }
            p.add(egui::Shape::line(pts, stroke));
        }
        p.line_segment(
            [
                Pos2::new(rect.left() + size * 0.14, rect.top() + size * 0.14),
                Pos2::new(rect.right() - size * 0.14, rect.bottom() - size * 0.14),
            ],
            Stroke::new((size * 0.12).max(1.6), red),
        );
        return;
    }

    let (active_col, bars) = signal_color_and_bars(signal_quality);

    // Bar 1: bottom dot
    p.circle_filled(
        c,
        (size * 0.095).max(1.6),
        if bars >= 1 { active_col } else { inactive_col },
    );

    // Bars 2, 3, 4: concentric Wi-Fi arcs
    let radii = [size * 0.25, size * 0.43, size * 0.61];
    for (idx, &radius) in radii.iter().enumerate() {
        let bar_num = (idx + 2) as u8;
        let col = if bars >= bar_num {
            active_col
        } else {
            inactive_col
        };
        let stroke = Stroke::new(stroke_w, col);
        let steps = 10;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = -PI * 0.78 + (i as f32 / steps as f32) * (PI * 0.56);
            pts.push(Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin()));
        }
        p.add(egui::Shape::line(pts, stroke));
    }
}

/// Connected / Disconnected signal status icon.
pub fn draw_connection_icon(ui: &mut Ui, size: f32, connected: bool, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let c = Pos2::new(rect.center().x, rect.bottom() - size * 0.22);
    let stroke = Stroke::new((size * 0.11).max(1.4), color);

    // Center dot
    p.circle_filled(c, (size * 0.10).max(1.6), color);

    // Two Wi-Fi / signal arcs
    for &radius in &[size * 0.28, size * 0.48] {
        let steps = 8;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = -PI * 0.78 + (i as f32 / steps as f32) * (PI * 0.56);
            pts.push(Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin()));
        }
        p.add(egui::Shape::line(pts, stroke));
    }

    if !connected {
        // Diagonal slash for disconnected state
        p.line_segment(
            [
                Pos2::new(rect.left() + size * 0.16, rect.top() + size * 0.16),
                Pos2::new(rect.right() - size * 0.16, rect.bottom() - size * 0.16),
            ],
            Stroke::new((size * 0.13).max(1.6), color),
        );
    }
}

/// Adapter type icon (Wi-Fi waves or Ethernet jack).
pub fn draw_adapter_icon(ui: &mut Ui, size: f32, kind: AdapterKind, color: Color32) {
    match kind {
        AdapterKind::WiFi => draw_connection_icon(ui, size, true, color),
        AdapterKind::Ethernet | AdapterKind::Other => {
            let (rect, p) = alloc_icon(ui, size);
            let stroke = Stroke::new((size * 0.10).max(1.2), color);
            let box_r = Rect::from_min_max(
                Pos2::new(rect.left() + size * 0.18, rect.top() + size * 0.18),
                Pos2::new(rect.right() - size * 0.18, rect.bottom() - size * 0.22),
            );
            p.rect_stroke(box_r, Rounding::same(2.0), stroke);
            // Pins inside jack
            for i in 0..3 {
                let x = box_r.left() + box_r.width() * (0.28 + i as f32 * 0.22);
                p.line_segment(
                    [Pos2::new(x, box_r.top() + 2.0), Pos2::new(x, box_r.center().y)],
                    stroke,
                );
            }
            // Cable stem
            p.line_segment(
                [
                    Pos2::new(rect.center().x, box_r.bottom()),
                    Pos2::new(rect.center().x, rect.bottom() - 1.0),
                ],
                stroke,
            );
        }
    }
}

/// Small solid status dot for table rows.
pub fn draw_status_dot(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    p.circle_filled(rect.center(), size * 0.34, color);
}

/// CPU / Hardware chip icon for the About System tab.
pub fn draw_system_icon(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let stroke = Stroke::new((size * 0.10).max(1.2), color);
    let body = Rect::from_min_max(
        Pos2::new(rect.left() + size * 0.22, rect.top() + size * 0.22),
        Pos2::new(rect.right() - size * 0.22, rect.bottom() - size * 0.22),
    );
    p.rect_stroke(body, Rounding::same(2.0), stroke);
    let inner = body.shrink(size * 0.14);
    p.rect_filled(inner, Rounding::same(1.0), color);

    // Pins on all 4 sides
    for &frac in &[0.34, 0.66] {
        let x = rect.left() + size * frac;
        let y = rect.top() + size * frac;
        // Top & bottom
        p.line_segment([Pos2::new(x, rect.top() + 1.0), Pos2::new(x, body.top())], stroke);
        p.line_segment(
            [Pos2::new(x, body.bottom()), Pos2::new(x, rect.bottom() - 1.0)],
            stroke,
        );
        // Left & right
        p.line_segment([Pos2::new(rect.left() + 1.0, y), Pos2::new(body.left(), y)], stroke);
        p.line_segment(
            [Pos2::new(body.right(), y), Pos2::new(rect.right() - 1.0, y)],
            stroke,
        );
    }
}

/// Circled info (`i`) icon for the About tab.
pub fn draw_info_icon(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, p) = alloc_icon(ui, size);
    let c = rect.center();
    let r = size * 0.41;
    let stroke = Stroke::new((size * 0.11).max(1.2), color);

    p.circle_stroke(c, r, stroke);
    p.circle_filled(
        Pos2::new(c.x, c.y - r * 0.42),
        (size * 0.08).max(1.1),
        color,
    );
    p.line_segment(
        [
            Pos2::new(c.x, c.y - r * 0.08),
            Pos2::new(c.x, c.y + r * 0.48),
        ],
        Stroke::new((size * 0.12).max(1.3), color),
    );
}
