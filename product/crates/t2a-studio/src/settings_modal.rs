use egui::{
    Align2, Area, Color32, ComboBox, CornerRadius, Id, Order, Pos2, Sense, Stroke, Vec2, Window,
};
use t2a_ir::default_conversion_options;
use t2a_types::{ClayTopologyMode, ComputeTier, EngineTarget, SsaaFactor, TextureResolution};

use crate::fonts::{text_body, text_medium, text_mono};
use crate::icons::IconKind;
use crate::presets::BakePresetKind;
use crate::right_pane::EXPORT_TARGET_PRESETS;
use crate::state::{SettingsModalTab, StudioState};
use crate::theme::{
    hairline_divider, ink_toggle_chip, palette_for, primary_cta_button, secondary_icon_button,
    segmented_button, segmented_track_frame, StudioPalette,
};

fn render_baker_tab(ui: &mut egui::Ui, state: &mut StudioState, p: &StudioPalette) {
    egui::Grid::new("settings_baker_grid")
        .num_columns(2)
        .spacing([16.0, 10.0])
        .show(ui, |ui| {
            ui.label(text_body("Texture Resolution", 12.5, p.ink_muted));
            segmented_track_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for res in [
                        TextureResolution::Res512,
                        TextureResolution::Res1024,
                        TextureResolution::Res2048,
                        TextureResolution::Res4096,
                        TextureResolution::Res8192,
                    ] {
                        let active = state.options.resolution == res;
                        if segmented_button(ui, p, &format!("{}px", res.pixels()), active, 52.0).clicked() {
                            state.options.resolution = res;
                        }
                    }
                });
            });
            ui.end_row();

            ui.label(text_body("Supersampling (SSAA)", 12.5, p.ink_muted));
            segmented_track_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for s in [SsaaFactor::X1, SsaaFactor::X2, SsaaFactor::X4] {
                        if segmented_button(ui, p, &format!("{}x", s.multiplier()), state.options.ssaa_factor == s, 44.0).clicked() {
                            state.options.ssaa_factor = s;
                        }
                    }
                });
            });
            ui.end_row();

            ui.label(text_body("Texel Density (px/m)", 12.5, p.ink_muted));
            ui.add(
                egui::DragValue::new(&mut state.options.texels_per_unit)
                    .range(64.0..=4096.0)
                    .speed(16.0)
                    .suffix(" px/m"),
            );
            ui.end_row();

            ui.label(text_body("AO Ray Count", 12.5, p.ink_muted));
            ui.add_enabled(
                state.options.bake_ao,
                egui::DragValue::new(&mut state.options.ao_ray_count)
                    .range(8..=256)
                    .speed(4)
                    .suffix(" rays"),
            );
            ui.end_row();
        });

    ui.add_space(10.0);
    ui.checkbox(&mut state.options.bake_ao, text_body("Enable GPU BVH Ambient Occlusion", 12.5, p.ink_primary));
    ui.checkbox(&mut state.options.adaptive_material_resolution, text_body("Adaptive Per-Material Atlas Resolution", 12.5, p.ink_primary));
    ui.checkbox(&mut state.options.run_parity_qa, text_body("Run 14-View Pure-Rust FLIP Parity QA", 12.5, p.ink_primary));
}

