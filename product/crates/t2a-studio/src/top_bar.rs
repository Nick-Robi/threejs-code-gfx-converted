use egui::{ComboBox, Pos2, Sense, Ui, Vec2};
use t2a_ir::GoldFixtureDescriptor;
use t2a_types::RendererMode;

use crate::fonts::{text_body, text_medium, text_title};
pub use crate::hardware_health::{
    evaluate_hardware_health, render_health_trigger, show_hardware_popover, HardwareHealthSummary,
    HealthLevel,
};
use crate::icons::{draw_translation_prism, IconKind};
use crate::state::{StudioBackend, StudioState};
use crate::theme::{
    bronze_cta_button, danger_cta_button, icon_action_button, vertical_hairline, BRONZE, ICE,
    TEXT_MUTED, TEXT_PRIMARY,
};

fn fixture_badge(desc: &GoldFixtureDescriptor) -> &'static str {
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

pub fn show_top_bar(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    ui.set_height(44.0);
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;

        let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
        draw_translation_prism(ui.painter(), mark_rect);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(text_title("Three2Asset", 15.0, TEXT_PRIMARY));
            ui.label(text_medium("Studio", 12.5, TEXT_MUTED));
        });

        vertical_hairline(ui, 22.0);

        let selected_label = state
            .fixtures
            .iter()
            .find(|f| f.id == state.selected_fixture_id)
            .map(|f| format!("{}  ·  {}", f.id, fixture_badge(f)))
            .unwrap_or_else(|| state.selected_fixture_id.clone());

        let combo_w = if ui.available_width() < 900.0 { 190.0 } else { 236.0 };
        let mut picked_fixture: Option<String> = None;
        ComboBox::from_id_salt("fixture_selector")
            .width(combo_w)
            .height(28.0)
            .selected_text(text_medium(selected_label, 12.5, TEXT_PRIMARY))
            .show_ui(ui, |ui| {
                for desc in &state.fixtures {
                    let row_text = format!("{}  ·  {}", desc.id, fixture_badge(desc));
                    let is_sel = desc.id == state.selected_fixture_id;
                    if ui
                        .selectable_label(is_sel, text_body(row_text, 12.5, TEXT_PRIMARY))
                        .on_hover_text(&desc.title)
                        .clicked()
                    {
                        picked_fixture = Some(desc.id.clone());
                    }
                }
            });
        if let Some(id) = picked_fixture {
            state.load_fixture(&id);
        }

        vertical_hairline(ui, 22.0);

        let health = evaluate_hardware_health(state.env_probe.as_ref(), state.probe_in_flight);
        let hw_resp = render_health_trigger(ui, &health, state.show_hw_popover);
        state.hw_trigger_rect = Some(hw_resp.rect);
        if hw_resp.clicked() {
            state.show_hw_popover = !state.show_hw_popover;
            state.hw_popover_anchor = Some(Pos2::new(hw_resp.rect.left(), hw_resp.rect.bottom() + 6.0));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            if state.is_running_job {
                if danger_cta_button(ui, "Cancel Bake").clicked() {
                    if let Some(job_id) = state.active_job_id.clone() {
                        backend.spawn_cancel(job_id);
                    }
                }
            } else if bronze_cta_button(ui, "Translate & Bake").clicked() {
                let req = state.build_enqueue_request();
                state.is_running_job = true;
                state.job_progress_pct = 2.0;
                backend.spawn_enqueue(req);
            }

            if icon_action_button(
                ui,
                IconKind::CloudCompute,
                "Colab G4/L4",
                state.colab_modal.open,
                ICE,
            )
            .clicked()
            {
                state.colab_modal.open = true;
                state.colab_modal.regenerate_preview();
            }

            let hist_label = format!("History ({})", state.job_history.len());
            if icon_action_button(
                ui,
                IconKind::History,
                &hist_label,
                state.show_history,
                BRONZE,
            )
            .clicked()
            {
                state.show_history = !state.show_history;
                if state.show_history {
                    backend.spawn_refresh_history();
                }
            }
        });
    });
}
