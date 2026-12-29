use egui::{
    Align2, CornerRadius, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, TextEdit,
    Ui, Vec2,
};
use t2a_types::{PrimitiveSpineKind, RendererMode};

use crate::channel_ops::truncate_chars;
use crate::fonts::{font_body, font_mono, font_mono_medium, text_body, text_medium, text_mono};
use crate::icons::IconKind;
use crate::state::{ConsoleDrawerTab, LeftActivityTab, StudioState};
use crate::syntax::highlight_code_layout_job_with_palette;
use crate::theme::{
    badge_chip, compact_icon_button, hairline_divider, palette_for, section_heading,
    segmented_button, segmented_track_frame, toolbar_toggle_icon_button, StudioPalette,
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

fn find_matching_lines(text: &str, query: &str) -> Vec<usize> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    text.lines()
        .enumerate()
        .filter_map(|(idx, line)| line.to_ascii_lowercase().contains(&q).then_some(idx))
        .collect()
}

fn render_capability_chips(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    let Some(ref analysis) = state.analysis else {
        if let Some(ref err) = state.analysis_error {
            Frame::NONE
                .fill(p.fail_bg)
                .stroke(Stroke::new(1.0, p.fail_border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.label(text_body(err, 12.0, p.fail));
                });
        }
        return;
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        let (mode_lbl, mode_bg, mode_fg, mode_border) = match analysis.renderer_mode {
            RendererMode::WebgpuTsl => ("WebGPU+TSL", p.signal_tint, p.signal, p.border),
            RendererMode::R3f => ("R3F", p.accent_tint, p.accent, p.border),
            RendererMode::Webgl2 => ("WebGL2", p.bg_recessed, p.ink_secondary, p.border),
        };
        badge_chip(ui, mode_lbl, mode_bg, mode_fg, mode_border);

        let f = &analysis.features;
        let feature_chips = [
            (f.has_on_before_compile, "onBeforeCompile", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (f.has_instanced_mesh, "InstancedMesh", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (f.has_batched_mesh, "BatchedMesh", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (f.has_clearcoat, "Clearcoat", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (f.has_transmission, "Transmission", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (f.has_vertex_displacement, "Displacement", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (f.has_alpha_test, "AlphaTest", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (f.has_canvas_texture, "CanvasTex", p.bg_recessed, p.ink_secondary, p.border_subtle),
            (
                f.has_shader_material || f.has_raw_shader_material,
                "ShaderMat",
                p.warn_bg,
                p.warn,
                p.warn_border,
            ),
        ];
        for (enabled, label, bg, fg, border) in feature_chips {
            if enabled {
                badge_chip(ui, label, bg, fg, border);
            }
        }
        for &spine in &f.primitive_spines {
            badge_chip(ui, spine_label(spine), p.bg_recessed, p.signal, p.border_subtle);
        }
    });

    if let Some(d) = analysis.diagnostics.first() {
        let diag_count = analysis.diagnostics.len();
        let first_msg = format!("{} — {}", d.code, d.message);
        ui.add_space(6.0);
        let resp = Frame::NONE
            .fill(p.warn_bg)
            .stroke(Stroke::new(1.0, p.warn_border))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(text_medium(format!("AST Diagnostics ({diag_count})"), 12.0, p.warn));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(text_medium("Inspect", 11.5, p.warn)).clicked() {
                            state.show_console_drawer = true;
                            state.console_tab = ConsoleDrawerTab::Diagnostics;
                        }
                    });
                });
                ui.label(text_body(first_msg, 11.5, p.ink_primary));
            })
            .response;
        let r = resp.rect;
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(r.left() + 1.0, r.top() + 2.0), Pos2::new(r.left() + 3.0, r.bottom() - 2.0)),
            CornerRadius::same(1),
            p.warn,
        );
    }
}

