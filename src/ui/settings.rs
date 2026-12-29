use crate::config::{
    format_speed, AppConfig, AppearanceConfig, ArrowStyle, DynamicColorConfig, FontWeight,
    HorizontalAlign, SpeedUnit, ThemePreset, VerticalAlign,
};
use crate::system::{
    notify_overlay_reload, notify_overlay_reset_position, set_startup_enabled,
};
use crate::ui::{apply_ui_font, UiApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, Response, RichText, Rounding, Sense, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    TextAndUnits,
    Layout,
    Colors,
    Behavior,
    AppAppearance,
    NetworkAndStartup,
    Reset,
}

impl SettingsSection {
    fn title(self) -> &'static str {
        match self {
            SettingsSection::TextAndUnits => "Text & Units",
            SettingsSection::Layout => "Layout",
            SettingsSection::Colors => "Colors",
            SettingsSection::Behavior => "Behavior",
            SettingsSection::AppAppearance => "Appearance",
            SettingsSection::NetworkAndStartup => "Network & Startup",
            SettingsSection::Reset => "Reset",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            SettingsSection::TextAndUnits => "How speeds, fonts, and arrows are written on the widget",
            SettingsSection::Layout => "Size, spacing, alignment, and corner radius of the indicator",
            SettingsSection::Colors => "Themes, custom colors, opacity, and dynamic speed thresholds",
            SettingsSection::Behavior => "Taskbar indicator visibility, pinning, and dragging",
            SettingsSection::AppAppearance => "Customize the font used in the Dashboard and Settings window",
            SettingsSection::NetworkAndStartup => "Monitored network adapter, refresh rate, and Windows startup",
            SettingsSection::Reset => "Restore default configuration or reset widget position",
        }
    }

    fn keywords(self) -> &'static str {
        match self {
            SettingsSection::TextAndUnits => "font family size bold weight unit kbps mbps bytes bits decimal arrow symbol",
            SettingsSection::Layout => "width height spacing alignment horizontal vertical corner radius layout",
            SettingsSection::Colors => "theme minimal dark light colorful custom color background transparency opacity dynamic threshold green yellow orange red",
            SettingsSection::Behavior => "show hide toggle indicator taskbar visible always on top lock position drag",
            SettingsSection::AppAppearance => "app appearance dashboard settings menu ui font family",
            SettingsSection::NetworkAndStartup => "network adapter wifi ethernet interval startup windows auto start",
            SettingsSection::Reset => "reset defaults restore",
        }
    }
}

/// Modern pill-shaped toggle switch (green when ON, muted grey when OFF).
fn toggle_switch(ui: &mut Ui, on: &mut bool) -> Response {
    let desired_size = Vec2::new(38.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool(response.id, *on);
        let radius = rect.height() * 0.5;
        let bg_color = if *on {
            Color32::from_rgb(34, 197, 94) // Crisp emerald green
        } else {
            Color32::from_rgb(64, 68, 78)
        };
        ui.painter().rect_filled(rect, Rounding::same(radius), bg_color);

        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = Pos2::new(circle_x, rect.center().y);
        ui.painter()
            .circle_filled(center, radius - 2.5, Color32::WHITE);
    }

    response
}

fn section_card(ui: &mut Ui, header: &str, add_contents: impl FnOnce(&mut Ui)) {
    ui.label(
        RichText::new(header)
            .size(11.0)
            .strong()
            .color(Color32::from_rgb(156, 163, 175)),
    );
    ui.add_space(4.0);
    egui::Frame::none()
        .fill(Color32::from_rgb(30, 33, 40))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(48, 52, 64)))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
    ui.add_space(12.0);
}

fn setting_row(
    ui: &mut Ui,
    title: &str,
    description: &str,
    enabled: bool,
    control: impl FnOnce(&mut Ui),
) {
    ui.add_enabled_ui(enabled, |ui| {
        if ui.available_width() >= 400.0 {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(title)
                            .size(13.0)
                            .color(Color32::from_rgb(240, 244, 248)),
                    );
                    if !description.is_empty() {
                        ui.label(
                            RichText::new(description)
                                .size(11.0)
                                .color(Color32::from_rgb(148, 156, 170)),
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    control(ui);
                });
            });
        } else {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(13.0)
                        .color(Color32::from_rgb(240, 244, 248)),
                );
                if !description.is_empty() {
                    ui.label(
                        RichText::new(description)
                            .size(11.0)
                            .color(Color32::from_rgb(148, 156, 170)),
                    );
                }
                ui.add_space(4.0);
                control(ui);
            });
        }
    });
}

fn row_divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let rect = ui.available_rect_before_wrap();
    let y = rect.top();
    ui.painter().line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, Color32::from_rgb(44, 48, 58)),
    );
    ui.add_space(6.0);
}

fn rgba_to_color32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