fn render_geometry_tab(ui: &mut egui::Ui, state: &mut StudioState, p: &StudioPalette) {
    egui::Grid::new("settings_geom_grid")
        .num_columns(2)
        .spacing([16.0, 10.0])
        .show(ui, |ui| {
            ui.label(text_body("Clay Topology Mode", 12.5, p.ink_muted));
            segmented_track_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (mode, lbl) in [
                        (ClayTopologyMode::HardSurface, "Hard-Surface"),
                        (ClayTopologyMode::Manifold, "Manifold"),
                        (ClayTopologyMode::Quad, "Quad"),
                    ] {
                        if segmented_button(ui, p, lbl, state.options.clay_mode == mode, 84.0).clicked() {
                            state.options.clay_mode = mode;
                        }
                    }
                });
            });
            ui.end_row();

            ui.label(text_body("Normal Crease Angle", 12.5, p.ink_muted));
            ui.add(
                egui::DragValue::new(&mut state.options.crease_angle_deg)
                    .range(0.0..=180.0)
                    .speed(1.0)
                    .suffix(" deg"),
            );
            ui.end_row();

            ui.label(text_body("Quad Remesh Target", 12.5, p.ink_muted));
            ui.horizontal(|ui| {
                let mut custom_quad = state.options.quad_target_faces.is_some();
                if ui.checkbox(&mut custom_quad, text_body("Override faces", 12.0, p.ink_primary)).changed() {
                    state.options.quad_target_faces = custom_quad.then_some(12_000);
                }
                if let Some(ref mut faces) = state.options.quad_target_faces {
                    ui.add(egui::DragValue::new(faces).range(500..=500_000).speed(250));
                }
            });
            ui.end_row();

            ui.label(text_body("Freeze Animation Time", 12.5, p.ink_muted));
            ui.add(
                egui::DragValue::new(&mut state.options.freeze_time_sec)
                    .range(0.0..=120.0)
                    .speed(0.05)
                    .suffix(" s"),
            );
            ui.end_row();

            ui.label(text_body("Freeze Frame Index", 12.5, p.ink_muted));
            ui.add(egui::DragValue::new(&mut state.options.freeze_frame_index).range(0..=3600));
            ui.end_row();

            ui.label(text_body("Deterministic RNG Seed", 12.5, p.ink_muted));
            ui.add(egui::DragValue::new(&mut state.options.seed));
            ui.end_row();
        });

    ui.add_space(10.0);
    ui.checkbox(&mut state.options.generate_lods, text_body("Generate LOD1/LOD2 Meshopt Simplification Chains", 12.5, p.ink_primary));
    ui.checkbox(&mut state.options.include_headless_recipe, text_body("Emit HeadlessRecipe + reproduce.ps1/.sh", 12.5, p.ink_primary));
}

fn render_targets_tab(ui: &mut egui::Ui, state: &mut StudioState, p: &StudioPalette) {
    ui.label(text_medium("Enabled Export Targets", 12.5, p.ink_primary));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        let _ = ink_toggle_chip(ui, p, "Canonical GLB (Required)", true);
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
    });

    ui.add_space(12.0);
    hairline_divider(ui, p);
    ui.add_space(10.0);

    egui::Grid::new("settings_targets_grid")
        .num_columns(2)
        .spacing([16.0, 10.0])
        .show(ui, |ui| {
            ui.label(text_body("Compute Tier", 12.5, p.ink_muted));
            let tier_lbl = match state.options.compute_tier {
                ComputeTier::Local => "Local GPU (RTX 5080)",
                ComputeTier::ColabCpu => "Colab CPU",
                ComputeTier::ColabT4 => "Colab T4 (16 GB)",
                ComputeTier::ColabL4 => "Colab L4 (24 GB)",
                ComputeTier::ColabG4 => "Colab G4 Blackwell (96 GB)",
                ComputeTier::Cloud => "Cloud Burst",
            };
            ComboBox::from_id_salt("settings_compute_tier")
                .width(210.0)
                .selected_text(text_medium(tier_lbl, 12.0, p.ink_primary))
                .show_ui(ui, |ui| {
                    for (t, lbl) in [
                        (ComputeTier::Local, "Local GPU (RTX 5080)"),
                        (ComputeTier::ColabCpu, "Colab CPU"),
                        (ComputeTier::ColabT4, "Colab T4 (16 GB)"),
                        (ComputeTier::ColabL4, "Colab L4 (24 GB)"),
                        (ComputeTier::ColabG4, "Colab G4 Blackwell (96 GB)"),
                    ] {
                        ui.selectable_value(&mut state.options.compute_tier, t, text_body(lbl, 12.0, p.ink_primary));
                    }
                });
            ui.end_row();

            ui.label(text_body("Roblox Stud Scale", 12.5, p.ink_muted));
            ui.add(
                egui::DragValue::new(&mut state.options.roblox_stud_scale)
                    .range(0.1..=20.0)
                    .speed(0.05)
                    .suffix(" studs/m"),
            );
            ui.end_row();

            ui.label(text_body("Max Tris / MeshPart", 12.5, p.ink_muted));
            ui.add(
                egui::DragValue::new(&mut state.options.max_triangles_per_part)
                    .range(1000..=20_000)
                    .speed(500)
                    .suffix(" tris"),
            );
            ui.end_row();
        });
}

