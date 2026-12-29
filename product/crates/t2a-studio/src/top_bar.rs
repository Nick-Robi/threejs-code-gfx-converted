use egui::{ComboBox, Ui, Vec2};
use t2a_ir::GoldFixtureDescriptor;
use t2a_types::RendererMode;

pub use crate::hardware_health::{
    evaluate_hardware_health, render_health_trigger, show_hardware_popover, HardwareHealthSummary,
    HealthLevel,
};
use crate::fonts::{text_body, text_medium, text_mono_medium, text_title};
use crate::icons::{draw_translation_prism, IconKind};
use crate::presets::BakePresetKind;
use crate::state::{StudioBackend, StudioState};
use crate::theme::{
    apply_studio_theme, compact_icon_button, danger_cta_button, palette_for, primary_cta_button,
    secondary_icon_button, toolbar_toggle_icon_button, vertical_hairline, ThemeGrade,
};

pub fn fixture_badge(desc: &GoldFixtureDescriptor) -> &'static str {
    match desc.id.as_str() {
        "07-abyssal-sunken-galleon" => "51k · TSL",
        "08-wasteland-war-interceptor" => "48k · TSL",
        "09-celestial-armillary-chronometer" => "UHD · TSL",
        "10-karakuri-shogun-mecha-shrine" => "UHD · R3F",
        "11-abyssal-elder-wyrm-bust" => "UHD · TSL",
        "12-gothic-cathedral-rose-reliquary" => "UHD · R3F",
        "13-radial-aviation-engine-cutaway" => "UHD · TSL",
        "14-ancient-juniper-bonsai-terrarium" => "UHD · R3F",
        "15-artisan-bespoke-chronograph-sneaker" => "UHD · R3F",
        "16-baroque-damascus-flintlock-pistol" => "UHD · TSL",
        "17-artisanal-espresso-grouphead-station" => "UHD · R3F",
        "18-cassini-deep-space-probe-bus" => "UHD · TSL",
        _ => match desc.expected_renderer_mode {
            RendererMode::WebgpuTsl => "WebGPU+TSL",
            RendererMode::R3f => "R3F",
            RendererMode::Webgl2 => "WebGL2",
        },
    }
}

fn action_btn(
    ui: &mut Ui,
    p: &crate::theme::StudioPalette,
    icon: IconKind,
    label: &str,
    tooltip: &str,
    active: bool,
    compact: bool,
) -> egui::Response {
    if compact {
        compact_icon_button(ui, p, icon, tooltip)
    } else {
        secondary_icon_button(ui, p, icon, label, active).on_hover_text(tooltip)
    }
}