fn color_edit_rgb_control(ui: &mut Ui, rgba: &mut [u8; 4]) -> bool {
    let mut rgb = [rgba[0], rgba[1], rgba[2]];
    if ui.color_edit_button_srgb(&mut rgb).changed() {
        rgba[0] = rgb[0];
        rgba[1] = rgb[1];
        rgba[2] = rgb[2];
        return true;
    }
    false
}

fn render_live_preview(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;
    let frame = egui::Frame::none()
        .fill(Color32::from_rgb(24, 27, 34))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(48, 52, 64)))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 8.0));

    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Live Preview").strong().size(12.0));
            ui.add_space(6.0);
            if toggle_switch(ui, &mut app.config.overlay.visible).changed() {
                changed = true;
            }
            ui.label(
                RichText::new(if app.config.overlay.visible {
                    "Taskbar Indicator ON"
                } else {
                    "Taskbar Indicator OFF"
                })
                .small()
                .color(if app.config.overlay.visible {
                    Color32::from_rgb(74, 222, 128)
                } else {
                    Color32::GRAY
                }),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut app.preview_dark_taskbar, "Dark Bar");
                ui.checkbox(&mut app.preview_use_live_speed, "Live");
            });
        });

        let (up_bps, down_bps) = if app.preview_use_live_speed {
            (app.upload_bps, app.download_bps)
        } else {
            (
                app.preview_sim_upload_kbs as f64 * 1024.0,
                app.preview_sim_download_kbs as f64 * 1024.0,
            )
        };

        let strip_h = (app.config.appearance.height as f32 + 12.0).max(48.0);
        let (strip_rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), strip_h),
            Sense::hover(),
        );
        let painter = ui.painter_at(strip_rect);
        let tb_bg = if app.preview_dark_taskbar {
            Color32::from_rgb(24, 24, 28)
        } else {
            Color32::from_rgb(232, 236, 242)
        };
        painter.rect_filled(strip_rect, Rounding::same(6.0), tb_bg);

        if app.config.overlay.visible {
            let ind_w = app.config.appearance.width.clamp(60, 320) as f32;
            let ind_h = app.config.appearance.height.clamp(24, 120) as f32;
            let ind_rect = Rect::from_center_size(strip_rect.center(), Vec2::new(ind_w, ind_h));

            let opacity = app.config.appearance.overall_opacity.clamp(0.1, 1.0);
            let apply_opacity = |c: [u8; 4]| -> Color32 {
                let a = ((c[3] as f32) * opacity).round().clamp(0.0, 255.0) as u8;
                Color32::from_rgba_unmultiplied(c[0], c[1], c[2], a)
            };

            let bg_col = apply_opacity(app.config.appearance.background_color);
            painter.rect_filled(
                ind_rect,
                Rounding::same(app.config.appearance.corner_radius.max(0.0)),
                bg_col,
            );
            painter.rect_stroke(
                ind_rect,
                Rounding::same(app.config.appearance.corner_radius.max(0.0)),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(140, 150, 170, 50)),
            );

            let (up_arrow, down_arrow) = app.config.appearance.arrows();
            let up_text = format_speed(
                up_bps,
                app.config.appearance.speed_unit,
                app.config.appearance.decimal_places,
            );
            let down_text = format_speed(
                down_bps,
                app.config.appearance.speed_unit,
                app.config.appearance.decimal_places,
            );

            let (up_ac, up_tc, down_ac, down_tc) = app.config.resolve_line_colors(up_bps, down_bps);
            let font_px = app.config.appearance.font_size.clamp(8.0, 28.0);
            let font_id = FontId::proportional(font_px);
            let line_h = font_px * 1.2;
            let spacing = app.config.appearance.line_spacing.clamp(-4.0, 14.0);
            let total_h = line_h * 2.0 + spacing;

            let start_y = match app.config.appearance.vertical_align {
                VerticalAlign::Top => ind_rect.top() + 2.0,
                VerticalAlign::Center => ind_rect.center().y - total_h / 2.0,
                VerticalAlign::Bottom => ind_rect.bottom() - total_h - 2.0,
            };

            let draw_line = |arrow: &str, text: &str, ac: [u8; 4], tc: [u8; 4], y: f32| {
                let arrow_prefix = format!("{arrow} ");
                let arrow_galley = painter.layout_no_wrap(
                    arrow_prefix.clone(),
                    font_id.clone(),
                    apply_opacity(ac),
                );
                let text_galley =
                    painter.layout_no_wrap(text.to_string(), font_id.clone(), apply_opacity(tc));
                let combined_w = arrow_galley.size().x + text_galley.size().x;
                let x = match app.config.appearance.horizontal_align {
                    HorizontalAlign::Left => ind_rect.left() + 5.0,
                    HorizontalAlign::Center => ind_rect.center().x - combined_w / 2.0,
                    HorizontalAlign::Right => ind_rect.right() - combined_w - 5.0,
                };
                painter.text(
                    Pos2::new(x, y),
                    Align2::LEFT_TOP,
                    arrow_prefix,
                    font_id.clone(),
                    apply_opacity(ac),
                );
                painter.text(
                    Pos2::new(x + arrow_galley.size().x, y),
                    Align2::LEFT_TOP,
                    text,
                    font_id.clone(),
                    apply_opacity(tc),
                );
            };

            draw_line(up_arrow, &up_text, up_ac, up_tc, start_y);
            draw_line(
                down_arrow,
                &down_text,
                down_ac,
                down_tc,
                start_y + line_h + spacing,
            );
        } else {
            painter.text(
                strip_rect.center(),
                Align2::CENTER_CENTER,
                "Indicator hidden on taskbar",
                FontId::proportional(12.0),
                Color32::GRAY,
            );
        }
    });

    changed
}

