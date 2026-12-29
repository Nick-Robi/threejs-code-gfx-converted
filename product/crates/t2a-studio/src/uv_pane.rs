use egui::{
    Align2, Color32, ComboBox, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureOptions, Ui, Vec2,
};
use t2a_gpu::LoadedGlbScene;

use crate::channel_ops::{isolate_rgba_channel, truncate_chars, ChannelIsolation, ChannelKindTab};
use crate::fonts::{font_body, font_medium, text_body, text_medium, text_mono_medium};
use crate::state::StudioState;
use crate::theme::{
    card_frame, palette_for, segmented_button, segmented_track_frame, StudioPalette,
};

fn paint_uv_wireframe(
    painter: &egui::Painter,
    img_rect: Rect,
    scene: &LoadedGlbScene,
    glb_mat_idx: usize,
) {
    let mut tri_total = 0usize;
    for prim in &scene.primitives {
        if prim.material_index == glb_mat_idx {
            tri_total += prim.indices.len() / 3;
        }
    }
    if tri_total == 0 {
        return;
    }
    let stride = (tri_total / 4_500).max(1);
    let wire_stroke = Stroke::new(0.85, Color32::from_rgba_unmultiplied(150, 210, 245, 190));
    let to_screen = |uv: [f32; 2]| -> Pos2 {
        Pos2::new(
            img_rect.left() + uv[0].clamp(0.0, 1.0) * img_rect.width(),
            img_rect.top() + uv[1].clamp(0.0, 1.0) * img_rect.height(),
        )
    };

    for prim in &scene.primitives {
        if prim.material_index != glb_mat_idx {
            continue;
        }
        for (tri_i, tri) in prim.indices.as_chunks::<3>().0.iter().enumerate() {
            if tri_i % stride != 0 {
                continue;
            }
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= prim.vertices.len() || i1 >= prim.vertices.len() || i2 >= prim.vertices.len() {
                continue;
            }
            let p0 = to_screen(prim.vertices[i0].uv);
            let p1 = to_screen(prim.vertices[i1].uv);
            let p2 = to_screen(prim.vertices[i2].uv);
            painter.line_segment([p0, p1], wire_stroke);
            painter.line_segment([p1, p2], wire_stroke);
            painter.line_segment([p2, p0], wire_stroke);
        }
    }
}

fn material_swatch_chip(
    ui: &mut Ui,
    p: &StudioPalette,
    swatch: [u8; 4],
    label: &str,
    selected: bool,
    tooltip: &str,
) -> egui::Response {
    let fg = if selected { p.ink_fill_text } else if p.is_dark { p.ink_secondary } else { p.ink_primary };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_medium(12.0), fg);
    let size = Vec2::new(9.0 + 9.0 + 6.0 + galley.rect.width() + 10.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if selected {
        p.ink_fill
    } else if resp.hovered() {
        p.bg_hover
    } else {
        p.bg_card
    };
    let border = if selected {
        p.ink_fill
    } else if resp.hovered() {
        p.border_strong
    } else {
        p.border
    };
    let text_col = if selected {
        p.ink_fill_text
    } else if resp.hovered() {
        p.ink_primary
    } else {
        p.ink_secondary
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);

    let dot_center = Pos2::new(rect.left() + 13.0, rect.center().y);
    let swatch_col = Color32::from_rgba_unmultiplied(swatch[0], swatch[1], swatch[2], 255);
    painter.circle_filled(dot_center, 4.2, swatch_col);
    painter.circle_stroke(
        dot_center,
        4.2,
        Stroke::new(1.0, if selected && !p.is_dark { Color32::from_rgba_unmultiplied(255, 255, 255, 110) } else { p.border_strong }),
    );
    painter.galley(
        Pos2::new(rect.left() + 23.0, rect.center().y - galley.rect.height() * 0.5),
        galley,
        text_col,
    );
    resp.on_hover_text(tooltip)
}

fn stat_pair(ui: &mut Ui, p: &StudioPalette, key: &str, val: &str, color: Color32) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(text_body(key, 11.5, p.ink_muted));
        ui.label(text_mono_medium(val, 12.0, color));
    })
    .response
}

fn chart_label(job: &crate::LoadedJobArtifacts, mat: &crate::MaterialTextureSet) -> String {
    if job.glb_scene.is_some() || mat.chart_count > 0 {
        mat.chart_count.to_string()
    } else {
        "—".to_owned()
    }
}

