use egui::{Color32, ComboBox, CornerRadius, ProgressBar, ScrollArea, Stroke, Ui, Vec2};
use t2a_types::{ClayTopologyMode, EngineTarget, JobStatus, SsaaFactor, TextureResolution};

use crate::channel_ops::truncate_chars;
use crate::fonts::{text_body, text_medium, text_mono, text_mono_medium};
use crate::scorecard::render_parity_scorecard;
use crate::state::{StudioBackend, StudioState};
use crate::theme::{
    hairline_divider, section_heading, BG_ELEVATED, BG_HOVER, BORDER, BRONZE, BRONZE_TINT, CRIMSON,
    EMERALD, ICE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub const EXPORT_TARGET_PRESETS: [(EngineTarget, &str); 7] = [
    (EngineTarget::Ue5, "UE5"),
    (EngineTarget::Unity, "Unity 6"),
    (EngineTarget::Godot, "Godot 4"),
    (EngineTarget::Roblox, "Roblox"),
    (EngineTarget::Web, "Web"),
    (EngineTarget::R3f, "R3F (.tsx)"),
    (EngineTarget::Usdz, "USDZ"),
];

fn render_conversion_controls(ui: &mut Ui, state: &mut StudioState) {
    section_heading(ui, "Bake & Export");
    ui.add_space(6.0);

    egui::Grid::new("bake_controls_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(text_body("Resolution", 12.5, TEXT_MUTED));
            ComboBox::from_id_salt("opt_res")
                .width(136.0)
                .selected_text(text_mono_medium(
                    format!("{} px", state.options.resolution.pixels()),
                    12.0,
                    TEXT_PRIMARY,
                ))
                .show_ui(ui, |ui| {
                    for res in [
                        TextureResolution::Res512,
                        TextureResolution::Res1024,
                        TextureResolution::Res2048,
                        TextureResolution::Res4096,
                    ] {
                        ui.selectable_value(
                            &mut state.options.resolution,
                            res,
                            text_mono(format!("{} px", res.pixels()), 12.0, TEXT_PRIMARY),
                        );
                    }
                });
            ui.end_row();

            ui.label(text_body("SSAA", 12.5, TEXT_MUTED));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for ssaa in [SsaaFactor::X1, SsaaFactor::X2, SsaaFactor::X4] {
                    let active = state.options.ssaa_factor == ssaa;
                    let fill = if active { BRONZE_TINT } else { BG_ELEVATED };
                    let stroke = Stroke::new(1.0, if active { BRONZE } else { BORDER });
                    let fg = if active { BRONZE } else { TEXT_SECONDARY };
                    if ui
                        .add(
                            egui::Button::new(text_mono_medium(format!("{}x", ssaa.multiplier()), 12.0, fg))
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(4))
                                .min_size(Vec2::new(38.0, 24.0)),
                        )
                        .clicked()
                    {
                        state.options.ssaa_factor = ssaa;
                    }
                }
            });
            ui.end_row();

            ui.label(text_body("Clay Mode", 12.5, TEXT_MUTED));
            let clay_lbl = match state.options.clay_mode {
                ClayTopologyMode::HardSurface => "Hard-Surface",
                ClayTopologyMode::Manifold => "Manifold",
                ClayTopologyMode::Quad => "Quad",
            };
            ComboBox::from_id_salt("opt_clay")
                .width(136.0)
                .selected_text(text_medium(clay_lbl, 12.0, TEXT_PRIMARY))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.options.clay_mode, ClayTopologyMode::HardSurface, "Hard-Surface");
                    ui.selectable_value(&mut state.options.clay_mode, ClayTopologyMode::Manifold, "Manifold");
                    ui.selectable_value(&mut state.options.clay_mode, ClayTopologyMode::Quad, "Quad");
                });
            ui.end_row();

            ui.label(text_body("Freeze Time", 12.5, TEXT_MUTED));
            ui.add(
                egui::DragValue::new(&mut state.options.freeze_time_sec)
                    .speed(0.05)
                    .range(0.0..=60.0)
                    .suffix(" s"),
            );
            ui.end_row();
        });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.checkbox(&mut state.options.bake_ao, text_body("GPU BVH AO", 12.0, TEXT_PRIMARY));
        ui.checkbox(&mut state.options.run_parity_qa, text_body("14-View QA", 12.0, TEXT_PRIMARY));
    });

    ui.add_space(8.0);
    ui.label(text_medium("Export Targets", 12.0, TEXT_MUTED));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        for (target, label) in EXPORT_TARGET_PRESETS {
            let enabled = state.options.targets.contains(&target);
            let fill = if enabled { BRONZE_TINT } else { BG_ELEVATED };
            let stroke = Stroke::new(1.0, if enabled { BRONZE } else { BORDER });
            let fg = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
            if ui
                .add(
                    egui::Button::new(text_medium(label, 12.0, fg))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(4))
                        .min_size(Vec2::new(0.0, 24.0)),
                )
                .clicked()
            {
                if enabled {
                    state.options.targets.retain(|&t| t != target);
                } else {
                    state.options.targets.push(target);
                }
                if !state.options.targets.contains(&EngineTarget::CanonicalGlb) {
                    state.options.targets.insert(0, EngineTarget::CanonicalGlb);
                }
            }
        }
    });
}