fn render_find_bar(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    Frame::NONE
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let input_w = (ui.available_width() - 146.0).max(80.0);
                let resp = ui.add_sized(
                    Vec2::new(input_w, 24.0),
                    TextEdit::singleline(&mut state.code_find_query)
                        .hint_text("Find in script...")
                        .font(font_body(12.0)),
                );
                let matches = find_matching_lines(state.active_document().1, &state.code_find_query);
                if resp.changed() {
                    state.code_find_match_idx = 0;
                    if let Some(&line) = matches.first() {
                        state.active_code_line = line;
                    }
                }
                let idx_display = if matches.is_empty() {
                    "0/0".to_string()
                } else {
                    let cur = (state.code_find_match_idx % matches.len()) + 1;
                    format!("{cur}/{}", matches.len())
                };
                ui.label(text_mono(idx_display, 11.0, p.ink_muted));
                if compact_icon_button(ui, p, IconKind::ChevronLeft, "Previous match").clicked()
                    && !matches.is_empty()
                {
                    state.code_find_match_idx = (state.code_find_match_idx + matches.len() - 1) % matches.len();
                    state.active_code_line = matches[state.code_find_match_idx];
                }
                if compact_icon_button(ui, p, IconKind::ChevronRight, "Next match").clicked()
                    && !matches.is_empty()
                {
                    state.code_find_match_idx = (state.code_find_match_idx + 1) % matches.len();
                    state.active_code_line = matches[state.code_find_match_idx];
                }
                if compact_icon_button(ui, p, IconKind::Close, "Close Find (Esc)").clicked() {
                    state.code_find_open = false;
                }
            });
        });
}

fn line_index_for_char(text: &str, char_idx: usize) -> usize {
    text.chars().take(char_idx).filter(|&c| c == '\n').count()
}