fn render_atlas_stats_hud(ui: &mut Ui, state: &StudioState, mat_idx: usize, p: &StudioPalette) {
    let Some(ref job) = state.loaded_job else {
        return;
    };
    let dual_uv = job.asset_ir.as_ref().map(|ir| &ir.clay_mesh.dual_uv);
    let mat = job.materials.get(mat_idx);

    card_frame(p).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if let Some(m) = mat {
                let count = chart_label(job, m);
                stat_pair(ui, p, "Charts", &count, p.ink_primary).on_hover_text(
                    if count == "—" { "Per-material charts unavailable without a GLB".to_owned() }
                    else { format!("{count} UV charts in '{}'", m.display_name) }
                );
                stat_pair(ui, p, "Tris", &format!("{}", m.triangle_count), p.ink_secondary);
            }
            if let Some(uv) = dual_uv {
                stat_pair(ui, p, "Atlas total", &format!("{} charts", uv.chart_count), p.ink_primary);
                stat_pair(ui, p, "Fill", &format!("{:.1}%", uv.fill_ratio * 100.0), p.pass);
                stat_pair(ui, p, "Texels/m", &density_label(uv.texels_per_unit), p.signal);
                stat_pair(ui, p, "Pad", &format!("{} px", uv.padding_px), p.ink_primary);
                let oob_col = if uv.out_of_bounds_uv_count == 0 { p.pass } else { p.warn };
                stat_pair(ui, p, "OOB", &format!("{}", uv.out_of_bounds_uv_count), oob_col);
            }
            if let Some(m) = mat {
                let (jfa_lbl, jfa_col) = if m.jfa_dilated { ("JFA Dilated", p.pass) } else { ("Native Map", p.ink_muted) };
                ui.label(text_mono_medium(jfa_lbl, 11.5, jfa_col));
                if let Some(tex) = m.channels.get(&state.selected_channel) {
                    ui.label(text_mono_medium(format!("{}×{}", tex.width, tex.height), 11.5, p.ink_primary));
                }
            }
        });
    });
}

fn compact_label(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        format!("{}…", truncate_chars(text, max_chars.saturating_sub(1)))
    }
}

struct MaterialSummary {
    idx: usize,
    display_name: String,
    raw_type: String,
    swatch: [u8; 4],
    maps: usize,
    tris: u32,
    charts: String,
}

