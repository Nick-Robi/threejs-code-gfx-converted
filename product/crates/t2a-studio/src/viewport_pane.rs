use std::sync::Arc;

use egui::{Align2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use t2a_gpu::{OrbitCamera, ShadingMode};

use crate::fonts::{font_body, font_mono_medium, text_body, text_medium};
use crate::icons::IconKind;
use crate::state::{StudioState, WorkbenchTab};
use crate::theme::{
    icon_action_button, tab_button, BG_CANVAS, BG_PANEL, BORDER, BRONZE, EMERALD, ICE,
    IMAGE_OUTLINE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::wgpu_callback::ViewportPaintCallback;

fn shading_modes() -> [(ShadingMode, &'static str); 4] {
    [
        (ShadingMode::PbrNeutral, "PBR Neutral"),
        (ShadingMode::Wireframe, "Wireframe"),
        (ShadingMode::WorldNormal, "World Normal"),
        (ShadingMode::FlatClay, "Flat Clay"),
    ]
}

fn render_viewport_toolbar(ui: &mut Ui, state: &mut StudioState, max_w: f32) {
    let narrow = max_w < 580.0;
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(max_w);
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
        for (mode, label) in shading_modes() {
            let active = state.render_params.shading_mode == mode;
            if tab_button(ui, label, active).clicked() {
                state.render_params.shading_mode = mode;
            }
        }
        ui.add_space(4.0);
        ui.checkbox(&mut state.render_params.show_grid, text_body("Grid", 12.0, TEXT_SECONDARY));
        if icon_action_button(ui, IconKind::ResetCam, "Reset", false, ICE)
            .on_hover_text("Reset orbit camera to asset bounds")
            .clicked()
        {
            if let Some(ref scene) = state.shared_scene {
                state.camera = OrbitCamera::fit_bounds(&scene.bounds);
            } else {
                state.camera = OrbitCamera::default();
            }
        }
        if !narrow {
            ui.spacing_mut().slider_width = 52.0;
            ui.add(
                egui::Slider::new(&mut state.render_params.exposure, 0.3..=2.2)
                    .text(text_medium("EV", 12.0, TEXT_MUTED))
                    .fixed_decimals(2),
            );
        }
    });
    if narrow {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 64.0;
            ui.add(
                egui::Slider::new(&mut state.render_params.exposure, 0.3..=2.2)
                    .text(text_medium("EV", 12.0, TEXT_MUTED))
                    .fixed_decimals(2),
            );
        });
    }

    if state.active_tab == WorkbenchTab::SkeletonXRay {
        ui.add_space(6.0);
        Frame::NONE
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(10, 5))
            .show(ui, |ui| {
                let inner_w = (max_w - 20.0).max(120.0);
                ui.set_max_width(inner_w);
                ui.set_min_width(inner_w);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                    ui.label(text_medium("X-Ray Layers", 12.0, ICE));
                    let mut changed = false;
                    changed |= ui
                        .checkbox(
                            &mut state.skeleton_opts.show_hierarchy,
                            text_body("Hierarchy", 12.0, ICE),
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut state.skeleton_opts.show_spines,
                            text_body("Spines (N/B)", 12.0, EMERALD),
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut state.skeleton_opts.show_curves,
                            text_body("Curves", 12.0, BRONZE),
                        )
                        .changed();
                    if changed {
                        state.rebuild_filtered_skeleton();
                    }
                    if !narrow {
                        ui.spacing_mut().slider_width = 64.0;
                        ui.add(
                            egui::Slider::new(&mut state.skeleton_opts.xray_opacity, 0.2..=1.0)
                                .text(text_medium("Opacity", 12.0, TEXT_MUTED))
                                .fixed_decimals(2),
                        );
                    }
                });
                if narrow {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().slider_width = 72.0;
                        ui.add(
                            egui::Slider::new(&mut state.skeleton_opts.xray_opacity, 0.2..=1.0)
                                .text(text_medium("Opacity", 12.0, TEXT_MUTED))
                                .fixed_decimals(2),
                        );
                    });
                }
            });
    }
}

fn draw_hud_card(painter: &egui::Painter, anchor: Pos2, align_right: bool, lines: &[(&str, Color32)]) {
    let line_h = 16.5;
    let font = font_mono_medium(11.5);
    let max_text_w = lines
        .iter()
        .map(|(text, color)| {
            painter
                .layout_no_wrap((*text).to_string(), font.clone(), *color)
                .rect
                .width()
        })
        .fold(0.0_f32, f32::max);
    let width = (max_text_w + 20.0).max(178.0);
    let height = (lines.len() as f32) * line_h + 14.0;
    let min_x = if align_right { anchor.x - width } else { anchor.x };
    let rect = Rect::from_min_size(Pos2::new(min_x, anchor.y), Vec2::new(width, height));
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        Color32::from_rgba_unmultiplied(13, 14, 16, 218),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, IMAGE_OUTLINE),
        StrokeKind::Inside,
    );
    for (idx, (text, color)) in lines.iter().enumerate() {
        painter.text(
            Pos2::new(rect.left() + 10.0, rect.top() + 7.0 + (idx as f32) * line_h),
            Align2::LEFT_TOP,
            *text,
            font.clone(),
            *color,
        );
    }
}