pub fn show_top_bar(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let p = palette_for(state.theme_grade);
    ui.set_height(40.0);
    let total_w = ui.available_width();
    let narrow = total_w < 1480.0;

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
        draw_translation_prism(ui.painter(), mark_rect);
        if total_w >= 1140.0 {
            ui.label(text_title("Three2Asset", 14.0, p.ink_primary));
        }

        if action_btn(ui, p, IconKind::SparkPreset, "Create", "Create from a prompt", state.left_activity == crate::LeftActivityTab::Create, total_w < 760.0).clicked() {
            crate::creator_pane::open(state);
        }
        if ui.selectable_label(state.creator.mcp_enabled, "MCP").on_hover_text("Studio MCP Bridge").clicked() {
            state.creator.mcp_open = true;
        }
        if total_w >= 940.0 {
            let selected_label = if state.source_file_path.is_some() {
                format!("{} (disk)", state.entry_file)
            } else if state.selected_fixture_id.is_empty() {
                state.entry_file.clone()
            } else {
                state
                    .fixtures
                    .iter()
                    .find(|f| f.id == state.selected_fixture_id)
                    .map(|f| format!("{} · {}", f.id, fixture_badge(f)))
                    .unwrap_or_else(|| state.selected_fixture_id.clone())
            };
            let combo_w = if narrow { 176.0 } else { 222.0 };
            let mut picked_fixture: Option<String> = None;
            ComboBox::from_id_salt("fixture_selector")
                .width(combo_w).truncate()
                .height(28.0)
                .selected_text(text_medium(selected_label, 12.0, p.ink_primary))
                .show_ui(ui, |ui| {
                    for desc in &state.fixtures {
                        let row_text = format!("{}  ·  {}", desc.id, fixture_badge(desc));
                        let is_sel = desc.id == state.selected_fixture_id && state.source_file_path.is_none();
                        if ui
                            .selectable_label(is_sel, text_body(row_text, 12.0, p.ink_primary))
                            .on_hover_text(&desc.title)
                            .clicked()
                        {
                            picked_fixture = Some(desc.id.clone());
                        }
                    }
                });
            if let Some(id) = picked_fixture {
                state.request_load_fixture(&id);
            }
            if state.code_dirty {
                ui.label(text_mono_medium("●", 11.0, p.warn))
                    .on_hover_text("Script has unsaved changes (Ctrl+S)");
            }

            vertical_hairline(ui, p, 20.0);

            if action_btn(ui, p, IconKind::FileNew, "New", "New script from template (Ctrl+N)", false, narrow).clicked() {
                state.request_new_script();
            }
            if action_btn(ui, p, IconKind::FolderOpen, "Open", "Open script file (Ctrl+O)", false, narrow).clicked() {
                state.request_open_script();
            }
            if action_btn(ui, p, IconKind::Save, "Save", "Save script (Ctrl+S)", state.code_dirty, narrow).clicked() {
                state.save_active_script(false);
            }
            if action_btn(ui, p, IconKind::FolderJob, "Job", "Load baked job directory (Ctrl+Shift+O)", false, narrow).clicked() {
                state.open_job_folder_dialog();
            }

        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            if state.flagship_running || state.creator.export.is_some() {
                ui.spinner();
                ui.label("Exporting…");
            } else if let Some(job_id) = state.cancellable_job_id() {
                if danger_cta_button(ui, p, "Cancel Bake").clicked() {
                    backend.spawn_cancel(job_id.to_owned());
                }
            } else if state.is_running_job {
                ui.spinner();
                ui.label("Starting bake…");
            } else if state.is_creator_source() && state.left_activity == crate::LeftActivityTab::Create {
                if primary_cta_button(ui, p, "Translate & Export").clicked() {
                    crate::physics_lighting_panel::start_export(state, backend);
                }
            } else if primary_cta_button(ui, p, "Translate & Bake").clicked() {
                state.trigger_bake(backend);
            }

            let (theme_icon, theme_tip) = match state.theme_grade {
                ThemeGrade::Light => (IconKind::ThemeDark, "Switch to dark companion theme (Ctrl+Shift+T)"),
                ThemeGrade::Dark => (IconKind::ThemeLight, "Switch to light architectural theme (Ctrl+Shift+T)"),
            };
            if compact_icon_button(ui, p, theme_icon, theme_tip).clicked() {
                state.theme_grade = state.theme_grade.toggle();
                apply_studio_theme(ui.ctx(), state.theme_grade);
            }
            if toolbar_toggle_icon_button(
                ui,
                p,
                IconKind::PanelRight,
                state.show_right_panel,
                "Toggle Right Inspector (Ctrl+I)",
            )
            .clicked()
            {
                if total_w < 880.0 && state.show_left_panel {
                    state.show_left_panel = false;
                    state.show_right_panel = true;
                } else {
                    state.show_right_panel = !state.show_right_panel;
                }
            }
            if toolbar_toggle_icon_button(
                ui,
                p,
                IconKind::PanelBottom,
                state.show_console_drawer,
                "Toggle Telemetry Console Drawer (Ctrl+J)",
            )
            .clicked()
            {
                state.show_console_drawer = !state.show_console_drawer;
            }
            if toolbar_toggle_icon_button(
                ui,
                p,
                IconKind::PanelLeft,
                state.show_left_panel,
                "Toggle Left Sidebar (Ctrl+B)",
            )
            .clicked()
            {
                state.show_left_panel = !state.show_left_panel;
            }

            if total_w < 760.0 { return; }
            vertical_hairline(ui, p, 20.0);

            if action_btn(ui, p, IconKind::CloudCompute, "Colab", "Colab G4/L4 Batch Offload", state.colab_modal.open, narrow)
                .clicked()
            {
                state.colab_modal.open = true;
                state.colab_modal.regenerate_preview();
            }
            if action_btn(ui, p, IconKind::Settings, "Settings", "Bake & Export Settings (Ctrl+,)", state.show_settings_modal, narrow)
                .clicked()
            {
                state.show_settings_modal = true;
            }

            if (940.0..1100.0).contains(&total_w) { return; }
            let cur_preset = BakePresetKind::detect(&state.options);
            let mut next_preset: Option<BakePresetKind> = None;
            ComboBox::from_id_salt("toolbar_preset_selector")
                .width(if narrow { 98.0 } else { 114.0 })
                .height(28.0)
                .selected_text(text_medium(cur_preset.short_label(), 12.0, p.ink_primary))
                .show_ui(ui, |ui| {
                    for preset in BakePresetKind::ALL_NAMED {
                        let sel = cur_preset == preset;
                        if ui
                            .selectable_label(sel, text_body(preset.label(), 12.0, p.ink_primary))
                            .on_hover_text(preset.summary())
                            .clicked()
                        {
                            next_preset = Some(preset);
                        }
                    }
                });
            if let Some(preset) = next_preset {
                preset.apply_to(&mut state.options);
                state.status_banner = Some(format!("Applied preset: {}", preset.label()));
            }
        });
    });
}
