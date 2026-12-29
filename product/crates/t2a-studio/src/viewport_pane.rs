use std::sync::Arc;

use egui::{
    Align2, Color32, ComboBox, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};
use t2a_gpu::ShadingMode;

use crate::fonts::{font_body, font_mono, font_mono_medium, text_body, text_medium};
use crate::icons::IconKind;
use crate::presets::CameraPreset;
use crate::state::{StudioState, WorkbenchTab};
use crate::theme::{
    card_frame, palette_for, secondary_icon_button, segmented_button, segmented_track_frame,
    StudioPalette,
};
use crate::wgpu_callback::ViewportPaintCallback;

const XRAY_HIERARCHY_DOT: Color32 = Color32::from_rgb(125, 180, 216);
const XRAY_SPINES_DOT: Color32 = Color32::from_rgb(52, 199, 130);
const XRAY_CURVES_DOT: Color32 = Color32::from_rgb(229, 160, 64);

pub(crate) fn shading_modes() -> [(ShadingMode, &'static str); 6] {
    [
        (ShadingMode::PbrNeutral, "PBR Neutral"),
        (ShadingMode::MToonCel, "MToon Cel"),
        (ShadingMode::PomHexTile, "POM / Hex"),
        (ShadingMode::Wireframe, "Wireframe"),
        (ShadingMode::WorldNormal, "World Normal"),
        (ShadingMode::FlatClay, "Flat Clay"),
    ]
}

fn xray_layer_toggle(
    ui: &mut Ui,
    p: &StudioPalette,
    checked: &mut bool,
    dot_col: Color32,
    label: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        changed |= ui.checkbox(checked, "").changed();
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 3.5, dot_col);
        ui.painter().circle_stroke(dot_rect.center(), 3.5, Stroke::new(1.0, p.border_strong));
        ui.label(text_body(label, 12.0, p.ink_primary));
    });
    changed
}

fn render_viewport_toolbar(ui: &mut Ui, state: &mut StudioState, max_w: f32, p: &StudioPalette) {
    let narrow = max_w < 820.0;
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(max_w);
        ui.spacing_mut().item_spacing = Vec2::new(7.0, 4.0);
        segmented_track_frame(p).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (mode, label) in shading_modes() {
                    let active = state.render_params.shading_mode == mode;
                    if segmented_button(ui, p, label, active, 0.0).clicked() {
                        state.render_params.shading_mode = mode;
                    }
                }
            });
        });
        if secondary_icon_button(ui, p, IconKind::Grid, "Grid", state.render_params.show_grid)
            .on_hover_text("Toggle calibrated floor grid & axes")
            .clicked()
        {
            state.render_params.show_grid = !state.render_params.show_grid;
        }
        let mut chosen_cam: Option<CameraPreset> = None;
        ComboBox::from_id_salt("viewport_cam_preset")
            .width(76.0)
            .height(26.0)
            .selected_text(text_medium("Camera", 12.0, p.ink_primary))
            .show_ui(ui, |ui| {
                for preset in CameraPreset::ALL {
                    if ui.selectable_label(false, text_body(preset.label(), 12.0, p.ink_primary)).clicked() {
                        chosen_cam = Some(preset);
                    }
                }
            });
        if let Some(preset) = chosen_cam {
            state.apply_camera_preset(preset);
        }
        if secondary_icon_button(ui, p, IconKind::ResetCam, "Fit", false)
            .on_hover_text("Reset & fit orbit camera to asset bounds (F)")
            .clicked()
        {
            state.apply_camera_preset(CameraPreset::Fit);
        }
        if !narrow {
            ui.spacing_mut().slider_width = 44.0;
            ui.add(
                egui::Slider::new(&mut state.render_params.exposure, 0.3..=2.2)
                    .text(text_medium("EV", 12.0, p.ink_muted))
                    .fixed_decimals(2),
            );
        }
    });
    if narrow {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 68.0;
            ui.add(
                egui::Slider::new(&mut state.render_params.exposure, 0.3..=2.2)
                    .text(text_medium("EV", 12.0, p.ink_muted))
                    .fixed_decimals(2),
            );
        });
    }

    if state.active_tab == WorkbenchTab::SkeletonXRay {
        ui.add_space(6.0);
        card_frame(p).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            let inner_w = (max_w - 22.0).max(120.0);
            ui.set_max_width(inner_w);
            ui.set_min_width(inner_w);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
                ui.label(text_medium("X-Ray Layers", 12.0, p.ink_primary));
                let mut changed = false;
                let opts = &mut state.skeleton_opts;
                changed |= xray_layer_toggle(ui, p, &mut opts.show_hierarchy, XRAY_HIERARCHY_DOT, "Hierarchy");
                changed |= xray_layer_toggle(ui, p, &mut opts.show_spines, XRAY_SPINES_DOT, "Spines");
                changed |= xray_layer_toggle(ui, p, &mut opts.show_curves, XRAY_CURVES_DOT, "Curves");
                if changed {
                    state.rebuild_filtered_skeleton();
                }
                if !narrow {
                    ui.spacing_mut().slider_width = 64.0;
                    ui.add(
                        egui::Slider::new(&mut state.skeleton_opts.xray_opacity, 0.2..=1.0)
                            .text(text_medium("Opacity", 12.0, p.ink_muted))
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
                            .text(text_medium("Opacity", 12.0, p.ink_muted))
                            .fixed_decimals(2),
                    );
                });
            }
        });
    }
}

