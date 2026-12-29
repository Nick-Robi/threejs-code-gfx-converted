use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::{Context, Ui};
use t2a_gpu::{GpuContext, LightingPreset, LoadedGlbScene, OrbitCamera, ViewportRenderer, ViewportRenderParams};
use t2a_runtime::flagship_pipeline::{compose_calibrated_turnaround_from_scene, compute_sheet_head_camera_bounds,
    measure_loaded_scene_diagnostics, MeasuredTurnaroundDiagnostics, TurnaroundComposeResult};
use t2a_runtime::FlagshipRunRequest;
use crate::wgpu_callback::ViewportPaintCallback;
use t2a_types::EngineTarget;
use tokio::sync::oneshot;

use crate::backend::StudioBackend;
use crate::creator_pane::{heading, refresh};
use crate::icons::IconKind;
use crate::theme::{badge_chip, palette_for, primary_cta_button, secondary_icon_button};
use crate::wardrobe_panel::{choices, slide};
use crate::{CharacterPose, StudioState, WorkbenchTab};

pub fn export_request(state: &StudioState, out_dir: PathBuf) -> FlagshipRunRequest {
    let c = &state.creator;
    let character = c.spec.category == "character";
    let options = &state.options;
    FlagshipRunRequest {
        spec: c.spec.clone(),
        detailed: c.detailed_mode,
        out_dir,
        resolution: options.resolution,
        ssaa: options.ssaa_factor,
        targets: options.targets.iter().copied()
            .filter(|t| !(c.zero_blender_default && *t == EngineTarget::Usdz)).collect(),
        export_vrm: character && c.export_vrm1,
        export_physics_packs: character && c.export_physics_packs,
        export_rigged_glb: character && c.export_rigged_glb,
        run_nedo_drape: character,
        render_turnaround: true,
        enable_blender: !c.zero_blender_default,
        run_parity_qa: options.run_parity_qa,
        bake_ao: options.bake_ao,
        ..Default::default()
    }
}

pub fn start_export(state: &mut StudioState, backend: &StudioBackend) {
    if !state.is_creator_source() || !state.can_generate() { return; }
    let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = backend.artifact_root_dir().join(format!("{}-{id}", state.creator.spec.preset));
    let request = export_request(state, dir);
    state.active_job_id = None;
    state.flagship_running = true;
    state.is_running_job = true;
    state.job_progress_pct = 5.0;
    state.status_banner = Some("Translating and exporting (Zero-Blender Flagship)…".into());
    backend.spawn_flagship_export(request);
}

