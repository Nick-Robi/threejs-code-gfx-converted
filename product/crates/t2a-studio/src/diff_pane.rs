use std::path::Path;

use egui::{
    Align2, Color32, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use t2a_types::{ParityCameraViewKind, ParityThresholds, ParityViewMetrics};

use crate::channel_ops::view_passes_all_gates;
use crate::fonts::{font_mono_medium, text_body, text_medium, text_mono_medium};
use crate::icons::{draw_magma_scale_bar, draw_wipe_handle, IconKind};
use crate::job_loader::load_png_as_color_image;
use crate::state::StudioState;
use crate::theme::{card_frame, compact_icon_button, ink_toggle_chip, palette_for, StudioPalette};

const BAY_REF_ACCENT: Color32 = Color32::from_rgb(169, 208, 232);
const BAY_BAKED_ACCENT: Color32 = Color32::from_rgb(242, 188, 107);

fn short_view_label(view: ParityCameraViewKind) -> &'static str {
    match view {
        ParityCameraViewKind::OrthoFront => "00 Front",
        ParityCameraViewKind::OrthoBack => "01 Back",
        ParityCameraViewKind::OrthoLeft => "02 Left",
        ParityCameraViewKind::OrthoRight => "03 Right",
        ParityCameraViewKind::OrthoTop => "04 Top",
        ParityCameraViewKind::OrthoBottom => "05 Btm",
        ParityCameraViewKind::Persp000 => "06 P000",
        ParityCameraViewKind::Persp045 => "07 P045",
        ParityCameraViewKind::Persp090 => "08 P090",
        ParityCameraViewKind::Persp135 => "09 P135",
        ParityCameraViewKind::Persp180 => "10 P180",
        ParityCameraViewKind::Persp225 => "11 P225",
        ParityCameraViewKind::Persp270 => "12 P270",
        ParityCameraViewKind::Persp315 => "13 P315",
    }
}

fn ensure_png_texture(ctx: &egui::Context, state: &mut StudioState, key: &str, path: &Path) -> Option<TextureHandle> {
    if let Some(handle) = state.textures.get(key) {
        return Some(handle.clone());
    }
    let handle = ctx.load_texture(key.to_string(), load_png_as_color_image(path)?, TextureOptions::LINEAR);
    state.textures.insert(key.to_string(), handle.clone());
    Some(handle)
}

fn ensure_heatmap_texture(ctx: &egui::Context, state: &mut StudioState, key: &str, path: &Path) -> Option<TextureHandle> {
    if let Some(handle) = state.textures.get(key) {
        return Some(handle.clone());
    }
    let mut tex = crate::job_loader::load_png_as_cpu_texture(path)?;
    for px in tex.rgba8.as_chunks_mut::<4>().0 {
        let peak = px[0].max(px[1]).max(px[2]);
        px[3] = if peak <= 14 { 0 } else { peak.saturating_sub(10).saturating_mul(2) };
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([tex.width as usize, tex.height as usize], &tex.rgba8);
    let handle = ctx.load_texture(key.to_string(), img, TextureOptions::LINEAR);
    state.textures.insert(key.to_string(), handle.clone());
    Some(handle)
}

fn render_per_view_readout(
    ui: &mut Ui,
    vm: &ParityViewMetrics,
    t: &ParityThresholds,
    p: &StudioPalette,
) {
    let flip_ok = vm.flip_mean < t.flip_mean_max;
    let iou_ok = vm.silhouette_iou >= t.silhouette_iou_min;
    let de_ok = vm.albedo_delta_e00_mean < t.albedo_delta_e00_mean_max
        && vm.albedo_delta_e00_p95 < t.albedo_delta_e00_p95_max;
    let ssim_ok = vm.ssim >= t.ssim_min;
    let norm_ok = vm.world_normal_error_mean_deg < t.world_normal_error_mean_deg_max
        && vm.world_normal_error_p95_deg < t.world_normal_error_p95_deg_max;

    let box_w = ui.available_width().max(160.0);
    card_frame(p).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
        let inner_w = (box_w - 22.0).max(120.0);
        ui.set_max_width(inner_w);
        ui.set_min_width(inner_w);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
            let de_val = if vm.albedo_delta_e00_p95 >= t.albedo_delta_e00_p95_max {
                format!("{:.2} (p95 {:.2})", vm.albedo_delta_e00_mean, vm.albedo_delta_e00_p95)
            } else {
                format!("{:.2}", vm.albedo_delta_e00_mean)
            };
            let norm_val = if vm.world_normal_error_p95_deg >= t.world_normal_error_p95_deg_max {
                format!("{:.2}° (p95 {:.1}°)", vm.world_normal_error_mean_deg, vm.world_normal_error_p95_deg)
            } else {
                format!("{:.2}°", vm.world_normal_error_mean_deg)
            };
            let items = [
                ("FLIP", format!("{:.4}", vm.flip_mean), flip_ok),
                ("p95", format!("{:.4}", vm.flip_p95), flip_ok),
                ("IoU", format!("{:.4}", vm.silhouette_iou), iou_ok),
                ("dE00", de_val, de_ok),
                ("SSIM", format!("{:.4}", vm.ssim), ssim_ok),
                ("Normal", norm_val, norm_ok),
            ];
            for (name, val, ok) in items {
                let col = if ok { p.pass } else { p.fail };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(text_body(name, 11.5, p.ink_muted));
                    ui.label(text_mono_medium(val, 12.0, col));
                });
            }
        });
    });
}