fn draw_hud_card(
    painter: &egui::Painter,
    p: &StudioPalette,
    anchor: Pos2,
    align_right: bool,
    header: (&str, Color32),
    rows: &[(&str, &str, Color32)],
) {
    let line_h = 16.5;
    let header_font = font_mono_medium(11.5);
    let key_font = font_mono(11.5);
    let val_font = font_mono_medium(11.5);
    let key_col_w = 46.0;

    let hdr_w = painter.layout_no_wrap(header.0.to_string(), header_font.clone(), header.1).rect.width();
    let max_row_w = rows
        .iter()
        .map(|(_, val, col)| {
            let vw = painter.layout_no_wrap((*val).to_string(), val_font.clone(), *col).rect.width();
            key_col_w + vw
        })
        .fold(0.0_f32, f32::max);
    let width = hdr_w.max(max_row_w) + 22.0;
    let height = ((rows.len() + 1) as f32) * line_h + 14.0;
    let min_x = if align_right { anchor.x - width } else { anchor.x };
    let rect = Rect::from_min_size(Pos2::new(min_x, anchor.y), Vec2::new(width, height));

    painter.rect_filled(rect, CornerRadius::same(6), p.bg_hud_overlay);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, p.optical_outline),
        StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.left() + 11.0, rect.top() + 7.0),
        Align2::LEFT_TOP,
        header.0,
        header_font,
        header.1,
    );
    for (idx, (key, val, val_col)) in rows.iter().enumerate() {
        let y = rect.top() + 7.0 + ((idx + 1) as f32) * line_h;
        painter.text(
            Pos2::new(rect.left() + 11.0, y),
            Align2::LEFT_TOP,
            *key,
            key_font.clone(),
            p.hud_ink_muted,
        );
        painter.text(
            Pos2::new(rect.left() + 11.0 + key_col_w, y),
            Align2::LEFT_TOP,
            *val,
            val_font.clone(),
            *val_col,
        );
    }
}

