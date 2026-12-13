use egui::{
    Align2, CollapsingHeader, Color32, CornerRadius, Frame, Margin, Pos2, Rect, ScrollArea, Sense,
    Shape, Stroke, TextEdit, Ui, Vec2,
};
use t2a_types::{PrimitiveSpineKind, RendererMode, StudioNodeClass, StudioNodeClassification};

use crate::fonts::{font_mono, font_mono_medium, text_body, text_medium, text_mono};
use crate::icons::IconKind;
use crate::state::StudioState;
use crate::syntax::highlight_code_layout_job;
use crate::theme::{
    badge_chip, hairline_divider, icon_action_button, section_heading, AMBER_WARN, AMBER_WARN_BG,
    BG_CODE, BG_ELEVATED, BG_GUTTER, BORDER, BORDER_SUBTLE, BRONZE, BRONZE_TINT, CRIMSON,
    CRIMSON_BG, ICE, ICE_BRIGHT, ICE_TINT, TEXT_DIM, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

fn spine_label(kind: PrimitiveSpineKind) -> &'static str {
    match kind {
        PrimitiveSpineKind::Tube => "Spine:Tube",
        PrimitiveSpineKind::Lathe => "Spine:Lathe",
        PrimitiveSpineKind::Cylinder => "Spine:Cylinder",
        PrimitiveSpineKind::Capsule => "Spine:Capsule",
        PrimitiveSpineKind::Cone => "Spine:Cone",
        PrimitiveSpineKind::Extrude => "Spine:Extrude",
    }
}

fn render_capability_chips(ui: &mut Ui, state: &StudioState) {
    let Some(ref analysis) = state.analysis else {
        if let Some(ref err) = state.analysis_error {
            Frame::NONE
                .fill(CRIMSON_BG)
                .stroke(Stroke::new(1.0, CRIMSON.linear_multiply(0.75)))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.label(text_body(err, 12.0, CRIMSON));
                });
        }
        return;
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        let (mode_lbl, mode_bg, mode_fg, mode_border) = match analysis.renderer_mode {
            RendererMode::WebgpuTsl => ("WebGPU+TSL", ICE_TINT, ICE, ICE.linear_multiply(0.55)),
            RendererMode::R3f => ("R3F", BRONZE_TINT, BRONZE, BRONZE.linear_multiply(0.55)),
            RendererMode::Webgl2 => ("WebGL2", BG_ELEVATED, TEXT_SECONDARY, BORDER),
        };
        badge_chip(ui, mode_lbl, mode_bg, mode_fg, mode_border);

        let f = &analysis.features;
        let feature_chips = [
            (f.has_on_before_compile, "onBeforeCompile", BG_ELEVATED, BRONZE, BORDER),
            (f.has_instanced_mesh, "InstancedMesh", BG_ELEVATED, ICE, BORDER),
            (f.has_batched_mesh, "BatchedMesh", BG_ELEVATED, ICE, BORDER),
            (f.has_clearcoat, "Clearcoat", BG_ELEVATED, TEXT_SECONDARY, BORDER),
            (f.has_transmission, "Transmission", BG_ELEVATED, ICE, BORDER),
            (f.has_vertex_displacement, "Displacement", BG_ELEVATED, BRONZE, BORDER),
            (f.has_alpha_test, "AlphaTest", BG_ELEVATED, TEXT_SECONDARY, BORDER),
            (f.has_canvas_texture, "CanvasTex", BG_ELEVATED, TEXT_PRIMARY, BORDER),
            (
                f.has_shader_material || f.has_raw_shader_material,
                "ShaderMat",
                AMBER_WARN_BG,
                AMBER_WARN,
                AMBER_WARN.linear_multiply(0.6),
            ),
        ];
        for (enabled, label, bg, fg, border) in feature_chips {
            if enabled {
                badge_chip(ui, label, bg, fg, border);
            }
        }
        for &spine in &f.primitive_spines {
            badge_chip(ui, spine_label(spine), BG_ELEVATED, ICE_BRIGHT, BORDER);
        }
    });

    if !analysis.diagnostics.is_empty() {
        ui.add_space(6.0);
        Frame::NONE
            .fill(AMBER_WARN_BG)
            .stroke(Stroke::new(1.0, AMBER_WARN.linear_multiply(0.75)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.label(text_medium(format!("Unbakeable Diagnostics ({})", analysis.diagnostics.len()), 12.0, AMBER_WARN));
                ScrollArea::vertical().id_salt("unbakeable_diag_scroll").max_height(104.0).show(ui, |ui| {
                    for diag in analysis.diagnostics.iter().take(4) {
                        ui.label(text_body(format!("{} — {}", diag.code, diag.message), 11.5, TEXT_PRIMARY));
                    }
                });
            });
    }
}

