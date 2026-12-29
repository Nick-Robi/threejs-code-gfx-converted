use std::{path::{Path, PathBuf}, process::Stdio, sync::Arc, time::{Duration, Instant}};

use egui::{Context, ScrollArea, Ui};
use t2a_gpu::{CpuTexture, LoadedGlbScene, LoadedMaterial, LoadedPrimitive, MeshVertex, OrbitCamera};
use t2a_ir::flagship::{build_from_spec, interpret_flagship, FlagshipSpec};
use tokio::{io::AsyncWriteExt, sync::oneshot};

use crate::backend::StudioBackend;
use crate::icons::{draw_icon, IconKind};
use crate::theme::{palette_for, primary_cta_button, secondary_icon_button, section_heading};
use crate::{apply_flagship_to_workspace, GeneratorBackend, LeftActivityTab, RightInspectorTab, StudioState, WorkbenchTab};

const STARTERS: [&str; 6] = [
    "Anime Vanguard Girl", "Shrine Maiden", "Realistic Atelier", "Cyber Shrine", "GT Hypercar", "Mossy Cobblestone 3D",
];
const CATEGORIES: [(&str, &str, IconKind, &[&str]); 5] = [
    ("character", "Character", IconKind::Skeleton, &["Anime Vanguard Girl", "Shrine Maiden", "Realistic Atelier"]),
    ("building", "Building", IconKind::Cube, &["Cyber Shrine", "Japanese Pavilion", "Gothic Sanctuary", "Modern Atelier"]),
    ("vehicle", "Vehicle", IconKind::ResetCam, &["GT Hypercar", "Mecha Strider", "Vintage Fighter"]),
    ("prop", "Prop", IconKind::SceneTree, &["Ornate Lantern", "Katana Rack"]),
    ("material", "3D Material", IconKind::UvGrid, &["Mossy Cobblestone 3D", "Forest Floor", "Cutaway Brick", "Sci-fi Hull", "Anime Plaid"]),
];

pub fn open(state: &mut StudioState) {
    state.show_left_panel = true;
    state.show_right_panel = true;
    state.left_activity = LeftActivityTab::Create;
    state.right_inspector = RightInspectorTab::Customize;
    state.active_tab = WorkbenchTab::Viewport3D;
}

pub fn generate(state: &mut StudioState, backend: &StudioBackend) {
    if !state.can_generate() || state.creator.prompt.trim().is_empty() {
        state.status_banner = Some("Enter a prompt, save script edits and finish active jobs first.".into());
        return;
    }
    state.creator.spec = interpret_flagship(&state.creator.prompt);
    state.creator.colors.clear();
    state.creator.part_visibility.values_mut().for_each(|v| *v = true);
    state.creator.preview_revision = None;
    state.shared_scene = None;
    state.creator.anim_phase = 0.;
    open(state);
    refresh(state, backend, true);
}

pub(crate) fn refresh(state: &mut StudioState, backend: &StudioBackend, reset: bool) {
    let shading = state.render_params.shading_mode;
    if !apply_flagship_to_workspace(state) { return; }
    if !reset {
        state.render_params.shading_mode = shading;
        state.status_banner = None;
    }
    state.creator.preview = None;
    state.creator.pending = Some(Instant::now());
    if reset { launch(state, backend); }
}

fn launch(state: &mut StudioState, backend: &StudioBackend) {
    let c = &mut state.creator;
    c.pending = None;
    let (mut tx, rx) = oneshot::channel();
    c.preview = Some(rx);
    let (spec, detailed) = (c.spec.clone(), c.detailed_mode);
    backend.runtime.spawn(async move {
        tokio::select! {
            _ = tx.closed() => (),
            result = preview_scene(&spec, detailed) => { let _ = tx.send(result.map_err(|e| e.to_string())); }
        }
    });
}