fn paint_viewport_overlays(ui: &Ui, rect: Rect, state: &StudioState, p: &StudioPalette) {
    let painter = ui.painter_at(rect);
    if let Some(ref job) = state.loaded_job {
        let asset_name = job
            .asset_ir
            .as_ref()
            .map(|ir| ir.name.as_str())
            .unwrap_or(job.job_id.as_str());
        let l_tris = format!("{}  ·  Meshes {}", job.total_triangles, job.mesh_count);
        let l_mats = format!("{}  ·  Verts {}", job.materials.len(), job.total_vertices);
        let mode_lbl = match state.render_params.shading_mode {
            ShadingMode::PbrNeutral => "PBR Neutral",
            ShadingMode::MToonCel => "MToon Cel",
            ShadingMode::PomHexTile => "POM / Hex",
            ShadingMode::Wireframe => "Wireframe",
            ShadingMode::WorldNormal => "World Normal",
            ShadingMode::FlatClay => "Flat Clay",
        };
        let l_mode = format!("{mode_lbl}  ·  wgpu v30");
        draw_hud_card(
            &painter,
            p,
            Pos2::new(rect.left() + 12.0, rect.top() + 12.0),
            false,
            (asset_name, p.hud_ink_primary),
            &[
                ("Tris", &l_tris, p.hud_ink_primary),
                ("Mats", &l_mats, XRAY_HIERARCHY_DOT),
                ("Mode", &l_mode, p.hud_ink_secondary),
            ],
        );

        if state.active_tab == WorkbenchTab::SkeletonXRay {
            if let Some(ref skel) = job.skeleton_ir {
                let hdr = format!("Proto-Skeleton ({:?})", skel.extraction_method);
                let s_nodes = format!("{}  ·  Joints {}", skel.nodes.len(), skel.curve_skeleton_joints.len());
                let s_spines = format!("{}  ·  Sym {}", skel.primitive_spines.len(), skel.symmetry_pairs.len());
                draw_hud_card(
                    &painter,
                    p,
                    Pos2::new(rect.right() - 12.0, rect.top() + 12.0),
                    true,
                    (&hdr, XRAY_HIERARCHY_DOT),
                    &[
                        ("Nodes", &s_nodes, p.hud_ink_primary),
                        ("Spines", &s_spines, XRAY_SPINES_DOT),
                    ],
                );
            }
        }
    } else if state.shared_scene.is_none() {
        let msg = if state.creator.preview.is_some() { "Preparing 3D preview…" } else { "Generate a preview or load a job" };
        painter.text(rect.center(), Align2::CENTER_CENTER, msg, font_body(13.), p.hud_ink_muted);
    }

    let hint = if rect.width() < 360.0 { "Orbit · Pan · Zoom" } else if rect.width() < 430.0 {
        "LMB Orbit · RMB Pan · Scroll Zoom · Dbl-Click Reset"
    } else {
        "LMB Orbit  ·  RMB Pan  ·  Scroll Zoom  ·  Dbl-Click Reset"
    };
    let hint_font = font_mono_medium(11.5);
    let hint_w = painter
        .layout_no_wrap(hint.to_string(), hint_font.clone(), p.hud_ink_secondary)
        .rect
        .width();
    let max_pill_w = (rect.width() - 24.0).max(80.0);
    let hint_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 30.0),
        Vec2::new((hint_w + 18.0).min(max_pill_w), 22.0),
    );
    painter.rect_filled(hint_rect, CornerRadius::same(4), p.bg_hud_overlay);
    painter.rect_stroke(
        hint_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, p.optical_outline),
        StrokeKind::Inside,
    );
    painter.text(
        hint_rect.center(),
        Align2::CENTER_CENTER,
        hint,
        hint_font,
        p.hud_ink_secondary,
    );
}

pub fn show_3d_viewport_pane(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    let pane_w = ui.available_width().max(160.0);
    render_viewport_toolbar(ui, state, pane_w, p);
    ui.add_space(6.0);

    let avail = ui.available_size();
    let vp_size = Vec2::new(pane_w.min(avail.x).max(1.0), avail.y.max(1.0));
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
        state.apply_camera_preset(CameraPreset::Fit);
    }

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), p.bg_optical_bay);

    let character = state.character_preview();
    if character && state.creator.animate_physics {
        state.creator.anim_phase = (state.creator.anim_phase + ui.input(|i| i.stable_dt.min(0.06)) * 4.0) % std::f32::consts::TAU;
        ui.ctx().request_repaint();
    }
    let cb = ViewportPaintCallback {
        motion: character.then(|| state.creator.motion()),
        physics: (character && state.render_params.show_physics_overlay).then(|| state.creator.physics_preview_ir.clone()),
        hidden: state.creator.part_visibility.iter().filter(|(_, visible)| !**visible).map(|(name, _)| name.clone()).collect(),
        viewport_size_points: [rect.width(), rect.height()],
        camera: state.camera,
        params: state.effective_render_params(),
        scene: state.shared_scene.as_ref().map(Arc::clone),
        scene_revision: state.scene_revision,
        skeleton: state.filtered_skeleton.as_ref().map(Arc::clone),
        skeleton_revision: state.skeleton_revision,
    };
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, cb));
    paint_viewport_overlays(ui, rect, state, p);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, p.image_outline),
        StrokeKind::Inside,
    );
}