fn render_view_chip(
    ui: &mut Ui,
    p: &StudioPalette,
    label: &str,
    selected: bool,
    view_ok: Option<bool>,
    chip_w: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(chip_w, 26.0), Sense::click());
    let dot_col = if selected {
        match view_ok {
            Some(true) => if p.is_dark { Color32::from_rgb(12, 107, 66) } else { Color32::from_rgb(52, 199, 130) },
            Some(false) => if p.is_dark { Color32::from_rgb(184, 32, 42) } else { Color32::from_rgb(240, 100, 100) },
            None => p.ink_fill_text,
        }
    } else {
        match view_ok {
            Some(true) => p.pass,
            Some(false) => p.fail,
            None => p.ink_muted,
        }
    };
    let (fill, border, text_col) = if selected {
        (p.ink_fill, p.ink_fill, p.ink_fill_text)
    } else if resp.hovered() {
        (p.bg_hover, p.border_strong, p.ink_primary)
    } else {
        match view_ok {
            Some(true) => (p.bg_card, p.border, p.ink_primary),
            Some(false) => (p.fail_bg, p.fail_border, p.fail),
            None => (p.bg_card, p.border, p.ink_muted),
        }
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);
    painter.circle_filled(Pos2::new(rect.left() + 10.0, rect.center().y), 2.8, dot_col);
    painter.text(
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font_mono_medium(11.5),
        text_col,
    );
    resp
}

fn render_view_selector(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    let report = state
        .loaded_job
        .as_ref()
        .and_then(|j| j.parity_report.clone());
    let gap = 4.0;
    let avail_w = ui.available_width().max(200.0);
    let cols = ((avail_w + gap) / 76.0).floor().clamp(3.0, 7.0) as usize;
    let chip_w = (((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).floor()).clamp(56.0, 114.0);

    for row in ParityCameraViewKind::ALL.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &view in row {
                let idx = view.index();
                let selected = state.diff_view_idx == idx;
                let view_info = report.as_ref().and_then(|r| {
                    r.views.iter().find(|v| v.view == view).map(|v| (view_passes_all_gates(v, &r.thresholds), v))
                });
                let mut resp = render_view_chip(
                    ui,
                    p,
                    short_view_label(view),
                    selected,
                    view_info.map(|(ok, _)| ok),
                    chip_w,
                );
                if let Some((ok, v)) = view_info {
                    resp = resp.on_hover_text(format!(
                        "{} · {} | FLIP {:.4} · IoU {:.4} · dE00 {:.2} (p95 {:.2}) · SSIM {:.4} · Norm {:.2}° (p95 {:.2}°)",
                        short_view_label(view), if ok { "PASS" } else { "GATE FAIL" },
                        v.flip_mean, v.silhouette_iou, v.albedo_delta_e00_mean, v.albedo_delta_e00_p95,
                        v.ssim, v.world_normal_error_mean_deg, v.world_normal_error_p95_deg,
                    ));
                }
                if resp.clicked() {
                    state.diff_view_idx = idx;
                }
            }
        });
        ui.add_space(4.0);
    }
}