pub fn poll(ctx: &Context, state: &mut StudioState, backend: &StudioBackend) {
    crate::physics_lighting_panel::poll_export(ctx, state);
    if !state.is_creator_source() {
        if state.creator.preview_revision.take().is_some() {
            state.creator.sheet = None;
            state.creator.turnaround_png_path = None;
        }
        state.creator.pending = None;
        state.creator.preview = None;
        return;
    }
    if let Some(time) = state.creator.pending {
        if time.elapsed() >= Duration::from_millis(110) { launch(state, backend); }
        else { ctx.request_repaint_after(Duration::from_millis(40)); }
    }
    let Some(rx) = &mut state.creator.preview else { return };
    let result = match rx.try_recv() {
        Err(oneshot::error::TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(20));
            return;
        }
        Err(_) => Err("Preview worker stopped".into()),
        Ok(r) => r,
    };
    state.creator.preview = None;
    match result {
        Ok(scene) => {
            if state.creator.preview_revision != Some(state.scene_revision) || state.shared_scene.is_none() {
                state.camera = OrbitCamera::fit_bounds(&scene.bounds);
                state.camera.distance *= 0.74;
                if state.creator.spec.category == "character" {
                    state.camera.yaw = 0.10;
                    state.camera.pitch = 0.04;
                }
            }
            state.shared_scene = Some(Arc::new(scene));
            state.scene_revision = state.scene_revision.wrapping_add(1).max(1);
            state.creator.preview_revision = Some(state.scene_revision);
        }
        Err(e) => {
            state.shared_scene = None;
            state.status_banner = Some(format!("Preview failed · {e}. Use Translate & Export for a full bake."));
        }
    }
}

pub(crate) fn heading(ui: &mut Ui, state: &StudioState, icon: IconKind, title: &str) {
    let p = palette_for(state.theme_grade);
    ui.add_space(4.);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(15.), egui::Sense::hover());
        draw_icon(ui.painter(), r, icon, p.accent);
        section_heading(ui, p, title);
    });
}

fn choose(state: &mut StudioState, prompt: &str) {
    state.creator.prompt = prompt.into();
    state.creator.category = interpret_flagship(prompt).category;
}

pub fn show(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    use GeneratorBackend::*;
    let p = palette_for(state.theme_grade);
    ScrollArea::vertical().id_salt("create").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5., 6.);
        heading(ui, state, IconKind::SparkPreset, "Create from a prompt");
        ui.add(egui::TextEdit::multiline(&mut state.creator.prompt)
            .hint_text("A character, place, vehicle or surface…").desired_rows(4).desired_width(f32::INFINITY));
        ui.horizontal_wrapped(|ui| {
            for name in STARTERS {
                if ui.small_button(name).clicked() { choose(state, name); }
            }
        });
        ui.separator();
        heading(ui, state, IconKind::CloudCompute, "Generator");
        ui.horizontal_wrapped(|ui| {
            for (engine, name) in [(LocalFlagship, "Local Presets"), (Gpt63Astra, "GPT-6.3 Astra"),
                (McpLive, "MCP Bridge"), (ColabG4, "Colab Burst")] {
                ui.selectable_value(&mut state.creator.generator_backend, engine, name);
            }
        });
        let allow_detail = !state.is_creator_source() || state.can_generate();
        if ui.add_enabled(allow_detail, egui::Checkbox::new(&mut state.creator.detailed_mode, "Detailed model")).changed() && state.is_creator_source() {
            refresh(state, backend, false);
        }
        let engine = state.creator.generator_backend;
        let action = match engine {
            LocalFlagship => "Generate & Preview", Gpt63Astra => "Open Astra Dialog",
            McpLive => "Open MCP Bridge", ColabG4 => "Configure Colab Batch",
        };
        if !state.can_generate() && state.code_dirty && !state.is_creator_source() {
            ui.colored_label(p.warn, "Save your script before replacing it.");
            if ui.button("Save script…").clicked() { state.save_active_script(false); }
        }
        let enabled = engine != LocalFlagship || state.can_generate() && !state.creator.prompt.trim().is_empty();
        if ui.add_enabled_ui(enabled, |ui| primary_cta_button(ui, p, action)).inner.clicked() {
            match engine {
                LocalFlagship => generate(state, backend),
                Gpt63Astra => astra(state),
                McpLive => state.creator.mcp_open = true,
                ColabG4 => {
                    state.colab_modal.regenerate_preview();
                    state.colab_modal.open = true;
                }
            }
        }
        if state.creator.preview.is_some() || state.creator.pending.is_some() {
            ui.horizontal(|ui| { ui.spinner(); ui.weak("Updating preview…"); });
        }
        if engine == LocalFlagship { ui.weak("Parametric router across 17 curated archetypes"); }
        if engine == ColabG4 { ui.weak("Batch & cloth offload (T4/L4/G4)"); }
        if engine != Gpt63Astra && ui.button("Edit Prompt in Astra Dialog").clicked() { astra(state); }
        ui.separator();
        heading(ui, state, IconKind::Library, "Archetypes");
        ui.horizontal_wrapped(|ui| {
            for (id, name, icon, presets) in CATEGORIES {
                if secondary_icon_button(ui, p, icon, name, state.creator.category == id).clicked() { choose(state, presets[0]); }
            }
        });
        if let Some((_, _, _, presets)) = CATEGORIES.iter().find(|c| c.0 == state.creator.category) {
            ui.horizontal_wrapped(|ui| {
                let w = (ui.available_width() - 6.) / 2.;
                for &name in *presets {
                    let button = egui::Button::new(name).selected(state.creator.prompt == name).wrap();
                    if ui.add_sized([w, 42.], button).clicked() { choose(state, name); }
                }
            });
        }
        ui.separator();
        if secondary_icon_button(ui, p, IconKind::Camera, "8-view turnaround", false).clicked() { state.active_tab = WorkbenchTab::Turnaround; }
        if secondary_icon_button(ui, p, IconKind::Outputs, "Motion, light & export", false).clicked() {
            state.show_right_panel = true;
            state.right_inspector = RightInspectorTab::PhysicsLight;
            if ui.ctx().content_rect().width() < 880. { state.show_left_panel = false; }
        }
    });
}

