use std::path::Path;

use egui::{
    Align2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2,
};
use t2a_types::{ParityCameraViewKind, ParityThresholds, ParityViewMetrics};

use crate::channel_ops::view_passes_all_gates;
use crate::fonts::{font_mono_medium, text_body, text_medium, text_mono_medium};
use crate::icons::{draw_magma_scale_bar, draw_wipe_handle};
use crate::job_loader::load_png_as_color_image;
use crate::state::StudioState;
use crate::theme::{
    tab_button, BG_CANVAS, BG_ELEVATED, BG_HOVER, BG_PANEL, BG_SURFACE, BORDER, BORDER_STRONG,
    BRONZE, BRONZE_TINT, CRIMSON, CRIMSON_BG, EMERALD, ICE, ICE_BRIGHT, IMAGE_OUTLINE, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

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

fn render_per_view_readout(ui: &mut Ui, vm: &ParityViewMetrics, t: &ParityThresholds) {
    let flip_ok = vm.flip_mean < t.flip_mean_max;
    let iou_ok = vm.silhouette_iou >= t.silhouette_iou_min;
    let de_ok = vm.albedo_delta_e00_mean < t.albedo_delta_e00_mean_max
        && vm.albedo_delta_e00_p95 < t.albedo_delta_e00_p95_max;
    let ssim_ok = vm.ssim >= t.ssim_min;
    let norm_ok = vm.world_normal_error_mean_deg < t.world_normal_error_mean_deg_max
        && vm.world_normal_error_p95_deg < t.world_normal_error_p95_deg_max;

    let box_w = ui.available_width().max(160.0);
    Frame::NONE
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            let inner_w = (box_w - 20.0).max(120.0);
            ui.set_max_width(inner_w);
            ui.set_min_width(inner_w);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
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
                    let col = if ok { EMERALD } else { CRIMSON };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(text_body(name, 11.5, TEXT_MUTED));
                        ui.label(text_mono_medium(val, 12.0, col));
                    });
                }
            });
        });
}

fn render_view_chip(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    view_ok: Option<bool>,
    chip_w: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(chip_w, 26.0), Sense::click());
    let dot_col = match view_ok {
        Some(true) => EMERALD,
        Some(false) => CRIMSON,
        None if selected => BRONZE,
        None => TEXT_MUTED,
    };
    let (fill, border, text_col) = if selected {
        (BRONZE_TINT, BRONZE, TEXT_PRIMARY)
    } else if resp.hovered() {
        (BG_HOVER, BORDER_STRONG, TEXT_PRIMARY)
    } else {
        match view_ok {
            Some(true) => (BG_SURFACE, BORDER, TEXT_SECONDARY),
            Some(false) => (CRIMSON_BG, CRIMSON.linear_multiply(0.55), CRIMSON),
            None => (BG_ELEVATED, BORDER, TEXT_MUTED),
        }
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);
    painter.circle_filled(Pos2::new(rect.left() + 10.0, rect.center().y), 3.0, dot_col);
    painter.text(
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font_mono_medium(11.5),
        text_col,
    );
    resp
}