fn render_filter_group(
    ui: &mut Ui,
    title: &str,
    decisions: &[StudioNodeClassification],
    state: &mut StudioState,
    default_open: bool,
) {
    CollapsingHeader::new(text_medium(format!("{title} ({})", decisions.len()), 12.0, TEXT_SECONDARY))
        .default_open(default_open)
        .show(ui, |ui| {
            for dec in decisions {
                let mut included = state.effective_node_included(&dec.node_id, dec.classification);
                let label = if dec.name.is_empty() {
                    format!("{} [{}]", dec.node_id, dec.object_type)
                } else {
                    format!("{} [{}]", dec.name, dec.object_type)
                };
                let resp = ui.checkbox(&mut included, text_body(label, 12.0, TEXT_PRIMARY));
                if resp.changed() {
                    state.set_node_override(&dec.node_id, dec.classification, included);
                }
                resp.on_hover_text(format!("{} ({:?})", dec.reason, dec.rule_kind));
            }
        });
}

fn render_scene_filter_tree(ui: &mut Ui, state: &mut StudioState) {
    CollapsingHeader::new(text_medium("Scene Filter", 13.0, TEXT_PRIMARY))
        .default_open(true)
        .show(ui, |ui| {
            let mut include_inv = state.filter_overrides.include_invisible_nodes.unwrap_or(false);
            if ui
                .checkbox(&mut include_inv, text_body("Include invisible nodes", 12.0, TEXT_SECONDARY))
                .changed()
            {
                state.filter_overrides.include_invisible_nodes = include_inv.then_some(true);
                state.sync_filter_overrides_to_options();
            }

            let decisions: Vec<StudioNodeClassification> = state
                .loaded_job
                .as_ref()
                .and_then(|j| j.asset_ir.as_ref())
                .map(|ir| ir.studio_filter_summary.decisions.clone())
                .unwrap_or_default();

            if decisions.is_empty() {
                ui.label(text_body(
                    "Run a bake or load a job to inspect Asset vs Studio Excluded nodes.",
                    12.0,
                    TEXT_MUTED,
                ));
                return;
            }

            let included_nodes: Vec<_> = decisions.iter().filter(|d| d.classification == StudioNodeClass::Asset).cloned().collect();
            let excluded_nodes: Vec<_> = decisions.iter().filter(|d| d.classification == StudioNodeClass::StudioExcluded).cloned().collect();

            let ov_count = state.filter_overrides.force_include_node_ids.len()
                + state.filter_overrides.force_exclude_node_ids.len();
            if ov_count > 0 {
                ui.horizontal(|ui| {
                    ui.label(text_mono(format!("{ov_count} manual override(s)"), 11.5, BRONZE));
                    if ui.small_button(text_medium("Reset", 11.5, TEXT_PRIMARY)).clicked() {
                        state.filter_overrides.force_include_node_ids.clear();
                        state.filter_overrides.force_exclude_node_ids.clear();
                        state.sync_filter_overrides_to_options();
                    }
                });
            }

            let tree_h = ui.available_height().max(48.0);
            ScrollArea::vertical().id_salt("scene_filter_scroll").max_height(tree_h).show(ui, |ui| {
                render_filter_group(ui, "Asset Meshes", &included_nodes, state, true);
                render_filter_group(ui, "Studio Excluded", &excluded_nodes, state, true);
            });
        });
}