fn astra(state: &mut StudioState) {
    if !state.has_open_modal() {
        state.design = Some(crate::design::DesignDialog::astra(state.creator.prompt.clone()));
    }
}

const PACK_SCENE: &str = r#"
const scene = createScene(), parts = [], textures = [], data = [], ids = new Map();
function texture(tex) {
  if (!tex?.image?.data) return null;
  if (!ids.has(tex)) {
    ids.set(tex, textures.length);
    textures.push([tex.image.width, tex.image.height]);
    data.push(Buffer.from(tex.image.data.buffer));
  }
  return ids.get(tex);
}
const geometry = [], bounds = new THREE.Box3(), bones = [], skins = new Set();
scene.updateMatrixWorld(true);
scene.traverseVisible(obj => {
  if (obj.isBone) bones.push({name:obj.name, parent:obj.parent?.isBone ? obj.parent.name : null, mat:obj.matrixWorld.elements});
  if (!obj.isMesh) return;
  const g = obj.geometry.clone().applyMatrix4(obj.matrixWorld), m = obj.material;
  const a = g.attributes, count = a.position.count;
  const v = new Float32Array(16 * count), ix = new Uint32Array(g.index.array);
  const back = m.side === THREE.BackSide;
  if (back) for (let i=0; i<ix.length; i+=3) [ix[i],ix[i+1]] = [ix[i+1],ix[i]];
  g.computeBoundingBox();
  bounds.union(g.boundingBox);
  if (!a.tangent) g.computeTangents();
  for (let i=0; i<count; i++) {
    const k = i*16;
    v.set(a.position.array.subarray(i*3,i*3+3), k);
    v.set(a.normal.array.subarray(i*3,i*3+3), k+3);
    v.set(a.tangent.array.subarray(i*4,i*4+4), k+6);
    v.set(a.uv.array.subarray(i*2,i*2+2), k+10);
    v.fill(1,k+12,k+16);
    if (a.color && m.vertexColors) v.set(a.color.array.subarray(i*3,i*3+3), k+12);
  }
  let parent = obj.parent;
  while (parent && !parent.name.startsWith("T2A_Part_")) parent = parent.parent;
  const part = parent?.name.slice(9) || "";
  const skin = obj.isSkinnedMesh && obj.skeleton?.bones && a.skinIndex && a.skinWeight ? obj.skeleton : null;
  parts.push({bones:skin?.bones.map(b => b.name), name:part+"/"+obj.name+"/"+m.name, count, indices:ix.length, color:[...m.color.toArray(),1],
    mtoon:m.userData?.vrmMtoon || null, metal:m.metalness||0, rough:m.roughness??1, glow:m.emissive?.toArray()||[0,0,0],
    map:texture(m.map), normal:texture(m.normalMap), orm:texture(m.roughnessMap), unlit:!!m.isMeshBasicMaterial});
  geometry.push(Buffer.from(v.buffer),Buffer.from(ix.buffer));
  if (skin) {
    skins.add(skin);
    const joints = new Uint16Array(count*4), weights = new Float32Array(count*4);
    for (let i=0; i<count; i++) for (let j=0; j<4; j++) {
      joints[4*i+j] = a.skinIndex.getComponent(i,j);
      weights[4*i+j] = a.skinWeight.getComponent(i,j);
    }
    geometry.push(Buffer.from(joints.buffer),Buffer.from(weights.buffer));
  }
});
const joints = new Set([...skins].flatMap(skin => skin.bones)).size;
const header = {parts,textures,bones,joints,bounds:{min:bounds.min.toArray(),max:bounds.max.toArray()}};
process.stdout.write(Buffer.concat([Buffer.from(JSON.stringify(header)+"\n"),...data,...geometry]));
"#;