fn paint_split_canvas(
    ui: &mut Ui,
    state: &mut StudioState,
    ref_tex: Option<&TextureHandle>,
    cand_tex: Option<&TextureHandle>,
    heat_tex: Option<&TextureHandle>,
    p: &StudioPalette,
) {
    let scale_bar_reserve = 48.0;
    let avail = ui.available_size();
    let canvas_w = avail.x.max(180.0);
    let canvas_h = (avail.y - scale_bar_reserve).max(160.0);
    let (outer_rect, resp) = ui.allocate_exact_size(
        Vec2::new(canvas_w, canvas_h),
        Sense::click_and_drag(),
    );
    let side = (outer_rect.width() - 10.0).min(outer_rect.height() - 10.0).max(150.0);
    let img_rect = Rect::from_center_size(outer_rect.center(), Vec2::splat(side));

    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.02, 0.98);
            state.wipe_position = t;
        }
    }

    let painter = ui.painter_at(outer_rect);
    painter.rect_filled(outer_rect, CornerRadius::same(6), p.bg_optical_bay);

    let split_t = state.wipe_position.clamp(0.02, 0.98);
    let split_x = img_rect.left() + img_rect.width() * split_t;
    let left_rect = Rect::from_min_max(img_rect.min, Pos2::new(split_x, img_rect.max.y));
    let right_rect = Rect::from_min_max(Pos2::new(split_x, img_rect.min.y), img_rect.max);

    if let Some(tex) = ref_tex {
        let uv_left = Rect::from_min_max(Pos2::ZERO, Pos2::new(split_t, 1.0));
        painter.image(tex.id(), left_rect, uv_left, Color32::WHITE);
    }
    if let Some(tex) = cand_tex {
        let uv_right = Rect::from_min_max(Pos2::new(split_t, 0.0), Pos2::new(1.0, 1.0));
        painter.image(tex.id(), right_rect, uv_right, Color32::WHITE);
    }
    if state.show_heatmap {
        if let Some(tex) = heat_tex {
            let alpha = (state.heatmap_opacity.clamp(0.05, 1.0) * 255.0).round() as u8;
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(tex.id(), img_rect, uv, Color32::from_white_alpha(alpha));
        }
    }
    painter.rect_stroke(img_rect, CornerRadius::same(3), Stroke::new(1.0, p.optical_outline), StrokeKind::Outside);
    painter.line_segment(
        [Pos2::new(split_x, img_rect.top()), Pos2::new(split_x, img_rect.bottom())],
        Stroke::new(1.5, Color32::from_rgb(230, 234, 240)),
    );
    draw_wipe_handle(&painter, Pos2::new(split_x, img_rect.center().y), p);

    let badge_font = font_mono_medium(11.5);
    let compact = img_rect.width() < 310.0;
    let (l_lbl, r_lbl) = if compact {
        ("REF", "BAKED")
    } else {
        ("REF · Three.js", "BAKED · Canonical")
    };
    let l_w = painter.layout_no_wrap(l_lbl.to_string(), badge_font.clone(), BAY_REF_ACCENT).rect.width() + 16.0;
    let r_w = painter.layout_no_wrap(r_lbl.to_string(), badge_font.clone(), BAY_BAKED_ACCENT).rect.width() + 16.0;
    for (badge_rect, label, col) in [
        (Rect::from_min_size(Pos2::new(img_rect.left() + 8.0, img_rect.top() + 8.0), Vec2::new(l_w, 22.0)), l_lbl, BAY_REF_ACCENT),
        (Rect::from_min_size(Pos2::new(img_rect.right() - r_w - 8.0, img_rect.top() + 8.0), Vec2::new(r_w, 22.0)), r_lbl, BAY_BAKED_ACCENT),
    ] {
        painter.rect_filled(badge_rect, CornerRadius::same(4), p.bg_hud_overlay);
        painter.rect_stroke(badge_rect, CornerRadius::same(4), Stroke::new(1.0, p.optical_outline), StrokeKind::Inside);
        painter.text(badge_rect.center(), Align2::CENTER_CENTER, label, badge_font.clone(), col);
    }
    painter.rect_stroke(outer_rect, CornerRadius::same(6), Stroke::new(1.0, p.image_outline), StrokeKind::Inside);

    ui.add_space(6.0);
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(canvas_w, 38.0), Sense::hover());
    let overlay_pct = state
        .show_heatmap
        .then_some((state.heatmap_opacity * 100.0).round() as u32);
    draw_magma_scale_bar(ui.painter(), bar_rect, overlay_pct, p);
}