pub fn show_settings_modal(ctx: &egui::Context, state: &mut StudioState) {
    if !state.show_settings_modal {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.show_settings_modal = false;
        return;
    }

    let p = palette_for(state.theme_grade);
    let screen = ctx.content_rect();
    let scrim = if p.is_dark {
        Color32::from_rgba_unmultiplied(6, 7, 9, 172)
    } else {
        Color32::from_rgba_unmultiplied(11, 12, 14, 108)
    };
    Area::new(Id::NULL.with("t2a_settings_modal_backdrop"))
        .order(Order::Middle)
        .fade_in(false)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, scrim);
        });

    let mut open = state.show_settings_modal;
    let default_w = 590.0_f32.min((screen.width() - 48.0).max(460.0));
    let pos = Pos2::new((screen.center().x - default_w * 0.5).max(16.0), (screen.center().y - 245.0).max(52.0));

    Window::new("Bake & Export Settings")
        .open(&mut open)
        .collapsible(false)
        .order(Order::Foreground)
        .fade_in(false)
        .resizable(true)
        .default_width(default_w)
        .default_pos(pos)
        .pivot(Align2::LEFT_TOP)
        .show(ctx, |ui| {
            let active_preset = BakePresetKind::detect(&state.options);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                ui.label(text_medium("Preset:", 12.0, p.ink_muted));
                segmented_track_frame(p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for preset in BakePresetKind::ALL_NAMED {
                            if segmented_button(ui, p, preset.label(), active_preset == preset, 0.0).clicked() {
                                preset.apply_to(&mut state.options);
                            }
                        }
                    });
                });
                ui.label(text_mono(active_preset.label(), 11.5, p.accent));
            });

            ui.add_space(10.0);
            segmented_track_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let tabs = [
                        (SettingsModalTab::Baker, "Baker & UV"),
                        (SettingsModalTab::Geometry, "Geometry & Frame"),
                        (SettingsModalTab::Targets, "Targets & Roblox"),
                    ];
                    for (tab, lbl) in tabs {
                        if segmented_button(ui, p, lbl, state.settings_tab == tab, 130.0).clicked() {
                            state.settings_tab = tab;
                        }
                    }
                });
            });

            ui.add_space(10.0);
            hairline_divider(ui, p);
            ui.add_space(10.0);

            match state.settings_tab {
                SettingsModalTab::Baker => render_baker_tab(ui, state, p),
                SettingsModalTab::Geometry => render_geometry_tab(ui, state, p),
                SettingsModalTab::Targets => render_targets_tab(ui, state, p),
            }

            ui.add_space(12.0);
            hairline_divider(ui, p);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if secondary_icon_button(ui, p, IconKind::Refresh, "Reset Defaults", false).clicked() {
                    state.options = default_conversion_options();
                    state.status_banner = Some("Restored default bake & export settings".to_string());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_cta_button(ui, p, "Apply & Close").clicked() {
                        state.show_settings_modal = false;
                    }
                });
            });
        });

    state.show_settings_modal = open;
    let _ = Stroke::NONE;
}