#[derive(serde::Deserialize)]
struct Header {
    bones: Vec<Bone>, joints: usize,
    parts: Vec<Part>, textures: Vec<[u32; 2]>, bounds: t2a_types::Box3Bounds,
}

#[derive(serde::Deserialize)]
struct Bone { name: String, parent: Option<String>, mat: [f32; 16] }

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mtoon {
    shade_color_factor: [f32; 3], shading_toony_factor: f32, shading_shift_factor: f32,
    outline_color_factor: [f32; 3], outline_width_factor: f32,
}

#[derive(serde::Deserialize)]
struct Part {
    mtoon: Option<Mtoon>, bones: Option<Vec<String>>,
    name: String, count: usize, indices: usize, color: [f32; 4],
    metal: f32, rough: f32, glow: [f32; 3], unlit: bool,
    map: Option<usize>, normal: Option<usize>, orm: Option<usize>,
}

fn unpack<T: bytemuck::Pod>(data: &mut &[u8], count: usize) -> anyhow::Result<Vec<T>> {
    let size = std::mem::size_of::<T>();
    let (bytes, rest) = data.split_at_checked(count.saturating_mul(size)).ok_or_else(|| anyhow::anyhow!("Incomplete mesh data"))?;
    *data = rest;
    Ok(bytes.chunks_exact(size).map(bytemuck::pod_read_unaligned).collect())
}

pub(crate) fn preview_modules(start: &Path) -> Option<PathBuf> {
    start.ancestors().take(4)
        .flat_map(|dir| [dir.join("product/sandbox-js"), dir.join("sandbox-js"), dir.to_owned()])
        .find(|dir| dir.join("node_modules/three/package.json").is_file())
}

fn preview_directory() -> anyhow::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("T2A_SANDBOX_JS_DIR") {
        let dir = PathBuf::from(dir);
        anyhow::ensure!(dir.is_dir(), "Invalid T2A_SANDBOX_JS_DIR: {}", dir.display());
        return Ok(dir);
    }
    std::env::current_exe().ok().and_then(|exe| preview_modules(exe.parent()?))
        .or_else(|| preview_modules(Path::new(env!("CARGO_MANIFEST_DIR"))))
        .ok_or_else(|| anyhow::anyhow!("Cannot find the Three.js preview modules. Set T2A_SANDBOX_JS_DIR to the installed sandbox-js directory."))
}

