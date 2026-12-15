use egui::{CollapsingHeader, ScrollArea, TextEdit, Ui, Vec2};
use t2a_types::{StudioNodeClass, StudioNodeClassification};

use crate::fonts::{font_body, text_body, text_medium, text_mono};
use crate::icons::IconKind;
use crate::state::StudioState;
use crate::theme::{
    card_frame, compact_icon_button, hairline_divider, palette_for, section_heading,
    StudioPalette,
};

fn render_filter_group(
    ui: &mut Ui,
    p: &StudioPalette,
    title: &str,
    decisions: &[StudioNodeClassification],
    state: &mut StudioState,
    default_open: bool,
) {
    CollapsingHeader::new(text_medium(format!("{title} ({})", decisions.len()), 12.0, p.ink_secondary))
        .default_open(default_open)
        .show(ui, |ui| {
            for dec in decisions {
                let mut included = state.effective_node_included(&dec.node_id, dec.classification);
                let label = if dec.name.is_empty() {
                    format!("{} [{}]", dec.node_id, dec.object_type)
                } else {
                    format!("{} [{}]", dec.name, dec.object_type)
                };
                let resp = ui.checkbox(&mut included, text_body(label, 12.0, p.ink_primary));
                if resp.changed() {
                    state.set_node_override(&dec.node_id, dec.classification, included);
                }
                resp.on_hover_text(format!("{} ({:?})", dec.reason, dec.rule_kind));
            }
        });
}

pub fn show_scene_tree_pane(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    ui.horizontal(|ui| {
        section_heading(ui, p, "Scene Filter");
        let ov_count = state.filter_overrides.force_include_node_ids.len()
            + state.filter_overrides.force_exclude_node_ids.len();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ov_count > 0 && ui.small_button(text_medium("Reset", 11.5, p.accent)).clicked() {
                state.filter_overrides.force_include_node_ids.clear();
                state.filter_overrides.force_exclude_node_ids.clear();
                state.sync_filter_overrides_to_options();
            }
            if ov_count > 0 {
                ui.label(text_mono(format!("{ov_count} ovr"), 11.5, p.accent));
            }
        });
    });
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        let search_w = (ui.available_width() - 32.0).max(120.0);
        ui.add_sized(
            Vec2::new(search_w, 26.0),
            TextEdit::singleline(&mut state.scene_search)
                .hint_text("Filter scene nodes...")
                .font(font_body(12.0)),
        );
        if !state.scene_search.is_empty()
            && compact_icon_button(ui, p, IconKind::Close, "Clear search").clicked()
        {
            state.scene_search.clear();
        }
    });
    ui.add_space(6.0);

    let mut include_inv = state.filter_overrides.include_invisible_nodes.unwrap_or(false);
    if ui
        .checkbox(&mut include_inv, text_body("Include invisible nodes", 12.0, p.ink_secondary))
        .changed()
    {
        state.filter_overrides.include_invisible_nodes = include_inv.then_some(true);
        state.sync_filter_overrides_to_options();
    }
    ui.add_space(6.0);
    hairline_divider(ui, p);
    ui.add_space(6.0);

    let decisions: Vec<StudioNodeClassification> = state
        .loaded_job
        .as_ref()
        .and_then(|j| j.asset_ir.as_ref())
        .map(|ir| ir.studio_filter_summary.decisions.clone())
        .unwrap_or_default();

    if decisions.is_empty() {
        card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(text_body(
                "Run Translate & Bake or load a job to inspect Asset vs Studio Excluded nodes.",
                12.0,
                p.ink_muted,
            ));
        });
        return;
    }

    let query = state.scene_search.trim().to_ascii_lowercase();
    let matches_q = |d: &StudioNodeClassification| -> bool {
        query.is_empty()
            || d.name.to_ascii_lowercase().contains(&query)
            || d.node_id.to_ascii_lowercase().contains(&query)
            || d.object_type.to_ascii_lowercase().contains(&query)
    };
    let included_nodes: Vec<_> = decisions
        .iter()
        .filter(|d| d.classification == StudioNodeClass::Asset && matches_q(d))
        .cloned()
        .collect();
    let excluded_nodes: Vec<_> = decisions
        .iter()
        .filter(|d| d.classification == StudioNodeClass::StudioExcluded && matches_q(d))
        .cloned()
        .collect();

    ScrollArea::vertical()
        .id_salt("scene_tree_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            render_filter_group(ui, p, "Asset Meshes", &included_nodes, state, true);
            ui.add_space(4.0);
            render_filter_group(ui, p, "Studio Excluded", &excluded_nodes, state, true);
        });
}
