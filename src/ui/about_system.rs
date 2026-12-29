use crate::config::format_bytes;
use crate::system_info::SystemHardwareInfo;
use crate::ui::{icons, UiApp};
use egui::{Color32, ProgressBar, RichText, Rounding, Stroke, Ui};

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(Color32::from_rgb(28, 32, 42))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(48, 56, 72)))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(12.0))
}

fn kv_row(ui: &mut Ui, label: &str, value: &str) {
    ui.label(RichText::new(label).color(Color32::from_rgb(156, 163, 175)));
    let display = if value.trim().is_empty() { "—" } else { value };
    ui.label(RichText::new(display).color(Color32::WHITE).strong());
    ui.end_row();
}

fn format_gb(bytes: u64) -> String {
    if bytes == 0 {
        return "—".to_string();
    }
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1000.0 {
        format!("{:.2} TB", gb / 1024.0)
    } else if gb >= 10.0 {
        format!("{:.1} GB", gb)
    } else {
        format!("{:.2} GB", gb)
    }
}

fn build_copy_summary(info: &SystemHardwareInfo) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Computer: {} ({} {})", info.computer_name, info.manufacturer, info.model));
    lines.push(format!("OS: {} (Build {})", info.os_name, info.os_build));
    lines.push(format!(
        "CPU: {} ({}C/{}T @ {:.2} GHz)",
        info.cpu_name,
        info.cpu_cores,
        info.cpu_threads,
        info.cpu_max_mhz as f64 / 1000.0
    ));
    if !info.gpus.is_empty() {
        lines.push(format!("GPU: {}", info.gpus.join(", ")));
    }
    lines.push(format!(
        "RAM: {} ({} DIMMs)",
        format_gb(info.total_ram_bytes),
        info.ram_modules.len()
    ));
    for d in &info.physical_disks {
        lines.push(format!(
            "Disk: {} [{} / {}] {} ({})",
            d.model,
            d.media_type,
            d.bus_type,
            format_gb(d.size_bytes),
            d.health_status
        ));
    }
    if info.battery.present {
        let health = info
            .battery
            .health_percent()
            .map(|h| format!("{h:.1}%"))
            .unwrap_or_else(|| "N/A".to_string());
        lines.push(format!(
            "Battery: {}% ({}), Health: {}, Design: {} mWh, Full: {} mWh, Cycles: {}",
            info.battery.charge_percent,
            info.battery.status,
            health,
            info.battery.design_capacity_mwh,
            info.battery.full_charge_capacity_mwh,
            info.battery.cycle_count
        ));
    }
    lines.join("\n")
}