fn render_telemetry_timeline(ui: &mut Ui, state: &StudioState) {
    ui.horizontal(|ui| {
        section_heading(ui, "Pipeline Telemetry");
        let (pct, col) = if state.is_running_job {
            (format!("{:.0}%", state.job_progress_pct), BRONZE)
        } else if state.loaded_job.is_some() {
            ("READY".to_string(), EMERALD)
        } else {
            ("IDLE".to_string(), TEXT_MUTED)
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(text_mono_medium(pct, 11.5, col));
        });
    });
    ui.add_space(6.0);

    let frac = if state.is_running_job {
        (state.job_progress_pct / 100.0).clamp(0.02, 1.0)
    } else if state.loaded_job.is_some() {
        1.0
    } else {
        0.0
    };
    let bar_fill = if state.is_running_job {
        BRONZE
    } else if state.loaded_job.is_some() {
        EMERALD
    } else {
        Color32::TRANSPARENT
    };
    ui.add(ProgressBar::new(frac).desired_height(4.0).fill(bar_fill));
    ui.add_space(6.0);

    if state.job_events.is_empty() {
        ui.label(text_body(
            "Stage telemetry streams live during translation and baking.",
            12.0,
            TEXT_MUTED,
        ));
    } else {
        let render_rows = |ui: &mut Ui| {
            for ev in &state.job_events {
                let col = match ev.status {
                    JobStatus::Completed => EMERALD,
                    JobStatus::Failed | JobStatus::Cancelled => CRIMSON,
                    _ => ICE,
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                    ui.label(text_mono_medium(format!("{:3.0}%", ev.progress_pct), 11.5, col));
                    ui.label(text_body(&ev.message, 11.5, TEXT_SECONDARY));
                });
            }
        };
        if state.job_events.len() > 6 {
            ScrollArea::vertical()
                .id_salt("telemetry_events_scroll")
                .max_height(156.0)
                .stick_to_bottom(true)
                .show(ui, render_rows);
        } else {
            render_rows(ui);
        }
    }
}

fn render_job_history(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    ui.horizontal(|ui| {
        section_heading(ui, "Job History");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(text_medium("Refresh", 11.5, TEXT_SECONDARY))
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(4)),
                )
                .clicked()
            {
                backend.spawn_refresh_history();
            }
        });
    });
    ui.add_space(6.0);

    if state.job_history.is_empty() {
        ui.label(text_body("No recorded SQLite jobs yet.", 12.0, TEXT_MUTED));
        return;
    }

    let mut load_dir: Option<std::path::PathBuf> = None;
    ScrollArea::vertical()
        .id_salt("job_history_scroll")
        .max_height(160.0)
        .show(ui, |ui| {
            for row in &state.job_history {
                let badge_col = match row.parity_passed {
                    Some(true) => EMERALD,
                    Some(false) => CRIMSON,
                    None if row.status == JobStatus::Completed => ICE,
                    None => BRONZE,
                };
                let flip_str = row
                    .flip_mean
                    .map(|f| format!("FLIP {f:.4}"))
                    .unwrap_or_else(|| format!("{:?}", row.status));
                ui.horizontal(|ui| {
                    let short_name = if row.asset_name.chars().count() <= 18 {
                        row.asset_name.clone()
                    } else {
                        format!("{}…", truncate_chars(&row.asset_name, 17))
                    };
                    ui.label(text_medium(short_name, 12.0, TEXT_PRIMARY))
                        .on_hover_text(&row.asset_name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(text_medium("Load", 11.5, ICE))
                                    .fill(BG_HOVER)
                                    .stroke(Stroke::new(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(4)),
                            )
                            .clicked()
                        {
                            if let Some(ref mgr) = backend.manager {
                                if let Ok(dir) = mgr.artifact_store().job_dir(&row.job_id) {
                                    load_dir = Some(dir);
                                }
                            }
                        }
                        ui.label(text_mono_medium(flip_str, 11.5, badge_col));
                    });
                });
                ui.add_space(4.0);
                hairline_divider(ui);
                ui.add_space(4.0);
            }
        });
    if let Some(dir) = load_dir {
        state.load_job_from_dir(&dir);
    }
}

pub fn show_right_pane(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    ScrollArea::vertical()
        .id_salt("right_pane_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if state.show_history {
                render_job_history(ui, state, backend);
                ui.add_space(8.0);
                hairline_divider(ui);
                ui.add_space(7.0);
            }
            let report = state.loaded_job.as_ref().and_then(|j| j.parity_report.clone());
            render_parity_scorecard(ui, report.as_ref());
            ui.add_space(8.0);
            hairline_divider(ui);
            ui.add_space(7.0);
            render_conversion_controls(ui, state);
            ui.add_space(8.0);
            hairline_divider(ui);
            ui.add_space(7.0);
            render_telemetry_timeline(ui, state);
        });
}
