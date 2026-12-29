use egui::{ComboBox, Margin, ScrollArea, Ui, Vec2};
use t2a_types::{ClayTopologyMode, EngineTarget, SsaaFactor, TextureResolution};

use crate::channel_ops::truncate_chars;
use crate::fonts::{text_body, text_medium, text_mono, text_mono_medium};
use crate::icons::IconKind;
use crate::presets::BakePresetKind;
use crate::scorecard::render_parity_scorecard;
use crate::state::{RightInspectorTab, StudioBackend, StudioState, WorkbenchTab};
use crate::theme::{
    badge_chip, card_frame, hairline_divider, ink_toggle_chip, palette_for, section_heading,
    secondary_icon_button, segmented_button, segmented_track_frame, StudioPalette,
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

fn render_asset_summary_card(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    let title = state
        .loaded_job
        .as_ref()
        .and_then(|j| j.asset_ir.as_ref().map(|ir| ir.name.clone()))
        .unwrap_or_else(|| state.selected_fixture_id.clone());
    let short_title = if title.chars().count() <= 20 {
        title.clone()
    } else {
        format!("{}…", truncate_chars(&title, 19))
    };

    let stats_line = if let Some(ref job) = state.loaded_job {
        format!("{} tris · {} mats", job.total_triangles, job.materials.len())
    } else {
        format!("{} · Ready", state.entry_file)
    };

    let parity_state = state.loaded_job.as_ref().and_then(|j| j.parity_report.as_ref()).map(|r| r.passed);
    let (badge_lbl, bg, fg, border) = match parity_state {
        Some(true) => ("14/14 PASS", p.pass_bg, p.pass, p.pass_border),
        Some(false) => ("PARITY FAIL", p.fail_bg, p.fail, p.fail_border),
        None if state.loaded_job.as_ref().is_some_and(|j| j.sidecar_errors.contains_key("parity-report.json")) =>
            ("QA ERROR", p.fail_bg, p.fail, p.fail_border),
        None if state.loaded_job.as_ref().is_some_and(|j| j.glb_scene.is_some()) =>
            ("BAKED · NO QA", p.bg_recessed, p.ink_muted, p.border_subtle),
        None => ("UNBAKED", p.bg_recessed, p.ink_muted, p.border_subtle),
    };

    card_frame(p).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(text_medium(&short_title, 13.0, p.ink_primary))
                .on_hover_text(&title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                badge_chip(ui, badge_lbl, bg, fg, border);
            });
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(text_mono(stats_line, 11.5, p.ink_muted));
            if let Some(passed) = parity_state {
                let col = if passed { p.pass } else { p.fail };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(text_medium("Inspect Diff", 11.5, col)).clicked() {
                        state.active_tab = WorkbenchTab::ParityDiff;
                    }
                });
            }
        });
    });
}