pub fn render_about_system(app: &mut UiApp, ui: &mut Ui) {
    // Trigger initial background fetch on first open
    if app.system_info.is_none() && !app.system_info_loading && app.system_info_error.is_none() {
        app.trigger_system_info_refresh();
    }

    // Header bar
    ui.horizontal(|ui| {
        ui.label(RichText::new("About System").size(18.0).strong().color(Color32::WHITE));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!app.system_info_loading, egui::Button::new("Refresh"))
                .clicked()
            {
                app.trigger_system_info_refresh();
            }
            if let Some(info) = &app.system_info {
                if ui.button("Copy Specs").clicked() {
                    let summary = build_copy_summary(info);
                    ui.output_mut(|o| o.copied_text = summary);
                    app.set_status("Copied system hardware specs to clipboard.");
                }
            }
        });
    });

    ui.add_space(8.0);

    if app.system_info_loading && app.system_info.is_none() {
        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add_space(6.0);
                ui.label("Collecting Windows hardware, RAM DIMMs, storage, and battery health...");
            });
        });
        return;
    }

    if let Some(err) = &app.system_info_error {
        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(format!("Could not read system info: {err}")).color(Color32::from_rgb(248, 113, 113)));
        });
        return;
    }

    let Some(info) = app.system_info.clone() else {
        return;
    };

    let wide = ui.available_width() >= 640.0;

        // Row 1: System & OS | Processor & Graphics (2 columns on wide, stacked on narrow)
        let draw_os_card = |ui: &mut Ui| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if wide {
                    ui.set_min_height(155.0);
                }
                ui.label(
                    RichText::new("System & Operating System")
                        .strong()
                        .color(Color32::from_rgb(56, 189, 248)),
                );
                ui.add_space(6.0);
                egui::Grid::new("sys_os_grid")
                    .num_columns(2)
                    .spacing([16.0, 5.0])
                    .striped(true)
                    .show(ui, |ui| {
                        kv_row(ui, "Computer Name", &info.computer_name);
                        let hw_model = format!("{} {}", info.manufacturer, info.model);
                        kv_row(ui, "System Model", hw_model.trim());
                        kv_row(ui, "OS", &info.os_name);
                        let ver = if info.os_build.is_empty() {
                            info.os_version.clone()
                        } else {
                            format!("{} (Build {})", info.os_version, info.os_build)
                        };
                        kv_row(ui, "Version", &ver);
                        kv_row(ui, "Uptime", &info.uptime_text);
                        kv_row(ui, "BIOS", &info.bios_version);
                    });
            });
        };

        let draw_cpu_card = |ui: &mut Ui| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if wide {
                    ui.set_min_height(155.0);
                }
                ui.label(
                    RichText::new("Processor & Graphics")
                        .strong()
                        .color(Color32::from_rgb(167, 139, 250)),
                );
                ui.add_space(6.0);
                egui::Grid::new("sys_cpu_grid")
                    .num_columns(2)
                    .spacing([16.0, 5.0])
                    .striped(true)
                    .show(ui, |ui| {
                        kv_row(ui, "Processor", &info.cpu_name);
                        kv_row(
                            ui,
                            "Cores / Threads",
                            &format!("{} Cores / {} Logical Processors", info.cpu_cores, info.cpu_threads),
                        );
                        let clk = if info.cpu_max_mhz > 0 {
                            format!("{:.2} GHz ({} MHz)", info.cpu_max_mhz as f64 / 1000.0, info.cpu_max_mhz)
                        } else {
                            "—".to_string()
                        };
                        kv_row(ui, "Max Clock", &clk);
                        if info.gpus.is_empty() {
                            kv_row(ui, "Graphics (GPU)", "—");
                        } else {
                            for (i, g) in info.gpus.iter().enumerate() {
                                let lbl = if i == 0 {
                                    "Graphics (GPU)".to_string()
                                } else {
                                    format!("GPU #{}", i + 1)
                                };
                                kv_row(ui, &lbl, g);
                            }
                        }
                    });
            });
        };

        if wide {
            ui.columns(2, |cols| {
                draw_os_card(&mut cols[0]);
                draw_cpu_card(&mut cols[1]);
            });
        } else {
            draw_os_card(ui);
            ui.add_space(10.0);
            draw_cpu_card(ui);
        }

        ui.add_space(10.0);

        // Row 2: Memory (RAM) — Total, Usage, Type, Speed, Total DIMMs, Makers + Per-DIMM table
        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let used_ram = info.total_ram_bytes.saturating_sub(info.free_ram_bytes);
            let ram_pct = if info.total_ram_bytes > 0 {
                (used_ram as f32 / info.total_ram_bytes as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let ram_type = info
                .ram_modules
                .first()
                .map(|m| m.memory_type_label())
                .unwrap_or("Unknown");
            let ram_speed = info
                .ram_modules
                .iter()
                .map(|m| m.speed_mhz)
                .max()
                .unwrap_or(0);
            let mut makers: Vec<String> = info
                .ram_modules
                .iter()
                .map(|m| m.manufacturer.clone())
                .filter(|m| !m.is_empty() && m != "Unknown")
                .collect();
            makers.sort();
            makers.dedup();
            let maker_str = if makers.is_empty() {
                "Unknown".to_string()
            } else {
                makers.join(", ")
            };
            let dimm_str = if info.total_dimm_slots > 0 {
                format!("{} of {} slots used", info.ram_modules.len(), info.total_dimm_slots)
            } else {
                format!("{} installed", info.ram_modules.len())
            };

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Memory (RAM)")
                        .strong()
                        .color(Color32::from_rgb(74, 222, 128)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "In Use: {} / {} ({:.0}%)",
                            format_gb(used_ram),
                            format_gb(info.total_ram_bytes),
                            ram_pct * 100.0
                        ))
                        .small()
                        .color(Color32::LIGHT_GRAY),
                    );
                });
            });

            ui.add_space(4.0);
            let ram_bar_col = if ram_pct > 0.85 {
                Color32::from_rgb(248, 113, 113)
            } else if ram_pct > 0.65 {
                Color32::from_rgb(250, 204, 21)
            } else {
                Color32::from_rgb(74, 222, 128)
            };
            ui.add(ProgressBar::new(ram_pct).fill(ram_bar_col).desired_height(8.0));

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Type:").color(Color32::GRAY));
                ui.label(RichText::new(ram_type).strong().color(Color32::WHITE));
                ui.add_space(12.0);

                ui.label(RichText::new("Speed:").color(Color32::GRAY));
                let spd = if ram_speed > 0 {
                    format!("{ram_speed} MHz")
                } else {
                    "—".to_string()
                };
                ui.label(RichText::new(spd).strong().color(Color32::WHITE));
                ui.add_space(12.0);

                ui.label(RichText::new("DIMMs:").color(Color32::GRAY));
                ui.label(RichText::new(dimm_str).strong().color(Color32::WHITE));
                ui.add_space(12.0);

                ui.label(RichText::new("Maker:").color(Color32::GRAY));
                ui.label(RichText::new(maker_str).strong().color(Color32::WHITE));
            });

            if !info.ram_modules.is_empty() {
                ui.add_space(8.0);
                egui::ScrollArea::horizontal()
                    .id_salt("ram_dimms_scroll")
                    .show(ui, |ui| {
                        egui::Grid::new("ram_dimms_grid")
                            .num_columns(6)
                            .spacing([14.0, 4.0])
                            .striped(true)
                            .show(ui, |ui| {
                                ui.label(RichText::new("Slot").strong().small());
                                ui.label(RichText::new("Capacity").strong().small());
                                ui.label(RichText::new("Type").strong().small());
                                ui.label(RichText::new("Speed").strong().small());
                                ui.label(RichText::new("Maker").strong().small());
                                ui.label(RichText::new("Part Number").strong().small());
                                ui.end_row();

                                for m in &info.ram_modules {
                                    ui.label(&m.slot);
                                    ui.label(format_gb(m.capacity_bytes));
                                    ui.label(m.memory_type_label());
                                    if m.speed_mhz > 0 {
                                        ui.label(format!("{} MHz", m.speed_mhz));
                                    } else {
                                        ui.label("—");
                                    }
                                    ui.label(&m.manufacturer);
                                    ui.label(if m.part_number.is_empty() {
                                        "—"
                                    } else {
                                        &m.part_number
                                    });
                                    ui.end_row();
                                }
                            });
                    });
            }
        });

        ui.add_space(10.0);

        // Row 3: Storage & Battery Health (2 columns on wide, stacked on narrow)
        let draw_storage_card = |ui: &mut Ui| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if wide {
                    ui.set_min_height(190.0);
                }
                ui.label(
                    RichText::new("Storage Drives")
                        .strong()
                        .color(Color32::from_rgb(251, 146, 60)),
                );
                ui.add_space(6.0);

                if !info.physical_disks.is_empty() {
                    egui::Grid::new("phys_disks_grid")
                        .num_columns(4)
                        .spacing([10.0, 4.0])
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Drive").strong().small());
                            ui.label(RichText::new("Type").strong().small());
                            ui.label(RichText::new("Size").strong().small());
                            ui.label(RichText::new("Health").strong().small());
                            ui.end_row();

                            for d in &info.physical_disks {
                                ui.label(&d.model);
                                ui.label(&d.media_type);
                                ui.label(format_gb(d.size_bytes));
                                let h_col = match d.health_status.as_str() {
                                    "Healthy" | "OK" => Color32::from_rgb(74, 222, 128),
                                    "Warning" => Color32::from_rgb(250, 204, 21),
                                    "Unhealthy" => Color32::from_rgb(248, 113, 113),
                                    _ => Color32::GRAY,
                                };
                                ui.horizontal(|ui| {
                                    icons::draw_status_dot(ui, 9.0, h_col);
                                    ui.label(RichText::new(&d.health_status).color(h_col));
                                });
                                ui.end_row();
                            }
                        });
                    ui.add_space(8.0);
                }

                if !info.volumes.is_empty() {
                    ui.label(RichText::new("Partitions").small().strong().color(Color32::GRAY));
                    ui.add_space(4.0);
                    for v in &info.volumes {
                        let used = v.total_bytes.saturating_sub(v.free_bytes);
                        let frac = if v.total_bytes > 0 {
                            (used as f32 / v.total_bytes as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{} ({})", v.letter, v.label))
                                    .strong()
                                    .small(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} free of {} [{}]",
                                            format_gb(v.free_bytes),
                                            format_gb(v.total_bytes),
                                            v.file_system
                                        ))
                                        .small()
                                        .color(Color32::LIGHT_GRAY),
                                    );
                                },
                            );
                        });
                        let col = if frac > 0.90 {
                            Color32::from_rgb(248, 113, 113)
                        } else if frac > 0.75 {
                            Color32::from_rgb(250, 204, 21)
                        } else {
                            Color32::from_rgb(56, 189, 248)
                        };
                        ui.add(ProgressBar::new(frac).fill(col).desired_height(6.0));
                        ui.add_space(4.0);
                    }
                }
            });
        };

        let draw_battery_card = |ui: &mut Ui| {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if wide {
                    ui.set_min_height(190.0);
                }
                ui.label(
                    RichText::new("Battery & Power Health")
                        .strong()
                        .color(Color32::from_rgb(250, 204, 21)),
                );
                ui.add_space(6.0);

                if !info.battery.present {
                    ui.label(
                        RichText::new("No battery detected (Desktop / AC-only system).")
                            .color(Color32::GRAY),
                    );
                } else {
                    let b = &info.battery;
                    if let Some(health) = b.health_percent() {
                        let health_col = if health >= 80.0 {
                            Color32::from_rgb(74, 222, 128)
                        } else if health >= 60.0 {
                            Color32::from_rgb(250, 204, 21)
                        } else {
                            Color32::from_rgb(248, 113, 113)
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Battery Health:").color(Color32::GRAY));
                            ui.label(
                                RichText::new(format!("{health:.1}%"))
                                    .size(16.0)
                                    .strong()
                                    .color(health_col),
                            );
                        });
                        ui.add(
                            ProgressBar::new((health / 100.0).clamp(0.0, 1.0))
                                .fill(health_col)
                                .desired_height(8.0),
                        );
                        ui.add_space(8.0);
                    }

                    egui::Grid::new("battery_grid")
                        .num_columns(2)
                        .spacing([16.0, 5.0])
                        .striped(true)
                        .show(ui, |ui| {
                            kv_row(
                                ui,
                                "Charge Level",
                                &format!("{}% ({})", b.charge_percent, b.status),
                            );
                            let design = if b.design_capacity_mwh > 0 {
                                format!("{} mWh", b.design_capacity_mwh)
                            } else {
                                "—".to_string()
                            };
                            kv_row(ui, "Design Capacity", &design);
                            let full = if b.full_charge_capacity_mwh > 0 {
                                format!("{} mWh", b.full_charge_capacity_mwh)
                            } else {
                                "—".to_string()
                            };
                            kv_row(ui, "Full Charge Cap.", &full);
                            let cycles = if b.cycle_count > 0 {
                                format!("{}", b.cycle_count)
                            } else {
                                "—".to_string()
                            };
                            kv_row(ui, "Cycle Count", &cycles);
                            kv_row(ui, "Battery Name", &b.name);
                            if !b.manufacturer.is_empty() {
                                kv_row(ui, "Manufacturer", &b.manufacturer);
                            }
                        });
                }
            });
        };

        if wide {
            ui.columns(2, |cols| {
                draw_storage_card(&mut cols[0]);
                draw_battery_card(&mut cols[1]);
            });
        } else {
            draw_storage_card(ui);
            ui.add_space(10.0);
            draw_battery_card(ui);
        }

        let _ = format_bytes;
}