fn sidebar_item(ui: &mut Ui, selected: bool, label: &str) -> bool {
    let desired = Vec2::new(ui.available_width(), 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        if selected {
            ui.painter().rect_filled(
                rect,
                Rounding::same(5.0),
                Color32::from_rgb(38, 42, 52),
            );
            // Green active accent bar on the left (matches reference UI)
            let bar = Rect::from_min_max(
                Pos2::new(rect.left(), rect.top() + 5.0),
                Pos2::new(rect.left() + 3.0, rect.bottom() - 5.0),
            );
            ui.painter()
                .rect_filled(bar, Rounding::same(2.0), Color32::from_rgb(34, 197, 94));
        } else if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                Rounding::same(5.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            );
        }

        let text_col = if selected {
            Color32::WHITE
        } else {
            Color32::from_rgb(190, 196, 208)
        };
        ui.painter().text(
            Pos2::new(rect.left() + 12.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            text_col,
        );
    }
    resp.clicked()
}

pub fn render_settings(app: &mut UiApp, ui: &mut Ui) {
    let mut changed = false;

    // 50px left padding, 18px top spacing, 0px right & bottom so the scrollbar sits flush at the window edge
    egui::Frame::none()
        .inner_margin(egui::Margin {
            left: 50.0,
            right: 0.0,
            top: 18.0,
            bottom: 0.0,
        })
        .show(ui, |ui| {
            let full_rect = ui.available_rect_before_wrap();
            let wide = full_rect.width() >= 670.0;

            let mut render_content_pane = |app: &mut UiApp, ui: &mut Ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(ui.available_width());

                    // Top non-scrolling Preview + Heading (50px right padding)
                    egui::Frame::none()
                        .inner_margin(egui::Margin {
                            left: 0.0,
                            right: 50.0,
                            top: 0.0,
                            bottom: 0.0,
                        })
                        .show(ui, |ui| {
                            changed |= render_live_preview(app, ui);
                            ui.add_space(10.0);

                            ui.label(
                                RichText::new(app.settings_section.title())
                                    .size(20.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                RichText::new(app.settings_section.subtitle())
                                    .size(12.0)
                                    .color(Color32::from_rgb(148, 156, 170)),
                            );
                        });
                    ui.add_space(10.0);

                    // ScrollArea sits flush at the right edge of the window; content inside has 50px right padding
                    let scroll_h = (ui.available_height() - 36.0).max(160.0);
                    egui::ScrollArea::vertical()
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .inner_margin(egui::Margin {
                                    left: 0.0,
                                    right: 50.0,
                                    top: 0.0,
                                    bottom: 0.0,
                                })
                                .show(ui, |ui| match app.settings_section {
                                    SettingsSection::TextAndUnits => {
                                        changed |= render_text_and_units(app, ui);
                                    }
                                    SettingsSection::Layout => {
                                        changed |= render_layout(app, ui);
                                    }
                                    SettingsSection::Colors => {
                                        changed |= render_colors(app, ui);
                                    }
                                    SettingsSection::Behavior => {
                                        changed |= render_behavior(app, ui);
                                    }
                                    SettingsSection::AppAppearance => {
                                        changed |= render_app_appearance(app, ui);
                                    }
                                    SettingsSection::NetworkAndStartup => {
                                        changed |= render_network_and_startup(app, ui);
                                    }
                                    SettingsSection::Reset => {
                                        changed |= render_reset(app, ui);
                                    }
                                });
                        });

                    ui.add_space(4.0);
                    // Footer bar (50px right padding, 6px bottom breathing room)
                    egui::Frame::none()
                        .inner_margin(egui::Margin {
                            left: 0.0,
                            right: 50.0,
                            top: 0.0,
                            bottom: 6.0,
                        })
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new("Changes apply to the widget instantly.")
                                        .small()
                                        .color(Color32::from_rgb(140, 148, 162)),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Reset page").clicked() {
                                            reset_current_section(app, ui.ctx());
                                            changed = true;
                                            app.set_status(format!(
                                                "Reset {} to defaults.",
                                                app.settings_section.title()
                                            ));
                                        }
                                    },
                                );
                            });
                        });
                });
            };

            if wide {
                let sidebar_w = 170.0;
                ui.horizontal_top(|ui| {
                    // Left Navigation Sidebar
                    ui.allocate_ui_with_layout(
                        Vec2::new(sidebar_w, full_rect.height()),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.settings_search)
                                    .hint_text("Search settings")
                                    .desired_width(sidebar_w - 8.0),
                            );
                            ui.add_space(12.0);

                            let q = app.settings_search.trim().to_ascii_lowercase();
                            let matches = |sec: SettingsSection| -> bool {
                                q.is_empty()
                                    || sec.title().to_ascii_lowercase().contains(&q)
                                    || sec.keywords().contains(&q)
                            };

                            ui.label(
                                RichText::new("FLOATING WIDGET")
                                    .size(10.5)
                                    .strong()
                                    .color(Color32::from_rgb(130, 138, 152)),
                            );
                            ui.add_space(4.0);
                            for sec in [
                                SettingsSection::TextAndUnits,
                                SettingsSection::Layout,
                                SettingsSection::Colors,
                                SettingsSection::Behavior,
                            ] {
                                if matches(sec)
                                    && sidebar_item(ui, app.settings_section == sec, sec.title())
                                {
                                    app.settings_section = sec;
                                }
                            }

                            ui.add_space(14.0);
                            ui.label(
                                RichText::new("APP")
                                    .size(10.5)
                                    .strong()
                                    .color(Color32::from_rgb(130, 138, 152)),
                            );
                            ui.add_space(4.0);
                            for sec in [
                                SettingsSection::AppAppearance,
                                SettingsSection::NetworkAndStartup,
                                SettingsSection::Reset,
                            ] {
                                if matches(sec)
                                    && sidebar_item(ui, app.settings_section == sec, sec.title())
                                {
                                    app.settings_section = sec;
                                }
                            }
                        },
                    );

                    // Subtle vertical divider
                    let div_x = ui.cursor().left();
                    ui.painter().line_segment(
                        [
                            Pos2::new(div_x, full_rect.top()),
                            Pos2::new(div_x, full_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgb(44, 48, 58)),
                    );
                    ui.add_space(14.0);

                    // Right Content Pane
                    render_content_pane(app, ui);
                });
            } else {
                // Compact Responsive Top Section Selector for narrower windows
                egui::Frame::none()
                    .inner_margin(egui::Margin {
                        left: 0.0,
                        right: 50.0,
                        top: 0.0,
                        bottom: 0.0,
                    })
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for sec in [
                                SettingsSection::TextAndUnits,
                                SettingsSection::Layout,
                                SettingsSection::Colors,
                                SettingsSection::Behavior,
                                SettingsSection::AppAppearance,
                                SettingsSection::NetworkAndStartup,
                                SettingsSection::Reset,
                            ] {
                                ui.selectable_value(&mut app.settings_section, sec, sec.title());
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                    });
                ui.add_space(8.0);
                render_content_pane(app, ui);
            }
        });

    if changed {
        // Preserve the latest dragged (x, y) saved by the overlay daemon so editing colors/fonts
        // never overwrites the user's current widget position on disk.
        let disk_cfg = AppConfig::load();
        app.config.overlay.x = disk_cfg.overlay.x;
        app.config.overlay.y = disk_cfg.overlay.y;

        if let Err(e) = app.config.save() {
            app.set_status(format!("Failed to save settings: {e}"));
        } else {
            notify_overlay_reload();
            app.refresh_db();
        }
    }
}