pub(crate) fn render_target_chips(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    for (target, label) in EXPORT_TARGET_PRESETS {
        let enabled = state.options.targets.contains(&target);
        if ink_toggle_chip(ui, p, label, enabled).clicked() {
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
}

fn render_conversion_controls(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    let active_preset = BakePresetKind::detect(&state.options);
    section_heading(ui, p, "Quick Preset");
    ui.add_space(4.0);
    segmented_track_frame(p).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for preset in BakePresetKind::ALL_NAMED {
                if segmented_button(ui, p, preset.short_label(), active_preset == preset, 54.0)
                    .on_hover_text(preset.summary())
                    .clicked()
                {
                    preset.apply_to(&mut state.options);
                    state.status_banner = Some(format!("Applied preset: {}", preset.label()));
                }
            }
        });
    });
    ui.add_space(10.0);

    section_heading(ui, p, "Bake & Export");
    ui.add_space(6.0);
    egui::Grid::new("bake_controls_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(text_body("Resolution", 12.5, p.ink_muted));
            ComboBox::from_id_salt("opt_res")
                .width(136.0)
                .selected_text(text_mono_medium(
                    format!("{} px", state.options.resolution.pixels()),
                    12.0,
                    p.ink_primary,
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
                            text_mono(format!("{} px", res.pixels()), 12.0, p.ink_primary),
                        );
                    }
                });
            ui.end_row();

            ui.label(text_body("SSAA", 12.5, p.ink_muted));
            segmented_track_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for ssaa in [SsaaFactor::X1, SsaaFactor::X2, SsaaFactor::X4] {
                        let active = state.options.ssaa_factor == ssaa;
                        if segmented_button(ui, p, &format!("{}x", ssaa.multiplier()), active, 38.0).clicked() {
                            state.options.ssaa_factor = ssaa;
                        }
                    }
                });
            });
            ui.end_row();

            ui.label(text_body("Clay Mode", 12.5, p.ink_muted));
            let clay_lbl = match state.options.clay_mode {
                ClayTopologyMode::HardSurface => "Hard-Surface",
                ClayTopologyMode::Manifold => "Manifold",
                ClayTopologyMode::Quad => "Quad",
            };
            ComboBox::from_id_salt("opt_clay")
                .width(136.0)
                .selected_text(text_medium(clay_lbl, 12.0, p.ink_primary))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.options.clay_mode, ClayTopologyMode::HardSurface, "Hard-Surface");
                    ui.selectable_value(&mut state.options.clay_mode, ClayTopologyMode::Manifold, "Manifold");
                    ui.selectable_value(&mut state.options.clay_mode, ClayTopologyMode::Quad, "Quad");
                });
            ui.end_row();

            ui.label(text_body("Freeze Time", 12.5, p.ink_muted));
            ui.add(
                egui::DragValue::new(&mut state.options.freeze_time_sec)
                    .speed(0.05)
                    .range(0.0..=60.0)
                    .suffix(" s"),
            );
            ui.end_row();
        });

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
        ui.checkbox(&mut state.options.bake_ao, text_body("GPU BVH AO", 12.0, p.ink_primary));
        ui.checkbox(&mut state.options.run_parity_qa, text_body("14-View QA", 12.0, p.ink_primary));
        ui.checkbox(&mut state.options.adaptive_material_resolution, text_body("Adaptive Res", 12.0, p.ink_primary));
        ui.checkbox(&mut state.options.generate_lods, text_body("LODs", 12.0, p.ink_primary));
    });

    ui.add_space(8.0);
    ui.label(text_medium("Export Targets", 12.0, p.ink_muted));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        render_target_chips(ui, state, p);
    });

    ui.add_space(10.0);
    if secondary_icon_button(ui, p, IconKind::Settings, "Advanced Bake Settings...", state.show_settings_modal)
        .clicked()
    {
        state.show_settings_modal = true;
    }
}

fn render_qa_inspector(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    let report = state.loaded_job.as_ref().and_then(|j| j.parity_report.clone());
    if let Some(error) = state.loaded_job.as_ref().and_then(|j| j.sidecar_errors.get("parity-report.json")) {
        ui.label(text_body(error, 12.0, p.fail));
        return;
    }
    render_parity_scorecard(ui, p, report.as_ref());

    if let Some(ref rep) = report {
        if let Some(worst) = rep
            .views
            .iter()
            .max_by(|a, b| a.flip_mean.partial_cmp(&b.flip_mean).unwrap_or(std::cmp::Ordering::Equal))
        {
            ui.add_space(10.0);
            card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(text_medium("Worst View", 12.0, p.ink_muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(text_mono_medium(format!("FLIP {:.4}", worst.flip_mean), 12.0, p.ink_primary));
                    });
                });
                ui.add_space(2.0);
                ui.label(text_mono(
                    format!("View {:02} ({:?}) · IoU {:.4} · dE00 {:.2}", worst.view.index(), worst.view, worst.silhouette_iou, worst.albedo_delta_e00_mean),
                    11.5,
                    p.ink_secondary,
                ));
                ui.add_space(6.0);
                if secondary_icon_button(ui, p, IconKind::SplitDiff, "Inspect Worst View in Diff", false).clicked() {
                    state.diff_view_idx = worst.view.index();
                    state.active_tab = WorkbenchTab::ParityDiff;
                }
            });
        }
    }
}

pub fn show_right_pane(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    use RightInspectorTab::*;
    let p = palette_for(state.theme_grade);
    segmented_track_frame(p).show(ui, |ui| {
        for pair in [[(Customize, "Customize"), (PhysicsLight, "Motion & light")],
                     [(BakeExport, "Bake & Export"), (ParityQa, "Parity QA")]] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let w = (ui.available_width() - 4.0) * 0.5;
                for (tab, name) in pair {
                    if segmented_button(ui, p, name, state.right_inspector == tab, w).clicked() {
                        state.right_inspector = tab;
                    }
                }
            });
        }
    });
    ui.add_space(8.0);
    hairline_divider(ui, p);
    ScrollArea::vertical().id_salt(("inspector", state.right_inspector as u8))
        .auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            if matches!(state.right_inspector, BakeExport | ParityQa) {
                render_asset_summary_card(ui, state, p);
                ui.add_space(8.0);
            }
            match state.right_inspector {
                Customize => crate::wardrobe_panel::show(ui, state, backend),
                PhysicsLight => crate::physics_lighting_panel::show(ui, state, backend),
                BakeExport => render_conversion_controls(ui, state, p),
                ParityQa => render_qa_inspector(ui, state, p),
            }
        });
}