pub async fn preview_scene(spec: &FlagshipSpec, detailed: bool) -> anyhow::Result<LoadedGlbScene> {
    let design = build_from_spec(spec).map_err(anyhow::Error::msg)?;
    let mut script = if detailed { design.model } else { design.concept };
    script.push_str(PACK_SCENE);
    let mut cmd = tokio::process::Command::new("node");
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let mut child = cmd.args(["--input-type=module", "-"])
        .current_dir(preview_directory()?)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).spawn()?;
    child.stdin.take().unwrap().write_all(script.as_bytes()).await?;
    let out = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output()).await??;
    anyhow::ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let i = out.stdout.iter().position(|&b| b == b'\n').ok_or_else(|| anyhow::anyhow!("Missing mesh header"))?;
    let head: Header = serde_json::from_slice(&out.stdout[..i])?;
    anyhow::ensure!(head.bounds.is_finite() && !head.parts.is_empty(), "Empty geometry");
    let mut data = &out.stdout[i+1..];
    let mut textures = Vec::new();
    for [width,height] in head.textures {
        textures.push(CpuTexture { width, height, rgba8: unpack(&mut data, width as usize * height as usize * 4)? });
    }
    let tex = |id: Option<usize>| id.and_then(|i| textures.get(i)).cloned();
    let mut scene = LoadedGlbScene { bounds: head.bounds, primitives: vec![], materials: vec![] };
    // WHY(invariant): Match the GLB ground pivot from `compute_pivot_normalization` for meshes and joints alike.
    let mut pivot = glam::Vec3::from(scene.bounds.center());
    pivot.y = scene.bounds.min[1];
    let align = |p: [f32; 3]| (glam::Vec3::from(p) - pivot).to_array();
    scene.bounds.min = align(scene.bounds.min);
    scene.bounds.max = align(scene.bounds.max);
    let mut pose = t2a_gpu::ScenePose { skin_joint_count: head.joints, ..Default::default() };
    let mut material_ids = std::collections::HashMap::new();
    for part in head.parts {
        let mut key = part.name.split('/').next().unwrap_or_default().to_owned();
        if key == "Bottom" && spec.wardrobe.bottom.ends_with("skirt") { key.push_str("/Skirt"); }
        key.push('/');
        key.push_str(part.name.rsplit('/').next().unwrap_or_default());
        let id = *material_ids.entry(key.clone()).or_insert(scene.materials.len());
        let mut vertices = unpack::<MeshVertex>(&mut data, part.count)?;
        for v in &mut vertices { v.position = align(v.position); }
        let indices = unpack(&mut data, part.indices)?;
        if let Some(joint_names) = part.bones {
            pose.primitive_skins.insert(scene.primitives.len(), t2a_gpu::PrimitiveSkin {
                joint_names, joints: unpack(&mut data, part.count)?, weights: unpack(&mut data, part.count)?,
            });
        }
        scene.primitives.push(LoadedPrimitive { vertices, indices, material_index: id });
        if id != scene.materials.len() { continue; }
        let mut material = LoadedMaterial {
            name: key, base_color_factor: part.color, roughness_factor: part.rough, metallic_factor: part.metal,
            emissive_factor: part.glow, unlit: part.unlit, base_color_tex: tex(part.map),
            normal_tex: tex(part.normal), orm_tex: tex(part.orm), ..Default::default()
        };
        if let Some(m) = part.mtoon {
            material.shade_color = Some(m.shade_color_factor);
            material.shading_toony = m.shading_toony_factor;
            material.shading_shift = m.shading_shift_factor;
            material.outline_width_m = m.outline_width_factor;
            material.outline_color = m.outline_color_factor;
        }
        scene.materials.push(material);
    }
    for bone in head.bones {
        let world = glam::Mat4::from_cols_array(&bone.mat);
        let position = align(world.w_axis.truncate().to_array());
        if let Some(parent) = bone.parent {
            let start = *pose.bone_world_positions.get(&parent)
                .ok_or_else(|| anyhow::anyhow!("Missing parent joint {parent}"))?;
            pose.bone_edges.push((start, position));
            pose.joint_hierarchy.push((parent, bone.name.clone()));
        }
        pose.bone_world_bases.insert(bone.name.clone(), glam::Mat3::from_mat4(world));
        pose.bone_world_positions.insert(bone.name, position);
    }
    scene.materials[0].scene_pose = Some(Arc::new(pose));
    Ok(scene)
}
