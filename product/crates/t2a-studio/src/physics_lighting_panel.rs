use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::{Context, Ui};
use t2a_gpu::{GpuContext, LightingPreset, LoadedGlbScene, OrbitCamera, ViewportRenderer, ViewportRenderParams};
use t2a_runtime::{run_flagship_pipeline, FlagshipRunRequest};
use t2a_types::EngineTarget;
use tokio::sync::oneshot;

use crate::backend::StudioBackend;
use crate::creator_pane::{heading, refresh};
use crate::icons::IconKind;
use crate::theme::{palette_for, primary_cta_button, secondary_icon_button};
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
    let Some(manager) = &backend.manager else {
        state.status_banner = Some("Export failed · studio artifact folder unavailable".into());
        return;
    };
    let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = manager.artifact_store().root_dir().join(format!("{}-{id}", state.creator.spec.preset));
    let request = export_request(state, dir);
    let (tx, rx) = oneshot::channel();
    state.creator.export = Some(rx);
    state.status_banner = Some("Translating and exporting…".into());
    backend.runtime.spawn(async move {
        let _ = tx.send(run_flagship_pipeline(request).await.map_err(|e| e.to_string()));
    });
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
                state.creator.vrm_valid = report.vrm_valid.unwrap_or(false);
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
    if state.creator.export.is_some() {
        ui.horizontal(|ui| { ui.spinner(); ui.label("Exporting…"); });
    } else if ui.add_enabled_ui(state.can_generate(), |ui| primary_cta_button(ui, p, "Translate & Export")).inner.clicked() {
        start_export(state, backend);
    }
}

pub fn show(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let before = state.creator.spec.clone();
    let creator = state.is_creator_source();
    ui.spacing_mut().item_spacing = egui::vec2(5., 5.);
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
        if creator && before.category == "character" {
            let s = &mut state.creator.spec.shading;
            slide(ui, "Face normals", &mut s.anime_face_normals, 0.0..=1.);
            let mut mm = s.outline_width * 1000.;
            slide(ui, "Outline · mm", &mut mm, 0.0..=8.);
            if mm != s.outline_width * 1000. { s.outline_width = mm / 1000.; }
        } else {
            slide(ui, "Outline", &mut state.render_params.outline_strength, 0.0..=2.);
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
    let Some(scene) = state.shared_scene.clone().filter(|_| state.creator.preview.is_none() && state.creator.pending.is_none()) else {
        state.status_banner = Some("Wait for the scene preview before rendering views.".into());
        return;
    };
    let Some(manager) = &backend.manager else {
        state.status_banner = Some("Turnaround failed · studio artifact folder unavailable".into());
        return;
    };
    let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = manager.artifact_store().root_dir().join(format!("views-{id}/turnaround_sheet.png"));
    let (tx, rx) = oneshot::channel();
    state.creator.sheet = Some(rx);
    let spec = state.creator.spec.clone();
    let params = state.effective_render_params();
    backend.runtime.spawn_blocking(move || {
        let result = render_sheet(&scene, &spec, params, &path).map(|_| path).map_err(|e| e.to_string());
        let _ = tx.send(result);
    });
}

pub fn render_sheet(
    scene: &LoadedGlbScene,
    spec: &t2a_ir::flagship::FlagshipSpec,
    mut params: ViewportRenderParams,
    path: &Path,
) -> anyhow::Result<()> {
    use image::{imageops, Rgba, RgbaImage};
    spec.validate().map_err(anyhow::Error::msg)?;
    let gpu = GpuContext::new_headless()?;
    let mut renderer = ViewportRenderer::new(gpu.device.clone(), gpu.queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    renderer.load_scene(scene);
    let character = spec.category == "character";
    let mut camera = OrbitCamera::fit_bounds(&scene.bounds);
    camera.pitch = 0.;
    camera.fov_y_rad = 0.05;
    params.show_grid = false;
    params.clear_color = [0.065, 0.085, 0.12, 1.];
    let mut plate = RgbaImage::from_pixel(4 * 452 + 8, 2 * 452 + 8, Rgba([45, 54, 68, 255]));
    let size = scene.bounds.size();
    let full = if character { spec.height * 1.15 } else { glam::Vec3::from(size).length() * 1.04 };
    for view in 0..8 {
        let head = character && view < 4;
        let span = if head { spec.height / spec.head_ratio * 1.65 } else { full };
        camera.target = scene.bounds.center();
        if character {
            camera.target = [0., if head { spec.height * (1. - 0.5 / spec.head_ratio) } else { spec.height * 0.51 }, 0.];
        }
        camera.yaw = if character { (view % 4) as f32 * std::f32::consts::FRAC_PI_2 }
            else { view as f32 * std::f32::consts::FRAC_PI_4 };
        camera.distance = span / (2. * (camera.fov_y_rad / 2.).tan());
        camera.near = (camera.distance - span * 2.).max(0.001);
        camera.far = camera.distance + span * 2.;
        let pixels = renderer.render_offscreen_rgba8(&gpu, 888, 888, &camera, &params)?;
        let image = RgbaImage::from_raw(888, 888, pixels).ok_or_else(|| anyhow::anyhow!("Invalid render dimensions"))?;
        let mut tile = imageops::resize(&image, 444, 444, imageops::FilterType::Triangle);
        if character && !head {
            for (_, cm) in crate::turnaround_mcp_pane::landmarks(spec) {
                let y = ((0.5 + (camera.target[1] - cm / 100.) / span) * 444.).round() as u32;
                for x in 0..444 {
                    if !(14..=429).contains(&x) || x % 9 < 4 && tile.get_pixel(x,y)[0] == 17 {
                        tile.put_pixel(x, y, Rgba([68, 90, 115, 255]));
                    }
                }
            }
        }
        imageops::replace(&mut plate, &tile, 8 + (view % 4) * 452, 8 + (view / 4) * 452);
    }
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    plate.save(path)?;
    Ok(())
}