pub fn show_diff_pane(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    let Some(job_id) = state.loaded_job.as_ref().map(|j| j.job_id.clone()) else {
        ui.centered_and_justified(|ui| {
            ui.label(text_body("No 14-view Parity QA captures loaded yet.", 13.0, p.ink_muted));
        });
        return;
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(7.0, 4.0);
        if compact_icon_button(ui, p, IconKind::ChevronLeft, "Previous view").clicked() {
            state.diff_view_idx = (state.diff_view_idx + 13) % 14;
        }
        if compact_icon_button(ui, p, IconKind::ChevronRight, "Next view").clicked() {
            state.diff_view_idx = (state.diff_view_idx + 1) % 14;
        }
        ui.spacing_mut().slider_width = 74.0;
        ui.add(
            egui::Slider::new(&mut state.wipe_position, 0.02..=0.98)
                .text(text_medium("Wipe", 12.0, p.ink_muted))
                .fixed_decimals(2),
        );
        if ui.small_button(text_medium("50%", 11.5, p.ink_secondary)).clicked() {
            state.wipe_position = 0.5;
        }
        ui.checkbox(&mut state.show_heatmap, text_medium("FLIP Magma", 12.0, p.ink_primary));
        if state.show_heatmap {
            ui.spacing_mut().slider_width = 58.0;
            ui.add(
                egui::Slider::new(&mut state.heatmap_opacity, 0.1..=1.0)
                    .text(text_medium("Alpha", 11.5, p.ink_muted))
                    .fixed_decimals(2),
            );
        }
        if ink_toggle_chip(ui, p, "Contact Sheet", state.show_contact_sheet).clicked() {
            state.show_contact_sheet = !state.show_contact_sheet;
        }
    });

    ui.add_space(6.0);
    render_view_selector(ui, state, p);
    ui.add_space(2.0);

    let view_idx = state.diff_view_idx;
    let ctx = ui.ctx().clone();
    if state.show_contact_sheet {
        let sheet_path = state.loaded_job.as_ref().and_then(|j| j.contact_sheet_path.clone());
        if let Some(path) = sheet_path {
            let key = format!("{job_id}:contact_sheet");
            if let Some(tex) = ensure_png_texture(&ctx, state, &key, &path) {
                let avail = ui.available_size();
                let (outer_rect, _) = ui.allocate_exact_size(
                    Vec2::new(avail.x.max(160.0), avail.y.max(160.0)),
                    Sense::hover(),
                );
                let painter = ui.painter_at(outer_rect);
                painter.rect_filled(outer_rect, CornerRadius::same(6), p.bg_optical_bay);
                let tex_sz = tex.resolution_vec2();
                let scale = ((outer_rect.width() - 12.0) / tex_sz.x.max(1.0))
                    .min((outer_rect.height() - 12.0) / tex_sz.y.max(1.0));
                let draw_sz = tex_sz * scale.max(0.1);
                let img_rect = Rect::from_center_size(outer_rect.center(), draw_sz);
                painter.image(tex.id(), img_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                painter.rect_stroke(outer_rect, CornerRadius::same(6), Stroke::new(1.0, p.image_outline), StrokeKind::Inside);
                return;
            }
        }
        ui.label(text_body("qa-contact-sheet.png not found in job directory.", 12.5, p.ink_muted));
        return;
    }

    let vm_opt = state.loaded_job.as_ref().and_then(|j| {
        j.parity_report.as_ref().and_then(|r| {
            r.views
                .iter()
                .find(|v| v.view.index() == view_idx)
                .map(|v| (v.clone(), r.thresholds.clone()))
        })
    });
    if let Some((vm, thresholds)) = vm_opt {
        render_per_view_readout(ui, &vm, &thresholds, p);
        ui.add_space(6.0);
    }

    let ref_path = state.loaded_job.as_ref().and_then(|j| j.ref_views.get(&view_idx).cloned());
    let cand_path = state.loaded_job.as_ref().and_then(|j| j.candidate_views.get(&view_idx).cloned());
    let heat_path = state.loaded_job.as_ref().and_then(|j| j.heatmap_views.get(&view_idx).cloned());

    let ref_tex = ref_path.as_deref().and_then(|p| ensure_png_texture(&ctx, state, &format!("{job_id}:ref:{view_idx}"), p));
    let cand_tex = cand_path.as_deref().and_then(|p| ensure_png_texture(&ctx, state, &format!("{job_id}:cand:{view_idx}"), p));
    let heat_tex = heat_path.as_deref().and_then(|p| ensure_heatmap_texture(&ctx, state, &format!("{job_id}:heat:{view_idx}"), p));

    if ref_tex.is_none() && cand_tex.is_none() {
        ui.centered_and_justified(|ui| {
            ui.label(text_body(
                format!("View {view_idx:02} reference/candidate PNGs unavailable."),
                12.5,
                p.ink_muted,
            ));
        });
        return;
    }
    paint_split_canvas(ui, state, ref_tex.as_ref(), cand_tex.as_ref(), heat_tex.as_ref(), p);
}
