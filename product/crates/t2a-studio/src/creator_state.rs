use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use t2a_gpu::{LightingPreset, LoadedGlbScene, LoadedMaterial, MeshVertex, PoseMotionParams, ShadingMode};
use t2a_ir::flagship::{build_from_spec, FlagshipSpec};
use t2a_runtime::flagship_pipeline::{measure_loaded_scene_diagnostics, MeasuredTurnaroundDiagnostics};
use t2a_types::CharacterPhysicsIr;
use tokio::sync::oneshot;

use crate::{LeftActivityTab, StudioState};
use crate::turnaround_mcp_pane::Bridge;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GeneratorBackend {
    #[default]
    LocalFlagship,
    Gpt63Astra,
    McpLive,
    ColabG4,
}

pub use t2a_gpu::PreviewPose as CharacterPose;

pub struct McpLogEntry {
    pub action: String,
    pub outcome: String,
}

pub const PARTS: [&str; 8] = [
    "Body", "Hair", "Headwear", "Top", "Outerwear", "Bottom", "Footwear", "Accessory",
];

pub struct CreatorStudioState {
    pub prompt: String,
    pub spec: FlagshipSpec,
    pub generator_backend: GeneratorBackend,
    pub detailed_mode: bool,
    pub pose: CharacterPose,
    pub animate_physics: bool,
    pub anim_phase: f32,
    pub part_visibility: BTreeMap<String, bool>,
    pub zero_blender_default: bool,
    pub export_vrm1: bool,
    pub export_rigged_glb: bool,
    pub export_physics_packs: bool,
    pub turnaround_png_path: Option<PathBuf>,
    pub vrm_verified: Option<bool>,
    pub nedo_penetrations: Option<usize>,
    pub last_export_dir: Option<PathBuf>,
    pub mcp_open: bool,
    pub mcp_enabled: bool,
    pub mcp_port: u16,
    pub mcp_pairing_code: Option<String>,
    pub mcp_control_allowed: bool,
    pub mcp_command_log: Vec<McpLogEntry>,
    pub physics_preview_ir: CharacterPhysicsIr,
    pub(crate) bridge: Bridge,
    pub(crate) category: String,
    pub(crate) source: String,
    pub(crate) preview: Option<oneshot::Receiver<Result<LoadedGlbScene, String>>>,
    pub(crate) pending: Option<Instant>,
    pub(crate) export: Option<oneshot::Receiver<Result<t2a_runtime::FlagshipRunReport, String>>>,
    pub(crate) sheet: Option<oneshot::Receiver<Result<PathBuf, String>>>,
    pub(crate) vrm_valid: bool,
    pub(crate) preview_revision: Option<u64>,
    pub(crate) colors: BTreeMap<String, String>,
    pub(crate) measured_diag: Option<(usize, u64, String, u32, MeasuredTurnaroundDiagnostics)>,
}

impl Default for CreatorStudioState {
    fn default() -> Self {
        Self {
            prompt: "Anime Vanguard Girl".into(),
            spec: FlagshipSpec::default(),
            generator_backend: GeneratorBackend::default(),
            detailed_mode: true,
            pose: CharacterPose::default(),
            animate_physics: false,
            anim_phase: 0.,
            part_visibility: PARTS.map(|name| (name.into(), true)).into(),
            zero_blender_default: true,
            export_vrm1: true,
            export_rigged_glb: true,
            export_physics_packs: true,
            turnaround_png_path: None,
            vrm_verified: None,
            nedo_penetrations: None,
            last_export_dir: None,
            mcp_open: false,
            mcp_enabled: false,
            mcp_port: 4170,
            mcp_pairing_code: None,
            mcp_control_allowed: false,
            mcp_command_log: Vec::new(),
            physics_preview_ir: CharacterPhysicsIr::default_anime_humanoid(),
            bridge: Bridge::default(),
            category: "character".into(),
            source: String::new(),
            preview: None,
            pending: None,
            export: None,
            sheet: None,
            vrm_valid: false,
            preview_revision: None,
            colors: BTreeMap::new(),
            measured_diag: None,
        }
    }
}

pub fn scene_with_canonical_material_names(scene: &LoadedGlbScene) -> LoadedGlbScene {
    let materials = scene.materials.iter().map(|m| LoadedMaterial {
        name: m.name.rsplit('/').next().unwrap_or(&m.name).to_owned(),
        scene_pose: m.scene_pose.clone(),
        ..Default::default()
    }).collect();
    LoadedGlbScene { primitives: scene.primitives.clone(), materials, bounds: scene.bounds }
}

pub fn measure_scene_diagnostics(scene: &LoadedGlbScene, spec: &FlagshipSpec) -> MeasuredTurnaroundDiagnostics {
    measure_loaded_scene_diagnostics(&scene_with_canonical_material_names(scene), spec)
}