fn render_text_and_units(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;

    section_card(ui, "FONT", |ui| {
        setting_row(ui, "Font family", "Any font installed on Windows.", true, |ui| {
            egui::ComboBox::from_id_salt("font_family_combo")
                .selected_text(&app.config.appearance.font_family)
                .width(190.0)
                .show_ui(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.font_search)
                            .hint_text("Filter fonts..."),
                    );
                    let q = app.font_search.to_ascii_lowercase();
                    for f in &app.system_fonts {
                        if !q.is_empty() && !f.to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        if ui
                            .selectable_value(
                                &mut app.config.appearance.font_family,
                                f.clone(),
                                f,
                            )
                            .changed()
                        {
                            app.config.appearance.theme = ThemePreset::Custom;
                            changed = true;
                        }
                    }
                });
        });

        row_divider(ui);

        setting_row(
            ui,
            "Font size",
            "Rendered at native display DPI for crisp text.",
            true,
            |ui| {
                let mut sz = app.config.appearance.font_size;
                if ui
                    .add(egui::DragValue::new(&mut sz).range(8.0..=26.0).speed(0.5).suffix(" px"))
                    .changed()
                {
                    app.config.appearance.font_size = sz;
                    changed = true;
                }
            },
        );

        row_divider(ui);

        setting_row(ui, "Font weight", "Regular, Medium, or Bold text.", true, |ui| {
            ui.horizontal(|ui| {
                for w in FontWeight::ALL.into_iter().rev() {
                    if ui
                        .selectable_value(
                            &mut app.config.appearance.font_weight,
                            w,
                            w.label(),
                        )
                        .changed()
                    {
                        app.config.appearance.theme = ThemePreset::Custom;
                        changed = true;
                    }
                }
            });
        });
    });

    section_card(ui, "SPEED UNIT", |ui| {
        let mut is_auto = matches!(
            app.config.appearance.speed_unit,
            SpeedUnit::AutoBytes | SpeedUnit::AutoBits
        );
        setting_row(
            ui,
            "Choose unit automatically",
            "Switches between B, K, M and G as the speed changes.",
            true,
            |ui| {
                if toggle_switch(ui, &mut is_auto).changed() {
                    app.config.appearance.speed_unit = if is_auto {
                        match app.config.appearance.speed_unit {
                            SpeedUnit::Kbps | SpeedUnit::Mbps => SpeedUnit::AutoBits,
                            _ => SpeedUnit::AutoBytes,
                        }
                    } else {
                        match app.config.appearance.speed_unit {
                            SpeedUnit::AutoBits => SpeedUnit::Kbps,
                            _ => SpeedUnit::KBps,
                        }
                    };
                    changed = true;
                }
            },
        );

        row_divider(ui);

        setting_row(
            ui,
            "Automatic unit type",
            "Bits are what ISPs advertise; bytes match download sizes.",
            is_auto,
            |ui| {
                let current_label = match app.config.appearance.speed_unit {
                    SpeedUnit::AutoBits => "Bits (Kbps)",
                    _ => "Bytes (KB/s)",
                };
                egui::ComboBox::from_id_salt("auto_unit_type_combo")
                    .selected_text(current_label)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut app.config.appearance.speed_unit,
                                SpeedUnit::AutoBytes,
                                "Bytes (KB/s)",
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .selectable_value(
                                &mut app.config.appearance.speed_unit,
                                SpeedUnit::AutoBits,
                                "Bits (Kbps)",
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    });
            },
        );

        row_divider(ui);

        setting_row(
            ui,
            "Fixed unit",
            "Used when automatic unit switching is off.",
            !is_auto,
            |ui| {
                let fixed_label = match app.config.appearance.speed_unit {
                    SpeedUnit::KBps => "KB/s",
                    SpeedUnit::MBps => "MB/s",
                    SpeedUnit::Kbps => "Kbps",
                    SpeedUnit::Mbps => "Mbps",
                    _ => "KB/s",
                };
                egui::ComboBox::from_id_salt("fixed_unit_combo")
                    .selected_text(fixed_label)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for (u, lbl) in [
                            (SpeedUnit::KBps, "KB/s"),
                            (SpeedUnit::MBps, "MB/s"),
                            (SpeedUnit::Kbps, "Kbps"),
                            (SpeedUnit::Mbps, "Mbps"),
                        ] {
                            if ui
                                .selectable_value(&mut app.config.appearance.speed_unit, u, lbl)
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
            },
        );

        row_divider(ui);

        setting_row(ui, "Decimal places", "Precision shown for speed values.", true, |ui| {
            ui.horizontal(|ui| {
                for d in (0..=2u8).rev() {
                    if ui
                        .selectable_value(
                            &mut app.config.appearance.decimal_places,
                            d,
                            format!("{d}"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        });
    });

    section_card(ui, "ARROWS & SYMBOLS", |ui| {
        setting_row(ui, "Arrow style", "Upload and download direction indicators.", true, |ui| {
            egui::ComboBox::from_id_salt("arrow_style_combo")
                .selected_text(app.config.appearance.arrow_style.label())
                .width(170.0)
                .show_ui(ui, |ui| {
                    for style in ArrowStyle::ALL {
                        if ui
                            .selectable_value(
                                &mut app.config.appearance.arrow_style,
                                style,
                                style.label(),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        });

        if app.config.appearance.arrow_style == ArrowStyle::Custom {
            row_divider(ui);
            setting_row(ui, "Custom upload symbol", "", true, |ui| {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut app.config.appearance.custom_upload_arrow)
                            .desired_width(90.0),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
            row_divider(ui);
            setting_row(ui, "Custom download symbol", "", true, |ui| {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut app.config.appearance.custom_download_arrow)
                            .desired_width(90.0),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
        }
    });

    changed
}

fn render_layout(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;

    section_card(ui, "DIMENSIONS & SPACING", |ui| {
        setting_row(ui, "Display width", "Logical width of the taskbar widget.", true, |ui| {
            if ui
                .add(egui::Slider::new(&mut app.config.appearance.width, 64..=300).suffix(" px"))
                .changed()
            {
                changed = true;
            }
        });
        row_divider(ui);
        setting_row(ui, "Display height", "Logical height of the taskbar widget.", true, |ui| {
            if ui
                .add(egui::Slider::new(&mut app.config.appearance.height, 26..=120).suffix(" px"))
                .changed()
            {
                changed = true;
            }
        });
        row_divider(ui);
        setting_row(ui, "Line spacing", "Vertical gap between upload and download lines.", true, |ui| {
            if ui
                .add(
                    egui::Slider::new(&mut app.config.appearance.line_spacing, -2.0..=12.0)
                        .suffix(" px"),
                )
                .changed()
            {
                changed = true;
            }
        });
        row_divider(ui);
        setting_row(ui, "Corner radius", "Rounding when a background color is visible.", true, |ui| {
            if ui
                .add(
                    egui::Slider::new(&mut app.config.appearance.corner_radius, 0.0..=16.0)
                        .suffix(" px"),
                )
                .changed()
            {
                changed = true;
            }
        });
    });

    section_card(ui, "ALIGNMENT", |ui| {
        setting_row(ui, "Horizontal alignment", "Align speed text left, center, or right.", true, |ui| {
            ui.horizontal(|ui| {
                for a in HorizontalAlign::ALL.into_iter().rev() {
                    if ui
                        .selectable_value(
                            &mut app.config.appearance.horizontal_align,
                            a,
                            a.label(),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        });
        row_divider(ui);
        setting_row(ui, "Vertical alignment", "Align lines to top, center, or bottom.", true, |ui| {
            ui.horizontal(|ui| {
                for a in VerticalAlign::ALL.into_iter().rev() {
                    if ui
                        .selectable_value(
                            &mut app.config.appearance.vertical_align,
                            a,
                            a.label(),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        });
    });

    changed
}

fn render_colors(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;

    section_card(ui, "THEME PRESETS", |ui| {
        ui.horizontal_wrapped(|ui| {
            for preset in ThemePreset::ALL {
                let selected = app.config.appearance.theme == preset;
                if ui.selectable_label(selected, preset.label()).clicked() {
                    app.config.appearance.apply_preset(preset);
                    changed = true;
                }
            }
        });
    });

    section_card(ui, "WIDGET COLORS & OPACITY", |ui| {
        let mut color_changed = false;
        setting_row(ui, "Upload speed color", "Text color for upload throughput.", true, |ui| {
            color_changed |= color_edit_rgb_control(ui, &mut app.config.appearance.upload_color);
        });
        row_divider(ui);
        setting_row(ui, "Download speed color", "Text color for download throughput.", true, |ui| {
            color_changed |= color_edit_rgb_control(ui, &mut app.config.appearance.download_color);
        });
        row_divider(ui);
        setting_row(ui, "Upload arrow color", "Symbol color for upload line.", true, |ui| {
            color_changed |=
                color_edit_rgb_control(ui, &mut app.config.appearance.upload_arrow_color);
        });
        row_divider(ui);
        setting_row(ui, "Download arrow color", "Symbol color for download line.", true, |ui| {
            color_changed |=
                color_edit_rgb_control(ui, &mut app.config.appearance.download_arrow_color);
        });
        row_divider(ui);
        setting_row(ui, "Background color", "Widget background fill color.", true, |ui| {
            color_changed |= color_edit_rgb_control(ui, &mut app.config.appearance.background_color);
        });
        row_divider(ui);
        setting_row(ui, "Background opacity", "0% is fully transparent over the taskbar.", true, |ui| {
            let mut bg_alpha = app.config.appearance.background_color[3] as f32 / 255.0 * 100.0;
            if ui
                .add(egui::Slider::new(&mut bg_alpha, 0.0..=100.0).suffix("%"))
                .changed()
            {
                app.config.appearance.background_color[3] =
                    (bg_alpha / 100.0 * 255.0).round() as u8;
                color_changed = true;
            }
        });
        row_divider(ui);
        setting_row(ui, "Overall indicator opacity", "Global opacity of the entire widget.", true, |ui| {
            let mut overall_pct = app.config.appearance.overall_opacity * 100.0;
            if ui
                .add(egui::Slider::new(&mut overall_pct, 15.0..=100.0).suffix("%"))
                .changed()
            {
                app.config.appearance.overall_opacity = (overall_pct / 100.0).clamp(0.15, 1.0);
                color_changed = true;
            }
        });

        if color_changed {
            app.config.appearance.theme = ThemePreset::Custom;
            changed = true;
        }
    });

    section_card(ui, "DYNAMIC SPEED-BASED COLORS", |ui| {
        setting_row(
            ui,
            "Enable dynamic speed colors",
            "Color upload and download speeds independently by throughput tier.",
            true,
            |ui| {
                if toggle_switch(ui, &mut app.config.dynamic_colors.enabled).changed() {
                    changed = true;
                }
            },
        );
        row_divider(ui);
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut app.config.dynamic_colors.apply_to_arrows, "Apply to arrows")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut app.config.dynamic_colors.apply_to_text, "Apply to text")
                .changed()
            {
                changed = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Reset Thresholds").clicked() {
                    let was_enabled = app.config.dynamic_colors.enabled;
                    app.config.dynamic_colors = DynamicColorConfig::default();
                    app.config.dynamic_colors.enabled = was_enabled;
                    changed = true;
                }
            });
        });

        ui.add_space(6.0);
        for (idx, tier) in app.config.dynamic_colors.tiers.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let mut rgb = [tier.color[0], tier.color[1], tier.color[2]];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    tier.color[0] = rgb[0];
                    tier.color[1] = rgb[1];
                    tier.color[2] = rgb[2];
                    changed = true;
                }
                ui.label(format!("Tier {}:", idx + 1));
                if let Some(max_bps) = tier.max_bytes_per_sec.as_mut() {
                    let mut max_kb = (*max_bps / 1024).max(1);
                    if ui
                        .add(
                            egui::DragValue::new(&mut max_kb)
                                .range(1..=1_000_000)
                                .prefix("Up to ")
                                .suffix(" KB/s"),
                        )
                        .changed()
                    {
                        *max_bps = max_kb * 1024;
                        changed = true;
                    }
                } else {
                    ui.label(RichText::new("Above previous threshold").color(Color32::GRAY));
                }
                let swatch = rgba_to_color32(tier.color);
                ui.label(RichText::new(&tier.label).color(swatch).small());
            });
        }
    });

    changed
}

fn render_behavior(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;

    section_card(ui, "TASKBAR INDICATOR", |ui| {
        setting_row(
            ui,
            "Show indicator in taskbar",
            "Turn the floating two-line speed indicator on or off.",
            true,
            |ui| {
                if toggle_switch(ui, &mut app.config.overlay.visible).changed() {
                    changed = true;
                }
            },
        );
        row_divider(ui);
        setting_row(
            ui,
            "Always on top",
            "Keep the indicator visible above the taskbar and other windows.",
            true,
            |ui| {
                if toggle_switch(ui, &mut app.config.overlay.always_on_top).changed() {
                    changed = true;
                }
            },
        );
        row_divider(ui);
        setting_row(
            ui,
            "Lock position",
            "Prevent dragging the indicator accidentally.",
            true,
            |ui| {
                if toggle_switch(ui, &mut app.config.overlay.locked).changed() {
                    changed = true;
                }
            },
        );
        row_divider(ui);
        setting_row(
            ui,
            "Widget position",
            "Move the indicator back to the default left side of the taskbar.",
            true,
            |ui| {
                if ui.button("Reset to Taskbar").clicked() {
                    app.config.overlay.x = None;
                    app.config.overlay.y = None;
                    let _ = app.config.save();
                    notify_overlay_reset_position();
                    app.set_status("Indicator position reset to taskbar.");
                }
            },
        );
    });

    changed
}

fn render_app_appearance(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;

    section_card(ui, "DASHBOARD & SETTINGS FONT", |ui| {
        setting_row(
            ui,
            "Interface font family",
            "Changes the font across the Dashboard, Data Usage, and Settings windows.",
            true,
            |ui| {
                egui::ComboBox::from_id_salt("ui_font_family_combo")
                    .selected_text(&app.config.general.ui_font_family)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut app.ui_font_search)
                                .hint_text("Filter fonts..."),
                        );
                        let q = app.ui_font_search.to_ascii_lowercase();
                        for f in &app.system_fonts {
                            if !q.is_empty() && !f.to_ascii_lowercase().contains(&q) {
                                continue;
                            }
                            if ui
                                .selectable_value(
                                    &mut app.config.general.ui_font_family,
                                    f.clone(),
                                    f,
                                )
                                .changed()
                            {
                                apply_ui_font(ui.ctx(), &app.config.general.ui_font_family);
                                changed = true;
                            }
                        }
                    });
            },
        );
        row_divider(ui);
        setting_row(
            ui,
            "Sync with widget font",
            "Use the same font family for both the taskbar widget and the app UI.",
            true,
            |ui| {
                if ui.button("Match Widget Font").clicked() {
                    app.config.general.ui_font_family = app.config.appearance.font_family.clone();
                    apply_ui_font(ui.ctx(), &app.config.general.ui_font_family);
                    changed = true;
                    app.set_status(format!(
                        "App UI font matched to {}.",
                        app.config.general.ui_font_family
                    ));
                }
            },
        );
    });

    changed
}

fn render_network_and_startup(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;

    section_card(ui, "NETWORK MONITORING", |ui| {
        setting_row(
            ui,
            "Network adapter",
            "Monitor all physical adapters or pin a specific interface.",
            true,
            |ui| {
                let selected_label = match &app.config.network.selected_adapter {
                    Some(id) => app
                        .adapters
                        .iter()
                        .find(|a| &a.id == id)
                        .map(|a| format!("{} ({})", a.alias, a.kind.label()))
                        .unwrap_or_else(|| "Selected Adapter (Disconnected)".to_string()),
                    None => "All Active Physical Adapters".to_string(),
                };
                egui::ComboBox::from_id_salt("adapter_select_combo")
                    .selected_text(selected_label)
                    .width(210.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut app.config.network.selected_adapter,
                                None,
                                "All Active Physical Adapters",
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        for a in &app.adapters {
                            let label = format!(
                                "{} ({}){}",
                                a.alias,
                                a.kind.label(),
                                if a.is_connected { "" } else { " [Offline]" }
                            );
                            if ui
                                .selectable_value(
                                    &mut app.config.network.selected_adapter,
                                    Some(a.id.clone()),
                                    label,
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
            },
        );
        row_divider(ui);
        setting_row(
            ui,
            "Update interval",
            "How frequently network speeds are sampled.",
            true,
            |ui| {
                let mut interval_ms = app.config.network.update_interval_ms;
                if ui
                    .add(egui::Slider::new(&mut interval_ms, 500..=5000).suffix(" ms"))
                    .changed()
                {
                    app.config.network.update_interval_ms = interval_ms;
                    changed = true;
                }
            },
        );
    });

    section_card(ui, "WINDOWS STARTUP", |ui| {
        setting_row(
            ui,
            "Start automatically with Windows",
            "Launch silently in the background when you sign in.",
            true,
            |ui| {
                if toggle_switch(ui, &mut app.config.general.start_with_windows).changed() {
                    match set_startup_enabled(app.config.general.start_with_windows) {
                        Ok(()) => {
                            changed = true;
                            app.set_status(if app.config.general.start_with_windows {
                                "Enabled automatic startup with Windows."
                            } else {
                                "Disabled automatic startup with Windows."
                            });
                        }
                        Err(e) => {
                            app.config.general.start_with_windows =
                                !app.config.general.start_with_windows;
                            app.set_status(format!("Startup update failed: {e}"));
                        }
                    }
                }
            },
        );
    });

    changed
}

fn render_reset(app: &mut UiApp, ui: &mut Ui) -> bool {
    let mut changed = false;

    section_card(ui, "RESET CONFIGURATION", |ui| {
        setting_row(
            ui,
            "Reset indicator position",
            "Return the floating widget to the default taskbar position.",
            true,
            |ui| {
                if ui.button("Reset Position").clicked() {
                    app.config.overlay.x = None;
                    app.config.overlay.y = None;
                    let _ = app.config.save();
                    notify_overlay_reset_position();
                    app.set_status("Indicator position reset to taskbar.");
                }
            },
        );
        row_divider(ui);
        setting_row(
            ui,
            "Reset all settings",
            "Restore all appearance, color, and behavior settings to factory defaults.",
            true,
            |ui| {
                if ui.button("Reset All Defaults").clicked() {
                    let startup = app.config.general.start_with_windows;
                    app.config = AppConfig::default();
                    app.config.general.start_with_windows = startup;
                    changed = true;
                    app.set_status("All settings reset to defaults.");
                }
            },
        );
    });

    changed
}

fn reset_current_section(app: &mut UiApp, ctx: &egui::Context) {
    let def = AppearanceConfig::default();
    match app.settings_section {
        SettingsSection::TextAndUnits => {
            app.config.appearance.font_family = def.font_family;
            app.config.appearance.font_size = def.font_size;
            app.config.appearance.font_weight = def.font_weight;
            app.config.appearance.speed_unit = def.speed_unit;
            app.config.appearance.decimal_places = def.decimal_places;
            app.config.appearance.arrow_style = def.arrow_style;
            app.config.appearance.custom_upload_arrow = def.custom_upload_arrow;
            app.config.appearance.custom_download_arrow = def.custom_download_arrow;
        }
        SettingsSection::Layout => {
            app.config.appearance.width = def.width;
            app.config.appearance.height = def.height;
            app.config.appearance.line_spacing = def.line_spacing;
            app.config.appearance.corner_radius = def.corner_radius;
            app.config.appearance.horizontal_align = def.horizontal_align;
            app.config.appearance.vertical_align = def.vertical_align;
        }
        SettingsSection::Colors => {
            app.config.appearance.theme = def.theme;
            app.config.appearance.upload_color = def.upload_color;
            app.config.appearance.download_color = def.download_color;
            app.config.appearance.upload_arrow_color = def.upload_arrow_color;
            app.config.appearance.download_arrow_color = def.download_arrow_color;
            app.config.appearance.background_color = def.background_color;
            app.config.appearance.overall_opacity = def.overall_opacity;
            app.config.dynamic_colors = DynamicColorConfig::default();
        }
        SettingsSection::Behavior => {
            app.config.overlay = Default::default();
            notify_overlay_reset_position();
        }
        SettingsSection::AppAppearance => {
            app.config.general.ui_font_family = "Segoe UI".to_string();
            apply_ui_font(ctx, &app.config.general.ui_font_family);
        }
        SettingsSection::NetworkAndStartup => {
            app.config.network = Default::default();
        }
        SettingsSection::Reset => {
            let startup = app.config.general.start_with_windows;
            app.config = AppConfig::default();
            app.config.general.start_with_windows = startup;
            apply_ui_font(ctx, &app.config.general.ui_font_family);
        }
    }
}