pub fn show_uv_pane(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    let summaries: Vec<MaterialSummary> = match state.loaded_job.as_ref() {
        Some(job) if !job.materials.is_empty() => job
            .materials
            .iter()
            .enumerate()
            .map(|(i, m)| MaterialSummary {
                idx: i,
                display_name: m.display_name.clone(),
                raw_type: m.name.clone(),
                swatch: m.swatch_rgba,
                maps: m.populated_channel_count(),
                tris: m.triangle_count,
                charts: chart_label(job, m),
            })
            .collect(),
        _ => {
            ui.centered_and_justified(|ui| {
                ui.label(text_body("No baked PBR material maps loaded yet.", 13.0, p.ink_muted));
            });
            return;
        }
    };

    if state.selected_material_idx >= summaries.len() {
        state.selected_material_idx = 0;
    }

    let current = &summaries[state.selected_material_idx];
    let current_label = format!("{}  ({} maps)", current.display_name, current.maps);

    let row_avail_w = ui.available_width().max(220.0);
    let combo_w = if row_avail_w < 540.0 { 184.0 } else { 204.0 };
    let mut quick_order: Vec<usize> = Vec::with_capacity(4);
    quick_order.push(state.selected_material_idx);
    for idx in 0..summaries.len() {
        if idx != state.selected_material_idx && quick_order.len() < 4 {
            quick_order.push(idx);
        }
    }
    let mut budget = (row_avail_w - 58.0 - combo_w - 16.0).max(0.0);
    let mut visible_chips: Vec<(usize, String)> = Vec::new();
    for idx in quick_order {
        let short = compact_label(&summaries[idx].display_name, 15);
        let text_w = ui.painter().layout_no_wrap(short.clone(), font_medium(12.0), p.ink_primary).rect.width();
        let chip_w = 34.0 + text_w + 6.0;
        if chip_w <= budget {
            budget -= chip_w;
            visible_chips.push((idx, short));
        }
    }

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
        ui.label(text_medium("Material", 12.0, p.ink_muted));
        ComboBox::from_id_salt("uv_mat_selector")
            .width(combo_w)
            .selected_text(text_medium(current_label, 12.0, p.ink_primary))
            .show_ui(ui, |ui| {
                for m in &summaries {
                    let row = format!(
                        "{}  ·  {} maps · {} charts · {} tris",
                        m.display_name, m.maps, m.charts, m.tris
                    );
                    if ui
                        .selectable_label(state.selected_material_idx == m.idx, text_body(row, 12.0, p.ink_primary))
                        .clicked()
                    {
                        state.selected_material_idx = m.idx;
                    }
                }
            });

        for (idx, short) in &visible_chips {
            let m = &summaries[*idx];
            let tip = format!("{} ({}) · {} maps · {} charts · {} tris", m.display_name, m.raw_type, m.maps, m.charts, m.tris);
            if material_swatch_chip(ui, p, m.swatch, short, state.selected_material_idx == m.idx, &tip).clicked() {
                state.selected_material_idx = m.idx;
            }
        }
    });

    ui.add_space(6.0);
    let mat_idx = state.selected_material_idx;
    let avail_channels: Vec<ChannelKindTab> = state
        .loaded_job
        .as_ref()
        .and_then(|j| j.materials.get(mat_idx))
        .map(|m| m.channels.keys().copied().collect())
        .unwrap_or_default();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        segmented_track_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for ch in ChannelKindTab::ALL {
                    let exists = avail_channels.contains(&ch);
                    let selected = state.selected_channel == ch;
                    let lbl = if exists { ch.label().to_string() } else { format!("{} —", ch.label()) };
                    if segmented_button(ui, p, &lbl, selected, 0.0).clicked() {
                        state.selected_channel = ch;
                    }
                }
            });
        });
        segmented_track_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for iso in ChannelIsolation::ALL {
                    let sel = state.channel_isolation == iso;
                    if segmented_button(ui, p, iso.label(), sel, 26.0).clicked() {
                        state.channel_isolation = iso;
                    }
                }
            });
        });
        ui.checkbox(&mut state.show_uv_wireframe, text_medium("aBakeUv Wire", 12.0, p.ink_primary));
    });

    ui.add_space(6.0);
    render_atlas_stats_hud(ui, state, mat_idx, p);
    ui.add_space(6.0);

    let (job_id, glb_mat_idx, maybe_cpu_tex) = {
        let Some(ref job) = state.loaded_job else {
            return;
        };
        let Some(mat) = job.materials.get(mat_idx) else {
            return;
        };
        (
            job.job_id.clone(),
            mat.glb_material_index,
            mat.channels.get(&state.selected_channel).cloned(),
        )
    };

    let tex_key = format!(
        "{job_id}:uv:{mat_idx}:{:?}:{:?}",
        state.selected_channel, state.channel_isolation
    );
    let tex_handle = if let Some(existing) = state.textures.get(&tex_key) {
        Some(existing.clone())
    } else if let Some(cpu) = maybe_cpu_tex {
        let color_img = isolate_rgba_channel(&cpu.rgba8, cpu.width, cpu.height, state.channel_isolation);
        let handle = ui
            .ctx()
            .load_texture(tex_key.clone(), color_img, TextureOptions::LINEAR);
        state.textures.insert(tex_key, handle.clone());
        Some(handle)
    } else {
        None
    };

    let avail = ui.available_size();
    let side = (avail.x - 10.0).min(avail.y - 10.0).max(160.0);
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(avail.x.max(160.0), avail.y.max(160.0)), Sense::hover());
    let img_rect = Rect::from_center_size(outer_rect.center(), Vec2::splat(side));
    let painter = ui.painter_at(outer_rect);
    painter.rect_filled(outer_rect, CornerRadius::same(6), p.bg_optical_bay);

    if let Some(ref tex) = tex_handle {
        painter.image(tex.id(), img_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    } else {
        painter.text(
            img_rect.center(),
            Align2::CENTER_CENTER,
            format!("Channel '{}' is not emitted for this material", state.selected_channel.label()),
            font_body(13.0),
            p.hud_ink_muted,
        );
    }
    if state.show_uv_wireframe {
        if let Some(ref scene) = state.shared_scene {
            paint_uv_wireframe(&painter, img_rect, scene, glb_mat_idx);
        }
    }
    painter.rect_stroke(img_rect, CornerRadius::same(3), Stroke::new(1.0, p.optical_outline), StrokeKind::Outside);
    painter.rect_stroke(outer_rect, CornerRadius::same(6), Stroke::new(1.0, p.image_outline), StrokeKind::Inside);
}

fn density_label(value: f32) -> String {
    if value > 0.0 { format!("{value:.0}") } else { "—".to_owned() }
}

#[test]
fn audit_studio_density_distinguishes_unmeasured_grids() {
    assert_eq!(density_label(128.0), "128");
    assert_eq!(density_label(0.0), "—");
}