pub(crate) fn poll_export(ctx: &Context, state: &mut StudioState) {
    if let Some(rx) = &mut state.creator.sheet {
        match rx.try_recv() {
            Err(oneshot::error::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(60)),
            result => {
                state.creator.sheet = None;
                match result.unwrap_or_else(|_| Err("Render worker stopped".into())) {
                    Ok(path) => {
                        state.textures.remove("turnaround");
                        state.creator.turnaround_png_path = Some(path);
                        state.status_banner = None;
                    }
                    Err(e) => state.status_banner = Some(format!("Turnaround failed · {e}")),
                }
            }
        }
    }
    let Some(rx) = &mut state.creator.export else { return };
    let result = match rx.try_recv() {
        Err(oneshot::error::TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        Err(_) => Err("Export worker stopped".into()),
        Ok(result) => result,
    };
    state.creator.export = None;
    match result {
        Ok(report) => {
            if state.is_creator_source() {
                let preview = state.shared_scene.take().filter(|_| state.character_preview());
                let camera = state.camera;
                state.load_job_from_dir(&report.out_dir);
                if preview.is_some() {
                    state.shared_scene = preview;
                    state.camera = camera;
                    state.creator.preview_revision = Some(state.scene_revision);
                }
                state.creator.turnaround_png_path = report.turnaround_sheet_path;
                state.creator.vrm_verified = report.vrm_valid;
                state.creator.vrm_valid = report.vrm_valid.unwrap_or(false);
                state.creator.nedo_penetrations = report.nedo_penetrations;
                state.creator.last_export_dir = Some(report.out_dir.clone());
                if state.active_tab != WorkbenchTab::Turnaround {
                    state.active_tab = WorkbenchTab::OutputsRecipe;
                }
            }
            state.status_banner = Some(format!("Exported to {}", report.out_dir.display()));
        }
        Err(err) => state.status_banner = Some(format!("Export failed · {err}")),
    }
}

pub fn select_lighting(state: &mut StudioState, mood: LightingPreset) {
    state.render_params.lighting_preset = mood;
    state.creator.spec.shading.lighting_mood = match mood {
        LightingPreset::Neon => "neon_rim".into(),
        _ => mood.label().to_ascii_lowercase(),
    };
}

fn motion(ui: &mut Ui, state: &mut StudioState) {
    use CharacterPose::*;
    let p = palette_for(state.theme_grade);
    heading(ui, state, IconKind::Skeleton, "Pose");
    ui.horizontal_wrapped(|ui| {
        for (pose, label) in [(TPose, "T-Pose"), (APose, "A-Pose"), (Idle, "Idle"),
            (Stride, "Stride"), (ShakeTest, "Shake Test")] {
            if ui.selectable_value(&mut state.creator.pose, pose, label).changed() {
                state.creator.anim_phase = 0.;
                state.creator.animate_physics = matches!(pose, Idle | Stride | ShakeTest);
                state.active_tab = WorkbenchTab::Viewport3D;
            }
        }
    });
    let play = &mut state.creator.animate_physics;
    let (icon, label) = if *play { (IconKind::Stop, "Pause physics") } else { (IconKind::Play, "Play physics") };
    if secondary_icon_button(ui, p, icon, label, *play).clicked() {
        *play = !*play;
        state.active_tab = WorkbenchTab::Viewport3D;
    }
    ui.checkbox(&mut state.render_params.show_physics_overlay, "Show colliders & springs");
    ui.separator();
    heading(ui, state, IconKind::SceneTree, "Springs & NeDO cloth");
    let physics = &mut state.creator.spec.physics;
    slide(ui, "Hair stiffness", &mut physics.hair_stiffness, 0.0..=1.);
    slide(ui, "Hair drag", &mut physics.hair_drag, 0.0..=1.);
    slide(ui, "Elasticity", &mut physics.jiggle_elasticity, 0.0..=1.);
    choices(ui, "Fabric", &mut physics.cloth_preset, "silk cotton denim leather pleated");
    slide(ui, "Wind X", &mut physics.wind[0], -5.0..=5.);
    slide(ui, "Wind Z", &mut physics.wind[2], -5.0..=5.);
    ui.weak("The live preview approximates motion. Export runs the NeDO solver.");
    ui.separator();
}

pub(crate) fn draw_export_badges(ui: &mut Ui, state: &StudioState, character: bool) {
    let p = palette_for(state.theme_grade);
    if state.creator.zero_blender_default { badge_chip(ui, "Zero-Blender", p.accent_tint, p.accent, p.border); }
    let vrm_state = state.creator.vrm_verified.or_else(|| state.creator.vrm_valid.then_some(true));
    if character || vrm_state.is_some() {
        match vrm_state {
            Some(true) => badge_chip(ui, "VRM 1.0 VERIFIED", p.pass_bg, p.pass, p.pass_border),
            Some(false) => badge_chip(ui, "VRM 1.0 FAILED", p.fail_bg, p.fail, p.fail_border),
            None => badge_chip(ui, "VRM 1.0 unchecked", p.bg_card, p.ink_primary, p.border),
        }
    }
    if let Some(pen) = state.creator.nedo_penetrations {
        let (lbl, bg, fg, bd) = if pen == 0 { ("NeDO 0 Penetrations".into(), p.pass_bg, p.pass, p.pass_border) }
            else { (format!("NeDO {pen} Penetrations"), p.fail_bg, p.fail, p.fail_border) };
        badge_chip(ui, &lbl, bg, fg, bd);
    }
}

fn export_bar(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let p = palette_for(state.theme_grade);
    ui.separator();
    heading(ui, state, IconKind::Outputs, "Export");
    let c = &mut state.creator;
    ui.checkbox(&mut c.zero_blender_default, "Zero-Blender mode (default)");
    if c.spec.category == "character" {
        ui.checkbox(&mut c.export_vrm1, "VRM 1.0 (.vrm)");
        ui.checkbox(&mut c.export_rigged_glb, "Rigged physics GLB");
        ui.checkbox(&mut c.export_physics_packs, "Physics engine packs");
        ui.weak("Unity, UE5, Godot, Web + TinyNeDO");
    }
    ui.horizontal_wrapped(|ui| {
        for (target, label) in [
            (EngineTarget::Unity, "Unity"), (EngineTarget::Ue5, "UE5"), (EngineTarget::Godot, "Godot"),
            (EngineTarget::Roblox, "Roblox"), (EngineTarget::Web, "Web"),
        ] {
            let mut on = state.options.targets.contains(&target);
            if ui.checkbox(&mut on, label).changed() {
                if on { state.options.targets.push(target); }
                else { state.options.targets.retain(|&v| v != target); }
            }
        }
    });
    if let Some(dir) = &state.creator.last_export_dir {
        let txt = dir.display().to_string();
        ui.add(egui::Label::new(egui::RichText::new(&txt).small().weak()).truncate()).on_hover_text(txt);
    }
    if state.creator.export.is_some() || state.is_running_job {
        ui.horizontal(|ui| { ui.spinner(); ui.label("Exporting…"); });
    } else if ui.add_enabled_ui(state.can_generate(), |ui| primary_cta_button(ui, p, "Translate & Export")).inner.clicked() {
        start_export(state, backend);
    }
}

pub fn show(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let before = state.creator.spec.clone();
    let creator = state.is_creator_source();
    ui.spacing_mut().item_spacing = egui::vec2(5., 5.);
    if creator { ui.horizontal_wrapped(|ui| draw_export_badges(ui, state, before.category == "character")); }
    ui.add_enabled_ui(!creator || state.can_generate(), |ui| {
        if creator && before.category == "character" { motion(ui, state); }
        heading(ui, state, IconKind::ThemeLight, "Lighting");
        ui.horizontal_wrapped(|ui| {
            for mood in LightingPreset::ALL {
                if ui.selectable_label(state.render_params.lighting_preset == mood, mood.label()).clicked() {
                    select_lighting(state, mood);
                }
            }
        });
        ui.separator();
        heading(ui, state, IconKind::Cube, "Shader");
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in crate::viewport_pane::shading_modes() {
                ui.selectable_value(&mut state.render_params.shading_mode, mode, label);
            }
        });
        slide(ui, "Rim strength", &mut state.render_params.rim_strength, 0.0..=3.);
        let s = &mut state.creator.spec.shading;
        if creator && before.category == "character" {
            slide(ui, "Face normals", &mut s.anime_face_normals, 0.0..=1.);
        }
        let mut mm = state.render_params.outline_width_mm;
        slide(ui, "Outline · mm", &mut mm, 0.0..=8.);
        if mm != state.render_params.outline_width_mm {
            state.render_params.outline_width_mm = mm;
            state.render_params.outline_strength = 0.;
            if creator { s.outline_width = mm / 1000.; }
        }
    });
    if creator {
        if before != state.creator.spec {
            let after = &state.creator.spec;
            if before.shading.anime_face_normals != after.shading.anime_face_normals
                || before.shading.outline_width != after.shading.outline_width
                || before.physics.cloth_preset != after.physics.cloth_preset {
                refresh(state, backend, false);
            } else {
                let shader = state.render_params.shading_mode;
                crate::apply_flagship_to_workspace(state);
                state.render_params.shading_mode = shader;
                state.status_banner = None;
            }
        }
        export_bar(ui, state, backend);
    } else {
        ui.weak("Generate a design in Create for motion and character export.");
    }
}