fn render_view_selector(ui: &mut Ui, state: &mut StudioState) {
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
                let mut resp = render_view_chip(ui, short_view_label(view), selected, view_info.map(|(ok, _)| ok), chip_w);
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
) {
    let scale_bar_reserve = 46.0;
    let avail = ui.available_size();
    let canvas_w = avail.x.max(180.0);
    let canvas_h = (avail.y - scale_bar_reserve).max(160.0);
    let (outer_rect, resp) = ui.allocate_exact_size(
        Vec2::new(canvas_w, canvas_h),
        Sense::click_and_drag(),
    );
    let side = (outer_rect.width() - 8.0).min(outer_rect.height() - 8.0).max(150.0);
    let img_rect = Rect::from_center_size(outer_rect.center(), Vec2::splat(side));

    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.02, 0.98);
            state.wipe_position = t;
        }
    }

    let painter = ui.painter_at(outer_rect);
    painter.rect_filled(outer_rect, CornerRadius::same(6), BG_CANVAS);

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
    painter.rect_stroke(img_rect, CornerRadius::same(3), Stroke::new(1.0, IMAGE_OUTLINE), StrokeKind::Outside);
    painter.line_segment(
        [Pos2::new(split_x, img_rect.top()), Pos2::new(split_x, img_rect.bottom())],
        Stroke::new(1.5, ICE_BRIGHT),
    );
    draw_wipe_handle(&painter, Pos2::new(split_x, img_rect.center().y), ICE_BRIGHT);

    let badge_bg = Color32::from_rgba_unmultiplied(13, 14, 16, 215);
    let badge_font = font_mono_medium(11.5);
    let compact = img_rect.width() < 310.0;
    let (l_lbl, r_lbl) = if compact {
        ("REF", "BAKED")
    } else {
        ("REF · Three.js", "BAKED · Canonical")
    };
    let l_w = painter.layout_no_wrap(l_lbl.to_string(), badge_font.clone(), ICE).rect.width() + 16.0;
    let r_w = painter.layout_no_wrap(r_lbl.to_string(), badge_font.clone(), BRONZE).rect.width() + 16.0;
    for (badge_rect, label, col) in [
        (Rect::from_min_size(Pos2::new(img_rect.left() + 8.0, img_rect.top() + 8.0), Vec2::new(l_w, 22.0)), l_lbl, ICE),
        (Rect::from_min_size(Pos2::new(img_rect.right() - r_w - 8.0, img_rect.top() + 8.0), Vec2::new(r_w, 22.0)), r_lbl, BRONZE),
    ] {
        painter.rect_filled(badge_rect, CornerRadius::same(4), badge_bg);
        painter.rect_stroke(badge_rect, CornerRadius::same(4), Stroke::new(1.0, IMAGE_OUTLINE), StrokeKind::Inside);
        painter.text(badge_rect.center(), Align2::CENTER_CENTER, label, badge_font.clone(), col);
    }

    ui.add_space(6.0);
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(canvas_w, 38.0), Sense::hover());
    let overlay_pct = state
        .show_heatmap
        .then_some((state.heatmap_opacity * 100.0).round() as u32);
    draw_magma_scale_bar(ui.painter(), bar_rect, overlay_pct);
}

pub fn show_diff_pane(ui: &mut Ui, state: &mut StudioState) {
    let Some(job_id) = state.loaded_job.as_ref().map(|j| j.job_id.clone()) else {
        ui.centered_and_justified(|ui| {
            ui.label(text_body("No 14-view Parity QA captures loaded yet.", 13.0, TEXT_MUTED));
        });
        return;
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        ui.spacing_mut().slider_width = 74.0;
        ui.add(egui::Slider::new(&mut state.wipe_position, 0.02..=0.98).text(text_medium("Wipe", 12.0, TEXT_MUTED)).fixed_decimals(2));
        ui.checkbox(&mut state.show_heatmap, text_medium("FLIP Magma", 12.0, BRONZE));
        if state.show_heatmap {
            ui.spacing_mut().slider_width = 62.0;
            ui.add(egui::Slider::new(&mut state.heatmap_opacity, 0.1..=1.0).text(text_medium("Alpha", 11.5, TEXT_MUTED)).fixed_decimals(2));
        }
        if tab_button(ui, "Contact Sheet", state.show_contact_sheet).clicked() {
            state.show_contact_sheet = !state.show_contact_sheet;
        }
    });

    ui.add_space(6.0);
    render_view_selector(ui, state);
    ui.add_space(2.0);

    let view_idx = state.diff_view_idx;
    let ctx = ui.ctx().clone();
    if state.show_contact_sheet {
        let sheet_path = state.loaded_job.as_ref().and_then(|j| j.contact_sheet_path.clone());
        if let Some(path) = sheet_path {
            let key = format!("{job_id}:contact_sheet");
            if let Some(tex) = ensure_png_texture(&ctx, state, &key, &path) {
                let avail = ui.available_size();
                let tex_sz = tex.resolution_vec2();
                let scale = (avail.x / tex_sz.x.max(1.0)).min(avail.y / tex_sz.y.max(1.0));
                let draw_sz = tex_sz * scale.max(0.1);
                ui.centered_and_justified(|ui| {
                    ui.image((tex.id(), draw_sz));
                });
                return;
            }
        }
        ui.label(text_body("qa-contact-sheet.png not found in job directory.", 12.5, TEXT_MUTED));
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
        render_per_view_readout(ui, &vm, &thresholds);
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
                TEXT_MUTED,
            ));
        });
        return;
    }
    paint_split_canvas(ui, state, ref_tex.as_ref(), cand_tex.as_ref(), heat_tex.as_ref());
}