impl StudioState {
    pub fn is_creator_source(&self) -> bool {
        !self.creator.source.is_empty() && self.source_code == self.creator.source
            && self.active_file_tab.is_none() && self.extra_files.is_empty()
    }

    pub fn install_preview_scene(&mut self, scene: Arc<LoadedGlbScene>) {
        self.shared_scene = Some(scene);
        self.scene_revision = self.scene_revision.wrapping_add(1).max(1);
        self.creator.preview_revision = Some(self.scene_revision);
        self.creator.measured_diag = None;
    }

    pub fn measured_scene_diagnostics(&mut self) -> Option<MeasuredTurnaroundDiagnostics> {
        let scene = self.shared_scene.as_ref()?;
        let ptr = Arc::as_ptr(scene) as usize;
        let ratio_bits = self.creator.spec.head_ratio.to_bits();
        if let Some((p, rev, ref cat, bits, ref diag)) = self.creator.measured_diag {
            if p == ptr && rev == self.scene_revision && *cat == self.creator.spec.category && bits == ratio_bits {
                return Some(diag.clone());
            }
        }
        let diag = measure_scene_diagnostics(scene, &self.creator.spec);
        self.creator.measured_diag = Some((ptr, self.scene_revision, self.creator.spec.category.clone(), ratio_bits, diag.clone()));
        Some(diag)
    }

    pub fn landmarks_from_diagnostics(&self, diag: Option<&MeasuredTurnaroundDiagnostics>) -> Vec<(String, f32)> {
        if let Some(d) = diag.filter(|d| !d.landmarks.is_empty()) {
            return d.landmarks.iter().map(|l| (l.label.clone(), (l.height_fraction * d.height_cm) as f32)).collect();
        }
        self.landmarks().into_iter().map(|(label, cm)| (label.to_owned(), cm)).collect()
    }

    pub(crate) fn landmarks(&self) -> Vec<(&'static str, f32)> {
        let s = &self.creator.spec;
        if let Some(scene) = self.shared_scene.as_deref() {
            let mut marks = vec![("Crown", scene.bounds.max[1] * 100.)];
            for (label, joint) in [("Eyeline", "LeftEye"), ("Neck", "Neck"), ("Shoulder", "LeftUpperArm"),
                ("Waist", "Spine"), ("Hips", "Hips"), ("Knee", "LeftLowerLeg"), ("Ankle", "LeftFoot")] {
                if let Some(p) = scene.bone_world_positions.get(joint) { marks.push((label, p[1] * 100.)); }
            }
            marks.push(("Sole", scene.bounds.min[1] * 100.));
            return marks;
        }
        let height = s.height * 100.;
        let head = height / s.head_ratio;
        let chin = height - head;
        vec![
            ("Crown", height), ("Eyeline", chin + head * if s.art_style == "realistic" { 0.432 } else { 0.335 }),
            ("Chin", chin), ("Shoulder", chin * 138.8/142.3), ("Waist", chin * 110.8/142.3),
            ("Hips", chin * 95.5/142.3), ("Knee", chin * 56.7/142.3), ("Ankle", chin * 12.3/142.3), ("Sole", 0.),
        ]
    }

    pub(crate) fn can_generate(&self) -> bool {
        (!self.code_dirty || self.is_creator_source()) && !self.is_running_job && self.creator.export.is_none()
    }

    pub(crate) fn character_preview(&self) -> bool {
        self.creator.preview_revision == Some(self.scene_revision)
            && self.creator.spec.category == "character" && self.is_creator_source()
    }
}

pub fn apply_flagship_to_workspace(state: &mut StudioState) -> bool {
    if !state.can_generate() {
        state.status_banner = Some("Save script edits and finish running jobs before generating.".into());
        return false;
    }
    let spec = &state.creator.spec;
    let design = match build_from_spec(spec) {
        Ok(d) => d,
        Err(err) => {
            state.status_banner = Some(format!("Generation failed · {err}"));
            return false;
        }
    };
    let source = if state.creator.detailed_mode { design.model } else { design.concept };
    let file = format!("{}.js", spec.preset);
    let first = !state.is_creator_source();
    state.creator.physics_preview_ir = t2a_runtime::build_character_physics_for_spec(spec);
    state.render_params.lighting_preset = match spec.shading.lighting_mood.as_str() {
        "neon_rim" | "neon" => LightingPreset::Neon,
        "sunset" => LightingPreset::Sunset,
        "night" => LightingPreset::Night,
        "daylight" => LightingPreset::Daylight,
        _ => LightingPreset::Studio,
    };
    state.render_params.shading_mode = match spec.category.as_str() {
        "material" => ShadingMode::PomHexTile,
        "character" if spec.art_style == "anime" => ShadingMode::MToonCel,
        _ => ShadingMode::PbrNeutral,
    };
    state.render_params.outline_width_mm = (spec.shading.outline_width * 1000.).clamp(0., 8.);
    state.render_params.outline_strength = 0.;
    if state.entry_file != file {
        state.creator.preview_revision = None;
    }
    state.creator.category.clone_from(&spec.category);
    state.creator.sheet = None;
    state.creator.turnaround_png_path = None;
    state.creator.vrm_valid = false;
    state.creator.vrm_verified = None;
    state.creator.nedo_penetrations = None;
    state.creator.last_export_dir = None;
    state.creator.measured_diag = None;
    if first {
        state.creator.preview = None;
        state.install_design_source(&file, source);
        state.left_activity = LeftActivityTab::Create;
    } else {
        state.entry_file = file;
        state.source_code = source;
        state.code_dirty = true;
        state.source_file_path = None;
        state.loaded_job = None;
        state.textures.clear();
        state.rebuild_filtered_skeleton();
        state.reanalyze_code();
    }
    state.creator.source.clone_from(&state.source_code);
    state.status_banner = Some(design.summary);
    true
}