fn render_code_editor_with_gutter(
    ui: &mut Ui,
    state: &mut StudioState,
    editor_height: f32,
    p: &StudioPalette,
) {
    let mut viewing_extra: Option<String> = state
        .active_file_tab
        .as_ref()
        .and_then(|name| state.extra_files.get(name).cloned());
    let is_entry = viewing_extra.is_none();
    let text_len = viewing_extra.as_ref().map_or(&state.source_code, |s| s);
    let line_count = text_len.bytes().filter(|&b| b == b'\n').count() + 1;
    let digits = line_count.to_string().len().max(2);
    let gutter_w = (digits as f32 * 7.6 + 16.0).max(36.0);
    let pane_w = ui.available_width().max(200.0);
    let code_viewport_w = (pane_w - gutter_w - 2.0).max(120.0);

    Frame::NONE
        .fill(p.bg_code)
        .stroke(Stroke::new(1.0, p.border))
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
                                Frame::NONE.inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                                    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                                        let job = highlight_code_layout_job_with_palette(text.as_str(), 12.5, f32::INFINITY, p);
                                        ui.fonts_mut(|f| f.layout_job(job))
                                    };
                                    let buf: &mut String = match viewing_extra.as_mut() {
                                        Some(s) => s,
                                        None => &mut state.source_code,
                                    };
                                    let out = TextEdit::multiline(buf)
                                        .code_editor()
                                        .interactive(is_entry)
                                        .frame(Frame::NONE)
                                        .desired_width(code_viewport_w - 16.0)
                                        .desired_rows(28)
                                        .layouter(&mut layouter)
                                        .show(ui);
                                    let changed = out.response.changed();
                                    let cursor_idx: Option<usize> = out.cursor_range.map(|r| r.primary.index.into());
                                    let text_ref = match viewing_extra.as_ref() {
                                        Some(s) => s.as_str(),
                                        None => state.source_code.as_str(),
                                    };
                                    if let Some(ci) = cursor_idx.filter(|_| out.response.has_focus()) {
                                        state.active_code_line = line_index_for_char(text_ref, ci);
                                    }
                                    if is_entry && changed {
                                        state.code_dirty = true;
                                        state.reanalyze_code();
                                    }
                                    let g_pos = out.galley_pos;
                                    text_bottom = (out.response.rect.bottom() + 6.0).max(row_start_y + editor_height);
                                    row_bands.reserve(out.galley.rows.len());
                                    for row in &out.galley.rows {
                                        let r = row.rect();
                                        row_bands.push((g_pos.y + r.top(), g_pos.y + r.bottom()));
                                    }
                                });
                            });
                    });

                    let gutter_rect = Rect::from_min_max(Pos2::new(code_left - gutter_w, row_start_y), Pos2::new(code_left, text_bottom));
                    ui.painter().set(gutter_bg_idx, Shape::rect_filled(gutter_rect, CornerRadius::ZERO, p.bg_gutter));
                    ui.painter().line_segment([Pos2::new(code_left, row_start_y), Pos2::new(code_left, text_bottom)], Stroke::new(1.0, p.border_subtle));

                    let active_line = state.active_code_line.min(row_bands.len().saturating_sub(1));
                    if let Some(&(top, bot)) = row_bands.get(active_line) {
                        let band = Rect::from_min_max(Pos2::new(code_left + 1.0, top - 1.0), Pos2::new(code_right, bot + 1.0));
                        ui.painter().set(active_bg_idx, Shape::rect_filled(band, CornerRadius::ZERO, p.bg_code_active_line));
                        let gutter_active = Rect::from_min_max(Pos2::new(gutter_rect.left(), top - 1.0), Pos2::new(gutter_rect.right(), bot + 1.0));
                        ui.painter().rect_filled(gutter_active, CornerRadius::ZERO, p.bg_code_gutter_active);
                        ui.painter().line_segment(
                            [Pos2::new(gutter_rect.left() + 1.0, top - 1.0), Pos2::new(gutter_rect.left() + 1.0, bot + 1.0)],
                            Stroke::new(2.0, p.accent),
                        );
                    }

                    let clip = ui.clip_rect();
                    for (idx, &(top, bot)) in row_bands.iter().enumerate() {
                        if bot < clip.top() - 4.0 || top > clip.bottom() + 4.0 {
                            continue;
                        }
                        let is_active = idx == active_line;
                        let font = if is_active { font_mono_medium(11.5) } else { font_mono(11.5) };
                        let col = if is_active { p.ink_primary } else { p.ink_dim };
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
    let p = palette_for(state.theme_grade);
    ui.horizontal(|ui| {
        section_heading(ui, p, "Code Studio");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if compact_icon_button(ui, p, IconKind::Refresh, "Re-analyze AST capabilities (F6)").clicked() {
                state.reanalyze_code();
                state.status_banner = Some("AST capabilities re-analyzed".to_string());
            }
            if toolbar_toggle_icon_button(ui, p, IconKind::Search, state.code_find_open, "Find in Code (Ctrl+F)").clicked() {
                state.code_find_open = !state.code_find_open;
            }
            if toolbar_toggle_icon_button(ui, p, IconKind::Save, state.code_dirty, "Save Script (Ctrl+S)").clicked() {
                state.save_active_script(false);
            }
            if compact_icon_button(ui, p, IconKind::FolderOpen, "Open Script File (Ctrl+O)").clicked() {
                state.request_open_script();
            }
            if compact_icon_button(ui, p, IconKind::FileNew, "New Script from Template (Ctrl+N)").clicked() {
                state.request_new_script();
            }
        });
    });

    ui.add_space(5.0);
    let previous_tab = state.active_file_tab.clone();
    if !state.extra_files.is_empty() {
        let extra_names: Vec<String> = state.extra_files.keys().cloned().collect();
        segmented_track_frame(p).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                let entry_lbl = if state.code_dirty {
                    format!("{} ●", truncate_chars(&state.entry_file, 14))
                } else {
                    truncate_chars(&state.entry_file, 16)
                };
                if segmented_button(ui, p, &entry_lbl, state.active_file_tab.is_none(), 0.0).clicked() {
                    state.active_file_tab = None;
                }
                for name in extra_names {
                    let short = truncate_chars(&name, 14);
                    let active = state.active_file_tab.as_deref() == Some(name.as_str());
                    if segmented_button(ui, p, &short, active, 0.0).clicked() {
                        state.active_file_tab = Some(name);
                    }
                }
            });
        });
        ui.add_space(5.0);
    }

    if state.active_file_tab != previous_tab {
        state.code_find_match_idx = 0;
        state.active_code_line = if state.code_find_open {
            find_matching_lines(state.active_document().1, &state.code_find_query)
                .first().copied().unwrap_or(0)
        } else { 0 };
    }
    if state.code_find_open {
        render_find_bar(ui, state, p);
        ui.add_space(5.0);
    }

    render_capability_chips(ui, state, p);
    ui.add_space(6.0);

    let footer_reserve = 32.0;
    let editor_height = (ui.available_height() - footer_reserve).max(160.0);
    render_code_editor_with_gutter(ui, state, editor_height, p);

    ui.add_space(6.0);
    hairline_divider(ui, p);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let node_count = state
            .loaded_job
            .as_ref()
            .and_then(|j| j.asset_ir.as_ref())
            .map_or(0, |ir| ir.studio_filter_summary.decisions.len());
        let (name, text) = state.active_document();
        let line_count = text.lines().count();
        ui.label(text_mono(format!("{name} · {line_count}L"), 11.0, p.ink_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(text_medium(format!("Scene Tree ({node_count})"), 11.5, p.accent))
                .on_hover_text("Inspect Asset vs Studio Excluded scene nodes")
                .clicked()
            {
                state.left_activity = LeftActivityTab::Scene;
                state.show_left_panel = true;
            }
        });
    });
}
