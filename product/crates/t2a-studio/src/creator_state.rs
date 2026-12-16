use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;
use t2a_gpu::{LightingPreset, LoadedGlbScene, MeshVertex, ShadingMode};
use t2a_ir::flagship::{build_from_spec, FlagshipSpec};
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharacterPose {
    TPose,
    #[default]
    APose,
    Idle,
    Stride,
    ShakeTest,
}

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
        }
    }
}

impl StudioState {
    pub fn is_creator_source(&self) -> bool {
        !self.creator.source.is_empty() && self.source_code == self.creator.source
            && self.active_file_tab.is_none() && self.extra_files.is_empty()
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Motion {
    pub pose: CharacterPose,
    pub phase: f32,
    pub stiffness: f32,
    pub jiggle: f32,
    pub wind: [f32; 3],
    pub drag: f32,
    pub cloth: f32,
    pub height: f32,
    pub shoulder: f32,
    pub chin: f32,
}

impl CreatorStudioState {
    pub(crate) fn motion(&self) -> Motion {
        let s = &self.spec;
        let p = &s.physics;
        let width = match s.build.as_str() {
            "broad" => 1.14, "athletic" => 1.055, "slim" => 0.91, _ => 1.,
        };
        Motion {
            pose: self.pose, phase: self.anim_phase, stiffness: p.hair_stiffness,
            jiggle: p.jiggle_elasticity, wind: p.wind, drag: p.hair_drag,
            cloth: self.physics_preview_ir.cloth_specs.first().map_or(0.5, |c| 1. - c.fabric.params()[1]),
            height: s.height, shoulder: 0.0964 * width * s.proportions.shoulder,
            chin: 1. - s.head_ratio.recip(),
        }
    }
}

pub fn compute_live_animated_vertices(
    scene: &LoadedGlbScene, pose: CharacterPose, phase: f32, hair_stiffness: f32, jiggle: f32,
) -> Vec<Vec<MeshVertex>> {
    let motion = Motion {
        pose, phase, stiffness: hair_stiffness, jiggle, wind: [0.; 3], drag: 0.2, cloth: 0.5,
        height: scene.bounds.size()[1].max(0.01), shoulder: 0.0964, chin: 0.847,
    };
    deform(scene, motion)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(crate) fn deform(scene: &LoadedGlbScene, m: Motion) -> Vec<Vec<MeshVertex>> {
    use CharacterPose::*;
    let t = if m.phase.is_finite() { m.phase % std::f32::consts::TAU } else { 0. };
    let h = m.height;
    let wave = t.sin();
    let shake = if m.pose == ShakeTest { (t * 3.).sin() } else { 0. };
    let stride = if m.pose == Stride { wave } else { 0. };
    let dip = match m.pose {
        Idle => 0.005 * wave, Stride => 0.012 * stride.abs(), ShakeTest => 0.02 * shake, _ => 0.,
    };
    let angle: f32 = match m.pose {
        TPose => 0., APose => 0.80, Idle => 1.33 + 0.035 * wave, Stride => 1.31, ShakeTest => 0.94 + 0.13 * shake,
    };
    let (sin, cos) = angle.sin_cos();
    let (leg_sin, leg_cos) = (0.43 * stride).sin_cos();
    let sway = (t - m.drag).sin() * 0.018 - shake * 0.05;
    let softness = (1. - m.stiffness).clamp(0., 1.) * (1. - 0.65 * m.drag);
    let bounce = (t * 2. - 0.6).sin() * 0.009 - shake * 0.021;
    let shoulder_y = m.chin * 1365. / 1423.;
    scene.primitives.iter().map(|prim| {
        let name = scene.materials.get(prim.material_index).map_or("", |mat| mat.name.as_str());
        let hair = name.contains("Hair") || name.contains("hair");
        let skirt = name.contains("Skirt") || name.contains("skirt") || name.contains("Pleat");
        let arm = !hair && !name.contains("Accessory") && !name.contains("Headwear") && !name.starts_with("Face/");
        let mut vertices = prim.vertices.clone();
        for v in &mut vertices {
            let [x, y, z] = v.position.map(|a| a / h);
            let s = x.signum();
            let mut p = [x, y, z];
            let torso = smooth((y - 0.2) * 2.);
            p[0] += shake * 0.033 * torso;
            p[1] += dip * torso;
            if arm && x.abs() > m.shoulder && (y - shoulder_y).abs() < 0.088 {
                let weight = smooth((x.abs() - m.shoulder) * 22.);
                let dx = x.abs() - m.shoulder;
                let dy = y - shoulder_y;
                p[0] += s * weight * ((cos - 1.) * dx + sin * dy);
                p[1] += weight * (-sin * dx + (cos - 1.) * dy);
                p[2] -= s * dx * stride * 0.43;
                let [a, b, c] = v.normal;
                v.normal = [cos * a + s * sin * b, cos * b - s * sin * a, c];
            } else if hair {
                let w = smooth((1.0 - y) * 6.0) * softness;
                p[0] += (sway + 0.009 * m.wind[0]) * w;
                p[2] += (sway * 0.6 + 0.009 * m.wind[2]) * w;
            } else if skirt {
                let w = smooth((0.61 - y) * 6.) * m.cloth;
                p[0] += (sway + 0.008 * m.wind[0]) * w;
                p[2] += (bounce + 0.012 * m.wind[2] + stride * x * 0.48) * w;
            } else if y < 0.56 && stride != 0. {
                let dy = y - 0.56;
                p[1] += (leg_cos - 1.) * dy + s * leg_sin * z;
                p[2] += (leg_cos - 1.) * z - s * leg_sin * dy;
            } else if z > 0. && x.abs() < m.shoulder {
                let w = smooth(1. - (y - 0.748).abs() * 14.) * m.jiggle.clamp(0., 1.);
                p[1] += w * bounce;
                p[2] += w * bounce * 0.4;
            }
            let displaced = p.map(|a| a * h);
            if displaced.iter().all(|a| a.is_finite()) {
                v.position = displaced;
            }
        }
        vertices
    }).collect()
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