pub fn start_sheet(state: &mut StudioState, backend: &StudioBackend) {
    if state.shared_scene.is_none() || state.creator.preview.is_some() || state.creator.pending.is_some() {
        state.status_banner = Some("Wait for the scene preview before rendering views.".into());
        return;
    }
    let frame = ViewportPaintCallback::from_state(state, [640.; 2]);
    let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = backend.artifact_root_dir().join(format!("views-{id}/turnaround_sheet.png"));
    let (tx, rx) = oneshot::channel();
    state.creator.sheet = Some(rx);
    let spec = state.creator.spec.clone();
    backend.runtime.spawn_blocking(move || {
        let scene = frame.scene.as_deref().expect("checked preview");
        let result = render_sheet_frame(scene, &spec, frame.params, &path, Some(&frame)).map(|r| r.output_png).map_err(|e| e.to_string());
        let _ = tx.send(result);
    });
}

pub fn render_sheet(scene: &LoadedGlbScene, spec: &t2a_ir::flagship::FlagshipSpec,
    params: ViewportRenderParams, path: &Path) -> anyhow::Result<TurnaroundComposeResult> {
    render_sheet_frame(scene, spec, params, path, None)
}

mod sheet_views;
pub(crate) use sheet_views::SheetViews;

fn render_sheet_frame(scene: &LoadedGlbScene, spec: &t2a_ir::flagship::FlagshipSpec, mut params: ViewportRenderParams,
    path: &Path, frame: Option<&ViewportPaintCallback>) -> anyhow::Result<TurnaroundComposeResult> {
    use image::RgbaImage;
    spec.validate().map_err(anyhow::Error::msg)?;
    let canonical = crate::creator_state::scene_with_canonical_material_names(scene);
    let diag = measure_loaded_scene_diagnostics(&canonical, spec);
    let gpu = GpuContext::new_headless()?;
    let mut renderer = ViewportRenderer::new(gpu.device.clone(), gpu.queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    renderer.load_scene(scene);
    if let Some(frame) = frame { frame.prepare_turnaround(&mut renderer, scene); }
    let dim = 640u32;
    params.show_grid = false;
    params.clear_color = [0.065, 0.085, 0.12, 1.];
    let id = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let views_dir = path.with_extension(format!("{id}.views"));
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let mut views = SheetViews::create(views_dir)?;
    let cameras = sheet_cameras_with_diag(scene, &diag, spec);
    let mut head_cam_y_bounds = None;
    for (name, cam) in cameras {
        if name == "head_00.png" {
            let (target_y, half_h) = (cam.target[1], cam.ortho_half_height);
            head_cam_y_bounds = Some((f64::from(target_y - half_h), f64::from(target_y + half_h)));
        }
        let px = renderer.render_offscreen_rgba8(&gpu, dim, dim, &cam, &params)?;
        let img = RgbaImage::from_raw(dim, dim, px).ok_or_else(|| anyhow::anyhow!("Invalid render dimensions"))?;
        img.write_to(&mut views.create_frame(&name)?, image::ImageFormat::Png)?;
    }
    Ok(compose_calibrated_turnaround_from_scene(&canonical, spec, views.directory(), path, head_cam_y_bounds)?)
}

pub fn sheet_cameras(scene: &LoadedGlbScene, spec: &t2a_ir::flagship::FlagshipSpec) -> Vec<(String, OrbitCamera)> {
    let diag = crate::creator_state::measure_scene_diagnostics(scene, spec);
    sheet_cameras_with_diag(scene, &diag, spec)
}

fn sheet_cameras_with_diag(scene: &LoadedGlbScene, diag: &MeasuredTurnaroundDiagnostics,
    spec: &t2a_ir::flagship::FlagshipSpec) -> Vec<(String, OrbitCamera)> {
    let mut cameras = Vec::with_capacity(8);
    let character = spec.category == "character";
    let max_ext = scene.bounds.size().into_iter().fold(0.1, f32::max);
    let c = scene.bounds.center();
    let mut cam = OrbitCamera { target: c, pitch: 0., orthographic: true, ortho_half_height: max_ext * 0.56,
        ..OrbitCamera::fit_bounds(&scene.bounds) };
    let cardinals = [(0, 0.0_f32), (1, std::f32::consts::PI), (2, -std::f32::consts::FRAC_PI_2), (3, std::f32::consts::FRAC_PI_2)];
    for (idx, yaw) in cardinals {
        cam.yaw = yaw;
        cameras.push((format!("view_{idx:02}.png"), cam));
    }
    if character {
        let (target_y, half_h, _) = compute_sheet_head_camera_bounds(diag, scene.bounds.max[1]);
        cam.target = [c[0], target_y, c[2]];
        cam.ortho_half_height = half_h;
        for (idx, yaw) in cardinals {
            cam.yaw = yaw;
            cameras.push((format!("head_{idx:02}.png"), cam));
        }
    } else {
        for (idx, yaw, pitch, fov_deg, dist_mul) in [(4, 0.0_f32, 1.42_f32, 24.0_f32, 1.0_f32), (6, 0.65, 0.34, 32.0, 1.0), (7, -2.40, 0.38, 32.0, 1.0), (8, 0.32, 0.28, 28.0, 0.38)] {
            let mut hcam = OrbitCamera { fov_y_rad: fov_deg.to_radians(), yaw, pitch, ..OrbitCamera::fit_bounds(&scene.bounds) };
            hcam.fit_to_bounds(&scene.bounds);
            hcam.distance = (hcam.distance * dist_mul).max(0.12);
            cameras.push((format!("view_{idx:02}.png"), hcam));
        }
    }
    cameras
}

#[test]
fn sheet_uses_fixed_scale_cardinals_and_close_details() {
    use t2a_ir::flagship::interpret_flagship;
    let scene = LoadedGlbScene::default();
    for prompt in ["Anime Vanguard Girl", "GT Hypercar"] {
        let views = sheet_cameras(&scene, &interpret_flagship(prompt));
        assert_eq!(views.len(), 8);
        let character = prompt == "Anime Vanguard Girl";
        for (i, (name, cam)) in views.iter().take(if character { 8 } else { 4 }).enumerate() {
            let prefix = if i < 4 { "view" } else { "head" };
            assert_eq!(*name, format!("{prefix}_{:02}.png", i % 4));
            assert_eq!(cam.projection_matrix(1.).z_axis.w, 0.);
            assert_eq!(cam.ortho_half_height, views[i / 4 * 4].1.ortho_half_height);
            assert!(cam.ortho_half_height > 0.);
        }
        if character {
            assert!(views[4].1.ortho_half_height < views[0].1.ortho_half_height);
        } else {
            let (name, cam) = &views[7];
            assert_eq!(name, "view_08.png");
            let mut fitted = *cam;
            fitted.fit_to_bounds(&scene.bounds);
            assert_eq!(cam.distance, fitted.distance * 0.38);
        }
    }
}