fn paint_viewport_overlays(ui: &Ui, rect: Rect, state: &StudioState) {
    let painter = ui.painter_at(rect);
    if let Some(ref job) = state.loaded_job {
        let asset_name = job
            .asset_ir
            .as_ref()
            .map(|ir| ir.name.as_str())
            .unwrap_or(job.job_id.as_str());
        let l1 = format!("Asset  {asset_name}");
        let l2 = format!("Tris   {}  ·  Meshes {}", job.total_triangles, job.mesh_count);
        let l3 = format!("Mats   {}  ·  Verts {}", job.materials.len(), job.total_vertices);
        let mode_lbl = match state.render_params.shading_mode {
            ShadingMode::PbrNeutral => "PBR Neutral",
            ShadingMode::Wireframe => "Wireframe",
            ShadingMode::WorldNormal => "World Normal",
            ShadingMode::FlatClay => "Flat Clay",
        };
        let l4 = format!("Mode   {mode_lbl}  ·  wgpu v30");
        draw_hud_card(
            &painter,
            Pos2::new(rect.left() + 12.0, rect.top() + 12.0),
            false,
            &[
                (&l1, BRONZE),
                (&l2, TEXT_PRIMARY),
                (&l3, ICE),
                (&l4, TEXT_MUTED),
            ],
        );

        if state.active_tab == WorkbenchTab::SkeletonXRay {
            if let Some(ref skel) = job.skeleton_ir {
                let s1 = format!("Proto-Skeleton ({:?})", skel.extraction_method);
                let s2 = format!(
                    "Nodes  {}  ·  Joints {}",
                    skel.nodes.len(),
                    skel.curve_skeleton_joints.len()
                );
                let s3 = format!(
                    "Spines {}  ·  Symmetry {}",
                    skel.primitive_spines.len(),
                    skel.symmetry_pairs.len()
                );
                draw_hud_card(
                    &painter,
                    Pos2::new(rect.right() - 12.0, rect.top() + 12.0),
                    true,
                    &[(&s1, ICE), (&s2, TEXT_PRIMARY), (&s3, BRONZE)],
                );
            }
        }
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No baked GLB loaded yet — click Translate & Bake or pick a job from History",
            font_body(13.0),
            TEXT_MUTED,
        );
    }

    let hint = if rect.width() < 430.0 {
        "LMB Orbit · RMB Pan · Scroll Zoom · Dbl-Click Reset"
    } else {
        "LMB Orbit  ·  RMB Pan  ·  Scroll Zoom  ·  Dbl-Click Reset"
    };
    let hint_font = font_mono_medium(11.5);
    let hint_w = painter
        .layout_no_wrap(hint.to_string(), hint_font.clone(), TEXT_MUTED)
        .rect
        .width();
    let max_pill_w = (rect.width() - 24.0).max(80.0);
    let hint_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 30.0),
        Vec2::new((hint_w + 16.0).min(max_pill_w), 22.0),
    );
    painter.rect_filled(
        hint_rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(13, 14, 16, 200),
    );
    painter.rect_stroke(
        hint_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, IMAGE_OUTLINE),
        StrokeKind::Inside,
    );
    painter.text(
        hint_rect.center(),
        Align2::CENTER_CENTER,
        hint,
        hint_font,
        TEXT_MUTED,
    );
}

pub fn show_3d_viewport_pane(ui: &mut Ui, state: &mut StudioState) {
    let pane_w = ui.available_width().max(160.0);
    render_viewport_toolbar(ui, state, pane_w);
    ui.add_space(6.0);

    let avail = ui.available_size();
    let vp_size = Vec2::new(pane_w.min(avail.x).max(120.0), avail.y.max(160.0));
    let (rect, resp) = ui.allocate_exact_size(vp_size, Sense::click_and_drag());

    if resp.dragged_by(egui::PointerButton::Primary) {
        let delta = resp.drag_delta();
        if ui.input(|i| i.modifiers.shift) {
            state.camera.pan(-delta.x * 0.0025, delta.y * 0.0025);
        } else {
            state.camera.orbit(-delta.x * 0.0085, delta.y * 0.0085);
        }
    }
    if resp.dragged_by(egui::PointerButton::Secondary)
        || resp.dragged_by(egui::PointerButton::Middle)
    {
        let delta = resp.drag_delta();
        state.camera.pan(-delta.x * 0.0025, delta.y * 0.0025);
    }
    if resp.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.1 {
            let factor = (1.0 - scroll_y * 0.0025).clamp(0.75, 1.35);
            state.camera.zoom(factor);
        }
    }
    if resp.double_clicked() {
        if let Some(ref scene) = state.shared_scene {
            state.camera = OrbitCamera::fit_bounds(&scene.bounds);
        }
    }

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), BG_CANVAS);

    let cb = ViewportPaintCallback {
        viewport_size_points: [rect.width(), rect.height()],
        camera: state.camera,
        params: state.effective_render_params(),
        scene: state.shared_scene.as_ref().map(Arc::clone),
        scene_revision: state.scene_revision,
        skeleton: state.filtered_skeleton.as_ref().map(Arc::clone),
        skeleton_revision: state.skeleton_revision,
    };
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, cb));
    paint_viewport_overlays(ui, rect, state);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, IMAGE_OUTLINE),
        StrokeKind::Inside,
    );
}