fn line_index_for_char(text: &str, char_idx: usize) -> usize {
    text.chars().take(char_idx).filter(|&c| c == '\n').count()
}

fn render_code_editor_with_gutter(ui: &mut Ui, state: &mut StudioState, editor_height: f32) {
    let line_count = state.source_code.bytes().filter(|&b| b == b'\n').count() + 1;
    let digits = line_count.to_string().len().max(2);
    let gutter_w = (digits as f32 * 7.6 + 16.0).max(36.0);
    let pane_w = ui.available_width().max(200.0);
    let code_viewport_w = (pane_w - gutter_w - 2.0).max(120.0);

    Frame::NONE
        .fill(BG_CODE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.set_max_width(pane_w);
            ScrollArea::vertical()
                .id_salt("code_editor_v_scroll")
                .max_height(editor_height)
                .max_width(pane_w)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let row_start_y = ui.cursor().top();
                    let gutter_bg_idx = ui.painter().add(Shape::Noop);
                    let active_bg_idx = ui.painter().add(Shape::Noop);

                    let mut galley_pos = Pos2::new(ui.cursor().left() + gutter_w + 8.0, row_start_y + 6.0);
                    let mut row_bands: Vec<(f32, f32)> = Vec::new();
                    let mut text_bottom = row_start_y + editor_height;
                    let mut code_left = ui.cursor().left() + gutter_w;
                    let mut code_right = ui.cursor().left() + pane_w;

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (gutter_stub, _) = ui.allocate_exact_size(Vec2::new(gutter_w, 1.0), Sense::hover());
                        code_left = gutter_stub.right();
                        code_right = (gutter_stub.left() + pane_w).max(code_left + 100.0);

                        ScrollArea::horizontal()
                            .id_salt("code_editor_h_scroll")
                            .max_width(code_viewport_w)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                Frame::NONE
                                    .inner_margin(Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                                            let job = highlight_code_layout_job(text.as_str(), 12.5, f32::INFINITY);
                                            ui.fonts_mut(|f| f.layout_job(job))
                                        };
                                        let out = TextEdit::multiline(&mut state.source_code)
                                            .code_editor()
                                            .frame(Frame::NONE)
                                            .desired_width(code_viewport_w - 16.0)
                                            .desired_rows(28)
                                            .layouter(&mut layouter)
                                            .show(ui);
                                        if out.response.changed() {
                                            state.reanalyze_code();
                                        }
                                        if let Some(range) = out.cursor_range {
                                            state.active_code_line = line_index_for_char(
                                                &state.source_code,
                                                range.primary.index.into(),
                                            );
                                        }
                                        galley_pos = out.galley_pos;
                                        text_bottom = (out.response.rect.bottom() + 6.0).max(row_start_y + editor_height);
                                        row_bands.reserve(out.galley.rows.len());
                                        for row in &out.galley.rows {
                                            let r = row.rect();
                                            row_bands.push((galley_pos.y + r.top(), galley_pos.y + r.bottom()));
                                        }
                                    });
                            });
                    });

                    let gutter_rect = Rect::from_min_max(
                        Pos2::new(code_left - gutter_w, row_start_y),
                        Pos2::new(code_left, text_bottom),
                    );
                    ui.painter().set(gutter_bg_idx, Shape::rect_filled(gutter_rect, CornerRadius::ZERO, BG_GUTTER));
                    ui.painter().line_segment(
                        [Pos2::new(code_left, row_start_y), Pos2::new(code_left, text_bottom)],
                        Stroke::new(1.0, BORDER_SUBTLE),
                    );

                    let active_line = state.active_code_line.min(row_bands.len().saturating_sub(1));
                    if let Some(&(top, bot)) = row_bands.get(active_line) {
                        let band = Rect::from_min_max(Pos2::new(code_left + 1.0, top - 1.0), Pos2::new(code_right, bot + 1.0));
                        ui.painter().set(active_bg_idx, Shape::rect_filled(band, CornerRadius::ZERO, Color32::from_rgb(24, 27, 34)));
                        let gutter_active = Rect::from_min_max(Pos2::new(gutter_rect.left(), top - 1.0), Pos2::new(gutter_rect.right(), bot + 1.0));
                        ui.painter().rect_filled(gutter_active, CornerRadius::ZERO, Color32::from_rgb(26, 29, 36));
                        ui.painter().line_segment(
                            [Pos2::new(gutter_rect.left() + 1.0, top - 1.0), Pos2::new(gutter_rect.left() + 1.0, bot + 1.0)],
                            Stroke::new(2.0, BRONZE),
                        );
                    }

                    let clip = ui.clip_rect();
                    for (idx, &(top, bot)) in row_bands.iter().enumerate() {
                        if bot < clip.top() - 4.0 || top > clip.bottom() + 4.0 {
                            continue;
                        }
                        let is_active = idx == active_line;
                        let font = if is_active { font_mono_medium(11.5) } else { font_mono(11.5) };
                        let col = if is_active { TEXT_PRIMARY } else { TEXT_DIM };
                        ui.painter().text(
                            Pos2::new(gutter_rect.right() - 7.0, (top + bot) * 0.5),
                            Align2::RIGHT_CENTER,
                            format!("{}", idx + 1),
                            font,
                            col,
                        );
                    }
                });
        });
}