impl CreatorStudioState {
    pub(crate) fn motion(&self) -> PoseMotionParams {
        let s = &self.spec;
        let p = &s.physics;
        let width = match s.build.as_str() {
            "broad" => 1.14, "athletic" => 1.055, "slim" => 0.91, _ => 1.,
        };
        PoseMotionParams {
            pose: self.pose, phase: self.anim_phase, hair_stiffness: p.hair_stiffness,
            jiggle: p.jiggle_elasticity, wind: p.wind, hair_drag: p.hair_drag,
            cloth: self.physics_preview_ir.cloth_specs.first().map_or(0.5, |c| 1. - c.fabric.params()[1]),
            height: s.height, shoulder_x_norm: 0.0964 * width * s.proportions.shoulder,
            chin_y_norm: 1. - s.head_ratio.recip(),
        }
    }
}

pub fn compute_live_animated_vertices(
    scene: &LoadedGlbScene, pose: CharacterPose, phase: f32, hair_stiffness: f32, jiggle: f32,
) -> Vec<Vec<MeshVertex>> {
    let motion = PoseMotionParams {
        hair_stiffness, jiggle, hair_drag: 0.2, chin_y_norm: 0.847,
        ..PoseMotionParams::for_preview(pose, phase, scene.bounds.size()[1])
    };
    scene.deform_scene(scene, motion).1
}

#[test]
fn landmarks_follow_the_loaded_joints() {
    let mut state = StudioState::new(None);
    assert_eq!(state.landmarks().len(), 9);
    let mut scene = LoadedGlbScene::default();
    let bones = ["LeftEye", "Neck", "LeftUpperArm", "Spine", "Hips", "LeftLowerLeg", "LeftFoot"];
    for (i, name) in bones.iter().enumerate() {
        scene.bone_world_positions.insert((*name).into(), [0., (7 - i) as f32 * 0.125, 0.]);
    }
    state.shared_scene = Some(scene.into());
    let marks = state.landmarks();
    assert_eq!(&marks[1..8], &[("Eyeline", 87.5), ("Neck", 75.), ("Shoulder", 62.5),
        ("Waist", 50.), ("Hips", 37.5), ("Knee", 25.), ("Ankle", 12.5)]);
}

#[test]
fn crown_measurement_ignores_headwear_and_tracks_replaced_previews() {
    let mut state = StudioState::new(None);
    let mut scene = LoadedGlbScene::default();
    scene.bounds.max[1] = 2.;
    scene.skin_joint_count = 1;
    for (name, top) in [("Face/skin", 1.625), ("Hair/hair", 1.75), ("Headwear/metal", 2.)] {
        let vertices = [[-0.1, 1.5, 0.], [0.1, 1.5, 0.], [0., top, 0.]].map(|position| MeshVertex {
            position, normal: [0., 0., 1.], tangent: [1., 0., 0., 1.], uv: [0.; 2], color: [1.; 4],
        });
        scene.primitives.push(t2a_gpu::LoadedPrimitive {
            vertices: vertices.to_vec(), indices: vec![0, 1, 2], material_index: scene.materials.len(),
        });
        scene.materials.push(LoadedMaterial { name: name.into(), ..Default::default() });
    }
    for (crown, ratio) in [(1.75, 7.), (1.875, 5.)] {
        scene.primitives[1].vertices[2].position[1] = crown;
        state.install_preview_scene(Arc::new(scene.clone()));
        let d = state.measured_scene_diagnostics().unwrap();
        assert_eq!((d.height_cm, d.head_ratio, d.triangle_count), (f64::from(crown) * 100., ratio, 3));
        assert_eq!(state.landmarks_from_diagnostics(Some(&d))[0], ("Crown".into(), crown * 100.));
    }
}