pub fn show_code_pane(ui: &mut Ui, state: &mut StudioState) {
    let header_w = ui.available_width();
    ui.horizontal(|ui| {
        section_heading(ui, "Code Studio");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_action_button(ui, IconKind::FolderOpen, "Open", false, ICE).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Three.js / R3F / TSL", &["js", "mjs", "jsx", "ts", "tsx"])
                    .pick_file()
                {
                    match std::fs::read_to_string(&path) {
                        Ok(src) => {
                            let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("scene.js");
                            state.entry_file = fname.to_string();
                            state.source_code = src;
                            state.active_code_line = 0;
                            state.reanalyze_code();
                            state.status_banner = Some(format!("Opened {}", state.entry_file));
                        }
                        Err(err) => state.status_banner = Some(format!("Read error: {err}")),
                    }
                }
            }
            let line_count = state.source_code.lines().count();
            let meta_label = if header_w < 305.0 {
                format!("{line_count}L")
            } else {
                let display_file = if state.entry_file.chars().count() <= 20 {
                    state.entry_file.clone()
                } else {
                    format!("{}…", crate::channel_ops::truncate_chars(&state.entry_file, 19))
                };
                format!("{display_file} · {line_count}L")
            };
            ui.label(text_mono(meta_label, 11.5, TEXT_MUTED))
                .on_hover_text(&state.entry_file);
        });
    });

    ui.add_space(6.0);
    render_capability_chips(ui, state);
    ui.add_space(8.0);

    let has_nodes = state
        .loaded_job
        .as_ref()
        .and_then(|j| j.asset_ir.as_ref())
        .is_some_and(|ir| !ir.studio_filter_summary.decisions.is_empty());
    let filter_reserve = if has_nodes { 196.0 } else { 116.0 };
    let editor_height = (ui.available_height() - filter_reserve).max(148.0);
    render_code_editor_with_gutter(ui, state, editor_height);

    ui.add_space(8.0);
    hairline_divider(ui);
    ui.add_space(6.0);
    render_scene_filter_tree(ui, state);
}
