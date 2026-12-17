use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, time::Instant};
use serde::{Deserialize, Serialize};
use t2a_export::{discover_blender, physics_scripts::{render_physics_script_bundle, write_physics_script_bundle}, vrm_writer::{embed_t2a_physics_glb, validate_vrm1_glb, write_vrm1_glb, VrmMetadata, VrmValidationReport}};
use t2a_geom::nedo_solver::{BodyCollider, NedoClothSolver};
use t2a_gpu::{load_glb_bytes, render_glb_offscreen_png, GpuContext, LightingPreset, OrbitCamera, ShadingMode, ViewportRenderParams};
use t2a_ir::flagship::{build_from_spec, FlagshipSpec};
use t2a_qa::{render_flip_magma, turnaround::{compose_turnaround_from_14_views, write_turnaround_sheet_png, AnatomicalLandmark, PaletteSwatch, TurnaroundMetadata, TurnaroundSheetConfig, TurnaroundViews}};
pub use crate::flagship_glb_qa::{measure_loaded_scene_diagnostics, measure_glb_diagnostics, MeasuredTurnaroundDiagnostics};
use t2a_types::{CharacterPhysicsIr, ColliderShapeKind, ConversionOptions, EngineTarget, JiggleZoneSpec, LightingMoodSpec, NedoClothSpec, NedoFabricPreset, ParityCameraViewKind, PhysicsCollider, SpringBoneChain, SpringChainKind, SpringJointSpec, SsaaFactor, T2aError, T2aResult, TextureResolution, TinyNedoWebGpuPayload, TurnaroundSpec, VrmMtoonProfile, WardrobeSlotEntry, WardrobeZoneManifest, SCHEMA_VERSION};
use crate::flagship_glb_qa::{extract_glb_diagnostics, extract_glb_garment, simulate_nedo_on_garment, ConversionStage, package_run, GlbTurnaroundDiagnostics};
use crate::pipeline::{run_conversion_pipeline, PipelineRunRequest};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagshipRunRequest {
    pub spec: FlagshipSpec, pub detailed: bool, pub out_dir: PathBuf,
    pub resolution: TextureResolution, pub ssaa: SsaaFactor, pub targets: Vec<EngineTarget>,
    pub export_vrm: bool, pub export_physics_packs: bool, pub export_rigged_glb: bool,
    pub run_nedo_drape: bool, pub render_turnaround: bool, pub enable_blender: bool,
    pub run_parity_qa: bool, pub bake_ao: bool, pub capture_res: u32,
}
impl Default for FlagshipRunRequest {
    fn default() -> Self {
        Self {
            spec: FlagshipSpec::default(), detailed: true, out_dir: PathBuf::from("out/flagship"),
            resolution: TextureResolution::Res1024, ssaa: SsaaFactor::X1,
            targets: vec![EngineTarget::CanonicalGlb, EngineTarget::Web, EngineTarget::Unity, EngineTarget::Godot, EngineTarget::Ue5, EngineTarget::Roblox],
            export_vrm: true, export_physics_packs: true, export_rigged_glb: true, run_nedo_drape: true,
            render_turnaround: true, enable_blender: false, run_parity_qa: false, bake_ao: false, capture_res: 512,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NedoDrapeOutcome {
    pub fabric: NedoFabricPreset, pub steps: u32, pub particle_count: u32, pub welded_seams: usize,
    pub penetrations: usize, pub max_penetration_m: f32, pub mean_stretch_error: f32, pub max_velocity: f32,
    #[serde(default)] pub body_triangle_intersections: usize, #[serde(default)] pub inter_layer_intersections: usize,
    #[serde(default)] pub mean_relative_edge_stretch: f32, #[serde(default)] pub max_relative_edge_stretch: f32,
    pub all_finite: bool, pub duration_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub report_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub payload_path: Option<PathBuf>,
    pub payload: TinyNedoWebGpuPayload,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnaroundComposeRequest {
    pub views_dir: PathBuf, pub output_png: PathBuf, pub title: String, pub height_cm: f64, pub head_ratio: f64,
    pub triangle_count: u32, pub bone_count: u32, #[serde(default)] pub palette: Vec<(String, String)>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnaroundComposeResult {
    pub output_png: PathBuf, pub width: u32, pub height: u32, pub views_loaded: usize, pub height_cm: f64, pub head_ratio: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagshipRunReport {
    pub category: String, pub preset: String, pub art_style: String, pub detailed: bool, pub used_blender: bool,
    pub out_dir: PathBuf, pub spec_path: PathBuf, pub concept_path: PathBuf, pub model_path: PathBuf, pub canonical_glb_path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub rigged_glb_path: Option<PathBuf>,
    pub engine_bundle_paths: BTreeMap<EngineTarget, PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub vrm_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub vrm_valid: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub vrm_report: Option<VrmValidationReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub nedo_penetrations: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub nedo_payload_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub nedo_report_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub physics_pack_files: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub turnaround_sheet_path: Option<PathBuf>,
    pub triangle_count: u32, pub material_count: usize, pub bone_count: usize, pub summary: String, pub duration_ms: f64,
}

pub fn parse_cloth_preset(raw: &str) -> NedoFabricPreset {
    match raw.trim().to_ascii_lowercase().as_str() { "tailored" => NedoFabricPreset::Tailored, "silk" => NedoFabricPreset::Silk, "cotton" => NedoFabricPreset::Cotton, "denim" => NedoFabricPreset::Denim, "leather" => NedoFabricPreset::Leather, _ => NedoFabricPreset::Pleated }
}
fn hex_to_rgb_u8(hex: &str) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 { [128, 128, 128] } else { [0, 2, 4].map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(128)) }
}
fn hex_to_linear_f32(hex: &str, scale: f32) -> [f32; 3] { hex_to_rgb_u8(hex).map(|c| (c as f32 / 255.0) * scale) }
fn build_chain(prefix: &str, n: usize, kind: SpringChainKind, grp: &str, [st, dr, gr, r, w]: [f32; 5]) -> SpringBoneChain {
    let joints = (0..n).map(|i| SpringJointSpec {
        bone_name: format!("{prefix}_{i}"), stiffness: (st * (1.0 - (i as f32) * 0.08)).max(0.1),
        drag: (dr + (i as f32) * 0.02).clamp(0.05, 0.95), gravity_power: gr + (i as f32) * 0.04, gravity_dir: [0.0, -1.0, 0.0], hit_radius: r,
    }).collect();
    SpringBoneChain { name: prefix.into(), kind, joints, collider_groups: vec![grp.into()], wind_scale: w }
}
fn lighting_mood_from_name(name: &str) -> LightingMoodSpec {
    match name {
        "sunset" => LightingMoodSpec::sunset(), "neon_rim" => LightingMoodSpec::neon_rim(),
        "daylight" => LightingMoodSpec { name: "daylight".into(), key_dir: [0.42, 0.85, 0.31], key_color: [1.0, 0.99, 0.92], key_intensity: 2.9, fill_color: [0.64, 0.83, 1.0], fill_intensity: 1.05, rim_color: [0.95, 0.98, 1.0], rim_intensity: 1.2, ambient_color: [0.38, 0.44, 0.54], exposure: 1.05 },
        "night" => LightingMoodSpec { name: "night".into(), key_dir: [-0.35, 0.72, 0.60], key_color: [0.55, 0.72, 1.0], key_intensity: 1.35, fill_color: [0.24, 0.32, 0.56], fill_intensity: 0.65, rim_color: [0.60, 0.78, 1.0], rim_intensity: 1.7, ambient_color: [0.10, 0.14, 0.24], exposure: 0.95 },
        _ => LightingMoodSpec::studio(),
    }
}
pub fn build_character_physics_for_spec(spec: &FlagshipSpec) -> CharacterPhysicsIr {
    let (s, hip, hs, hd) = ((spec.height / 1.68).clamp(0.8, 1.35), spec.proportions.hip, spec.physics.hair_stiffness, spec.physics.hair_drag);
    let mut springs = vec![
        build_chain("Hair_Bangs", 3, SpringChainKind::Hair, "head", [hs, hd, 0.22, 0.016 * s, 0.85]),
        build_chain("Hair_Back", 4, SpringChainKind::Hair, "head", [hs * 0.92, hd, 0.28, 0.022 * s, 1.0]),
        build_chain("Hair_Side_L", 3, SpringChainKind::Hair, "head", [hs * 0.96, hd, 0.24, 0.018 * s, 0.9]),
        build_chain("Hair_Side_R", 3, SpringChainKind::Hair, "head", [hs * 0.96, hd, 0.24, 0.018 * s, 0.9]),
    ];
    if matches!(spec.wardrobe.hair_style.as_str(), "twin_tails" | "high_ponytail") { for t in ["L", "R"] { springs.push(build_chain(&format!("Hair_Tail_{t}"), 5, SpringChainKind::Hair, "head", [hs * 0.85, hd, 0.34, 0.024 * s, 1.15])); } }
    for t in ["F", "B", "L", "R"] { springs.push(build_chain(&format!("Skirt_{t}"), 3, SpringChainKind::Cloth, "lower_body", [0.58, 0.32, 0.42, 0.028 * s, 1.1])); }
    if spec.wardrobe.outerwear != "none" { for t in ["L", "R"] { springs.push(build_chain(&format!("CoatTail_{t}"), 4, SpringChainKind::Cloth, "torso", [0.54, 0.30, 0.38, 0.028 * s, 1.05])); } }
    let colliders: Vec<PhysicsCollider> = [
        ("Col_Head", "Head", ColliderShapeKind::Sphere, [0.0, 0.09 * s, 0.0], [0.0; 3], 0.10 * s),
        ("Col_Chest", "Chest", ColliderShapeKind::Capsule, [0.0; 3], [0.0, 0.18 * s, 0.0], 0.11 * s * spec.proportions.chest),
        ("Col_Hips", "Hips", ColliderShapeKind::Capsule, [0.0, -0.02 * s, 0.0], [0.0, 0.11 * s, 0.0], 0.12 * s * hip),
        ("Col_LeftThigh", "LeftUpperLeg", ColliderShapeKind::Capsule, [0.0; 3], [0.0, -0.35 * s, 0.0], 0.072 * s * hip),
        ("Col_RightThigh", "RightUpperLeg", ColliderShapeKind::Capsule, [0.0; 3], [0.0, -0.35 * s, 0.0], 0.072 * s * hip),
        ("Col_LeftArm", "LeftUpperArm", ColliderShapeKind::Capsule, [0.0; 3], [0.25 * s, 0.0, 0.0], 0.044 * s),
        ("Col_RightArm", "RightUpperArm", ColliderShapeKind::Capsule, [0.0; 3], [-0.25 * s, 0.0, 0.0], 0.044 * s),
    ].into_iter().map(|(n, b, sh, o, t, r)| PhysicsCollider { name: n.into(), bone_name: b.into(), shape: sh, offset: o, tail: t, radius: r }).collect();
    let collider_groups = BTreeMap::from([("head".into(), vec!["Col_Head".into(), "Col_Chest".into()]), ("lower_body".into(), vec!["Col_Hips".into(), "Col_LeftThigh".into(), "Col_RightThigh".into()]), ("torso".into(), vec!["Col_Chest".into(), "Col_Hips".into(), "Col_LeftArm".into(), "Col_RightArm".into()])]);
    let jstiff = 1.1 + (1.0 - spec.physics.jiggle_elasticity.clamp(0.01, 1.0)) * 0.8;
    let jiggle_zones = [("bust_left", "Bust_L", 0.012), ("bust_right", "Bust_R", 0.012), ("glute_left", "Glute_L", 0.010), ("glute_right", "Glute_R", 0.010), ("thigh_left", "ThighSoft_L", 0.009), ("thigh_right", "ThighSoft_R", 0.009)]
        .into_iter().map(|(n, b, l)| JiggleZoneSpec { name: n.into(), bone_name: b.into(), stiffness: jstiff, damping: 0.48, squash_limit: l * s, gravity_scale: 0.14 }).collect();
    let (anime, toony) = (spec.art_style == "anime", if spec.art_style == "anime" { 0.90 } else if spec.art_style == "stylized" { 0.65 } else { 0.25 });
    let (outline_rgb, ow) = (hex_to_linear_f32(&spec.palette.outline, 1.0), if anime { spec.shading.outline_width } else { 0.0 });
    let mtoon = |mat: &str, hex: &str, rim_hex: &str, shift: f32| VrmMtoonProfile { material_name: mat.into(), shade_color: hex_to_linear_f32(hex, 0.68), shading_toony: toony, shading_shift: shift, outline_width: ow, outline_color: outline_rgb, rim_color: hex_to_linear_f32(rim_hex, 0.9), rim_power: if anime { 4.2 } else { 6.0 } };
    let mtoon_profiles = vec![mtoon(&format!("skin{}", spec.palette.skin), &spec.palette.skin, "#fff2eb", -0.05), mtoon("hair#ffffff", &spec.palette.hair, &spec.palette.hair, -0.08), mtoon(&format!("fabric{}", spec.palette.primary), &spec.palette.primary, &spec.palette.secondary, -0.10), mtoon("*", &spec.palette.primary, &spec.palette.secondary, -0.08)];
    let slot = |s: &str, m: &str, mat: &str, l: u8, r: bool, b: &str, h: &[&str]| WardrobeSlotEntry { slot: s.into(), mesh_name: m.into(), material_name: mat.into(), layer_order: l, removable: r, attached_bone: b.into(), hide_body_regions: h.iter().map(|x| (*x).into()).collect() };
    let mut zones = vec![slot("body", "T2A_Part_Body", &format!("skin{}", spec.palette.skin), 0, false, "Hips", &[]), slot("hair_style", "T2A_Part_Hair", "hair#ffffff", 1, true, "Head", &[]), slot("top", "T2A_Part_Top", &spec.wardrobe.top, 1, true, "UpperChest", &["torso_upper"]), slot("bottom", "T2A_Part_Bottom", &spec.wardrobe.bottom, 2, true, "Hips", &["pelvis"]), slot("footwear", "T2A_Part_Footwear", &spec.wardrobe.footwear, 1, true, "LeftFoot", &["feet"])];
    if spec.wardrobe.headwear != "none" { zones.push(slot("headwear", "T2A_Part_Headwear", &spec.wardrobe.headwear, 2, true, "Head", &[])); }
    if spec.wardrobe.outerwear != "none" { zones.push(slot("outerwear", "T2A_Part_Outerwear", &spec.wardrobe.outerwear, 3, true, "UpperChest", &["upper_arms"])); }
    if spec.wardrobe.accessory != "none" {
        let bone = match spec.wardrobe.accessory.as_str() { "thigh_pouch" => "LeftUpperLeg", "choker_belt" => "Neck", _ => "Chest" };
        zones.push(slot("accessory", "T2A_Part_Accessory", &spec.wardrobe.accessory, 3, true, bone, &[]));
    }
    CharacterPhysicsIr {
        schema_version: SCHEMA_VERSION.into(), wind: spec.physics.wind, springs, colliders, collider_groups,
        cloth_specs: vec![NedoClothSpec { mesh_name: spec.wardrobe.bottom.clone(), fabric: parse_cloth_preset(&spec.physics.cloth_preset), pins: Vec::new(), seams: Vec::new(), pleat_edges: Vec::new(), layer_order: 2, clearance_m: 0.004, iterations: 8 }],
        jiggle_zones, mtoon_profiles, wardrobe: WardrobeZoneManifest { zones }, lighting_mood: lighting_mood_from_name(&spec.shading.lighting_mood), turnaround: TurnaroundSpec::default(),
    }
}
pub fn simulate_nedo_cloth(spec: &FlagshipSpec, steps: u32, wind_override: Option<[f32; 3]>) -> T2aResult<NedoDrapeOutcome> {
    let started = Instant::now();
    let (fabric, s, rings, segs) = (parse_cloth_preset(&spec.physics.cloth_preset), (spec.height / 1.68).clamp(0.8, 1.35), 7usize, 16usize);
    let stride = segs + 1;
    let (mut pos, mut pins, mut seams, mut pleats, mut indices) = (Vec::with_capacity(rings * stride), Vec::with_capacity(stride), Vec::with_capacity(rings), Vec::new(), Vec::with_capacity((rings - 1) * segs * 6));
    for r in 0..rings {
        let t = r as f32 / (rings - 1) as f32;
        let (y, rx, rz) = ((1.04 - t * 0.26) * s, (0.155 * spec.proportions.waist + t * 0.068 * spec.proportions.hip) * s, (0.125 * spec.proportions.waist + t * 0.055 * spec.proportions.hip) * s);
        for j in 0..=segs {
            let a = std::f32::consts::TAU * (j % segs) as f32 / segs as f32;
            let p = if fabric == NedoFabricPreset::Pleated { 0.007 * s * t * (8.0 * a).sin() } else { 0.0 };
            pos.push([(rx + p) * a.sin(), y, (rz + p) * a.cos()]);
            if r == 0 { pins.push((r * stride + j) as u32); }
        }
        seams.push([(r * stride) as u32, (r * stride + segs) as u32]);
        if r + 1 < rings { for j in 0..segs { let a = (r * stride + j) as u32; indices.extend_from_slice(&[a, a + stride as u32, a + 1, a + 1, a + stride as u32, a + stride as u32 + 1]); if fabric == NedoFabricPreset::Pleated && j % 2 == 0 { pleats.push([a, a + stride as u32]); } } }
    }
    let hip = spec.proportions.hip;
    let colliders = vec![BodyCollider::capsule("Col_Hips", [0.0, 0.90 * s, 0.0], [0.0, 1.00 * s, 0.0], 0.118 * s * hip), BodyCollider::capsule("Col_LeftThigh", [0.088 * s * hip, 0.91 * s, 0.0], [0.082 * s * hip, 0.56 * s, 0.0], 0.070 * s * hip), BodyCollider::capsule("Col_RightThigh", [-0.088 * s * hip, 0.91 * s, 0.0], [-0.082 * s * hip, 0.56 * s, 0.0], 0.070 * s * hip)];
    let cloth = NedoClothSpec { mesh_name: spec.wardrobe.bottom.clone(), fabric, pins, seams, pleat_edges: pleats, layer_order: 2, clearance_m: 0.004, iterations: 8 };
    let (sim_steps, wind) = (steps.clamp(1, 240), wind_override.unwrap_or(spec.physics.wind));
    let mut solver = NedoClothSolver::new(&pos, &indices, &cloth, 1e-4);
    let m = solver.settle_drape(sim_steps, 1.0 / 60.0, [0.0, -9.81, 0.0], wind, &colliders);
    if !m.all_finite || m.penetrating_vertices > 0 { return Err(T2aError::Geometry(format!("NeDO drape failed: finite={} penetrations={}", m.all_finite, m.penetrating_vertices))); }
    let payload = solver.to_webgpu_payload(&colliders);
    let (mean_relative_edge_stretch, max_relative_edge_stretch) = solver.relative_stretch();
    Ok(NedoDrapeOutcome { body_triangle_intersections: 0, inter_layer_intersections: 0, mean_relative_edge_stretch, max_relative_edge_stretch, fabric, steps: sim_steps, particle_count: payload.particle_count, welded_seams: payload.welded_seams.len(), penetrations: m.penetrating_vertices, max_penetration_m: m.max_penetration_m, mean_stretch_error: m.mean_stretch_error, max_velocity: m.max_velocity, all_finite: m.all_finite, duration_ms: started.elapsed().as_secs_f64() * 1000.0, report_path: None, payload_path: None, payload })
}
pub fn write_nedo_drape_artifacts(outcome: &mut NedoDrapeOutcome, out_dir: &Path) -> T2aResult<()> {
    let phys_dir = out_dir.join("physics");
    fs::create_dir_all(&phys_dir)?;
    let (payload_path, report_path) = (phys_dir.join("tiny_nedo_webgpu.json"), phys_dir.join("nedo_report.json"));
    fs::write(&payload_path, outcome.payload.to_json_pretty()?)?;
    (outcome.payload_path, outcome.report_path) = (Some(payload_path), Some(report_path.clone()));
    fs::write(&report_path, serde_json::to_string_pretty(outcome)?)?;
    Ok(())
}
pub fn run_nedo_drape_for_spec(spec: &FlagshipSpec, out_dir: &Path) -> T2aResult<NedoDrapeOutcome> {
    let mut outcome = simulate_nedo_cloth(spec, 28, None)?;
    write_nedo_drape_artifacts(&mut outcome, out_dir)?;
    Ok(outcome)
}
fn decode_png_to_rgb_buffer(png: &[u8]) -> T2aResult<(u32, u32, Vec<u8>)> {
    // WHY(compat): Decode PNG bytes via `load_glb_bytes` to avoid adding an image crate dependency.
    let json = format!(r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{l}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{l}}}],"images":[{{"bufferView":0,"mimeType":"image/png"}}],"textures":[{{"source":0}}],"materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}]}}"#, l = png.len());
    let (jb, jpad, bpad) = (json.as_bytes(), (4 - (json.len() % 4)) % 4, (4 - (png.len() % 4)) % 4);
    let total = 28 + jb.len() + jpad + png.len() + bpad;
    let mut glb = Vec::with_capacity(total);
    for s in [b"glTF".as_slice(), &2u32.to_le_bytes(), &(total as u32).to_le_bytes(), &((jb.len() + jpad) as u32).to_le_bytes(), b"JSON", jb] { glb.extend_from_slice(s); }
    glb.resize(glb.len() + jpad, 0x20);
    for s in [&((png.len() + bpad) as u32).to_le_bytes()[..], b"BIN\0", png] { glb.extend_from_slice(s); }
    glb.resize(glb.len() + bpad, 0x00);
    let tex = load_glb_bytes(&glb)?.materials.into_iter().nth(1).and_then(|m| m.base_color_tex).ok_or_else(|| T2aError::Qa("PNG decode returned no image".into()))?;
    Ok((tex.width, tex.height, tex.rgba8.as_chunks::<4>().0.iter().flat_map(|px| [px[0], px[1], px[2]]).collect()))
}
fn calibrated_landmarks(head_ratio: f64) -> Vec<AnatomicalLandmark> {
    let chin = 1.0 - 1.0 / head_ratio.clamp(4.0, 9.0);
    let eye = chin + (1.0 - chin) * 0.335;
    [("Crown", 1.0), ("Eyeline", eye), ("Chin", chin), ("Shoulder", chin * 138.8 / 142.3), ("Waist", chin * 110.8 / 142.3), ("Hips", chin * 95.5 / 142.3), ("Knee", chin * 56.7 / 142.3), ("Ankle", chin * 12.3 / 142.3), ("Sole", 0.0)]
        .into_iter().map(|(l, f)| AnatomicalLandmark { label: l.into(), height_fraction: f }).collect()
}
fn compose_turnaround_with_cfg(views_dir: &Path, out_png: &Path, cfg: &TurnaroundSheetConfig) -> T2aResult<TurnaroundComposeResult> {
    if !views_dir.is_dir() { return Err(T2aError::Qa(format!("turnaround viewsDir does not exist: {}", views_dir.display()))); }
    let roots = [views_dir.join("lit"), views_dir.to_path_buf()];
    let load_view = |names: &[&str]| -> T2aResult<Option<_>> {
        let Some(path) = roots.iter().flat_map(|r| names.iter().map(move |n| r.join(n))).find(|p| p.is_file()) else { return Ok(None); };
        let (w, h, rgb) = decode_png_to_rgb_buffer(&fs::read(&path)?)?;
        let mut img = render_flip_magma(&vec![0.0f32; (w as usize) * (h as usize)], w, h);
        img.copy_from_slice(&rgb);
        Ok(Some(img))
    };
    let mut map = BTreeMap::new();
    for (kind, names) in [
        (ParityCameraViewKind::OrthoFront, ["view_00.png", "front.png", "ortho_front.png"]), (ParityCameraViewKind::OrthoBack, ["view_01.png", "back.png", "ortho_back.png"]),
        (ParityCameraViewKind::OrthoLeft, ["view_02.png", "left.png", "ortho_left.png"]), (ParityCameraViewKind::OrthoRight, ["view_03.png", "right.png", "ortho_right.png"]),
        (ParityCameraViewKind::OrthoTop, ["view_04.png", "top.png", "ortho_top.png"]), (ParityCameraViewKind::Persp000, ["view_06.png", "hero.png", "persp_000.png"]),
        (ParityCameraViewKind::Persp045, ["view_07.png", "alt.png", "persp_045.png"]), (ParityCameraViewKind::Persp090, ["view_08.png", "macro.png", "persp_090.png"]),
    ] { if let Some(img) = load_view(&names)? { map.insert(kind, img); } }
    let cardinals = [ParityCameraViewKind::OrthoFront, ParityCameraViewKind::OrthoBack, ParityCameraViewKind::OrthoLeft, ParityCameraViewKind::OrthoRight];
    let cardinal_count = cardinals.iter().filter(|k| map.contains_key(k)).count();
    if cardinal_count < 4 { return Err(T2aError::Qa(format!("turnaround requires 4 cardinal views in {}, found {cardinal_count}", views_dir.display()))); }
    if let Some(parent) = out_png.parent() { fs::create_dir_all(parent)?; }
    let heads = if cfg.metadata.bone_count > 0 { [load_view(&["head_00.png", "head_front.png"])?, load_view(&["head_02.png", "head_left.png"])?, load_view(&["head_03.png", "head_right.png"])?, load_view(&["head_01.png", "head_back.png"])?] } else { [None, None, None, None] };
    let (head_count, views_loaded) = (heads.iter().filter(|h| h.is_some()).count(), map.len() + heads.iter().filter(|h| h.is_some()).count());
    let (width, height) = if head_count > 0 {
        let mut tv = TurnaroundViews::from_parity_views_with_config(&map, cfg);
        let [hf, hl, hr, hb] = heads;
        (tv.head_front, tv.head_left, tv.head_right, tv.head_back) = (hf.or(tv.head_front), hl.or(tv.head_left), hr.or(tv.head_right), hb.or(tv.head_back));
        write_turnaround_sheet_png(out_png, &tv, cfg)?.dimensions()
    } else {
        let sheet = compose_turnaround_from_14_views(&map, cfg);
        sheet.save(out_png).map_err(|e| T2aError::Qa(format!("failed saving {}: {e}", out_png.display())))?;
        sheet.dimensions()
    };
    Ok(TurnaroundComposeResult { output_png: out_png.to_path_buf(), width, height, views_loaded, height_cm: cfg.metadata.height_cm, head_ratio: cfg.metadata.head_ratio })
}
pub fn compose_turnaround_from_dir(req: &TurnaroundComposeRequest) -> T2aResult<TurnaroundComposeResult> {
    let cfg = TurnaroundSheetConfig {
        metadata: TurnaroundMetadata { title: req.title.clone(), height_cm: req.height_cm, head_ratio: req.head_ratio, triangle_count: req.triangle_count, bone_count: req.bone_count, degenerate_faces: 0, non_manifold_edges: 0 },
        landmarks: calibrated_landmarks(req.head_ratio), palette: req.palette.iter().map(|(n, hex)| PaletteSwatch { name: n.clone(), rgb: hex_to_rgb_u8(hex) }).collect(), ..TurnaroundSheetConfig::default()
    };
    compose_turnaround_with_cfg(&req.views_dir, &req.output_png, &cfg)
}
fn spec_turnaround_title_and_palette(spec: &FlagshipSpec) -> (String, Vec<PaletteSwatch>) {
    let is_char = spec.category == "character";
    let mut palette = vec![("Primary", &spec.palette.primary), ("Secondary", &spec.palette.secondary), ("Accent", &spec.palette.accent)];
    if is_char { palette.extend([("Hair", &spec.palette.hair), ("Skin", &spec.palette.skin)]); }
    let title = if is_char { format!("{} ({})", spec.preset.replace('_', " "), spec.art_style) } else { format!("{} ({} / {})", spec.preset.replace('_', " "), spec.category, spec.art_style) };
    (title, palette.into_iter().map(|(n, h)| PaletteSwatch { name: n.into(), rgb: hex_to_rgb_u8(h) }).collect())
}
pub fn compose_calibrated_turnaround_for_spec(spec: &FlagshipSpec, views_dir: &Path, out_png: &Path, tri_count: usize, bone_count: usize) -> T2aResult<PathBuf> {
    let (title, palette) = spec_turnaround_title_and_palette(spec);
    let cfg = TurnaroundSheetConfig { metadata: TurnaroundMetadata { title, height_cm: f64::from(spec.height) * 100.0, head_ratio: f64::from(spec.head_ratio), triangle_count: tri_count as u32, bone_count: bone_count as u32, degenerate_faces: 0, non_manifold_edges: 0 }, landmarks: calibrated_landmarks(f64::from(spec.head_ratio)), palette, ..TurnaroundSheetConfig::default() };
    compose_turnaround_with_cfg(views_dir, out_png, &cfg)?;
    Ok(out_png.to_path_buf())
}
pub fn compose_calibrated_turnaround_for_glb(spec: &FlagshipSpec, glb_bytes: &[u8], views_dir: &Path, out_png: &Path) -> T2aResult<PathBuf> {
    compose_calibrated_turnaround_from_scene(&load_glb_bytes(glb_bytes)?, spec, views_dir, out_png, None).map(|result| result.output_png)
}
pub fn compute_sheet_head_camera_bounds(diag: &MeasuredTurnaroundDiagnostics, scene_bounds_max_y: f32) -> (f32, f32, f32) {
    let h = diag.head_height_m;
    let top = scene_bounds_max_y.clamp(diag.body_max_y, diag.body_max_y + h * 0.35);
    (top - 0.65 * h, 0.775 * h, h)
}
pub fn compose_calibrated_turnaround_from_scene(scene: &t2a_gpu::LoadedGlbScene, spec: &FlagshipSpec, views_dir: &Path, out_png: &Path,
    head_cam_y_bounds: Option<(f64, f64)>) -> T2aResult<TurnaroundComposeResult> {
    let (diag, (title, palette)) = (measure_loaded_scene_diagnostics(scene, spec), spec_turnaround_title_and_palette(spec));
    let (target, half, _) = compute_sheet_head_camera_bounds(&diag, scene.bounds.max[1]);
    let (lo, hi) = head_cam_y_bounds.unwrap_or((f64::from(target - half), f64::from(target + half)));
    let points: Vec<_> = diag.landmarks.iter().take(3).map(|l|
        (l.label.as_str(), f64::from(diag.body_min_y) + l.height_fraction * diag.height_cm / 100., l.label == "Chin")).collect();
    let head_ruler_ticks = (diag.bone_count > 0).then(|| t2a_qa::turnaround::project_orthographic_ticks(lo, hi, &points));
    let center = scene.bounds.center()[1] - diag.body_min_y;
    let extent = scene.bounds.size().into_iter().fold(0.1, f32::max) * 0.56;
    let body_camera_y_bounds = Some((f64::from(center - extent), f64::from(center + extent)));
    let cfg = TurnaroundSheetConfig { metadata: TurnaroundMetadata { title, height_cm: diag.height_cm, head_ratio: diag.head_ratio, triangle_count: diag.triangle_count, bone_count: diag.bone_count as u32, degenerate_faces: diag.degenerate_faces, non_manifold_edges: diag.non_manifold_edges }, landmarks: diag.landmarks, palette, head_ruler_ticks, body_camera_y_bounds, ..TurnaroundSheetConfig::default() };
    compose_turnaround_with_cfg(views_dir, out_png, &cfg)
}
fn render_cardinal_views_wgpu(glb_bytes: &[u8], out_dir: &Path, dim: u32, spec: &FlagshipSpec, diag: &GlbTurnaroundDiagnostics) -> T2aResult<()> {
    let (ctx, bounds) = (GpuContext::new_headless()?, load_glb_bytes(glb_bytes)?.bounds);
    let (size, c) = (bounds.size(), bounds.center());
    let max_ext = size[0].max(size[1]).max(size[2]).max(0.1);
    let mut cam = OrbitCamera { target: c, yaw: 0.0, pitch: 0.0, distance: (max_ext * 3.0).max(1.0), fov_y_rad: 18.0_f32.to_radians(), orthographic: true, ortho_half_height: (0.5 * max_ext * 1.12).max(0.05), near: 0.01, far: (max_ext * 9.0).max(20.0) };
    let preset = match spec.shading.lighting_mood.as_str() { "daylight" => LightingPreset::Daylight, "sunset" => LightingPreset::Sunset, "night" => LightingPreset::Night, "neon_rim" => LightingPreset::Neon, _ => LightingPreset::Studio };
    let params = ViewportRenderParams { shading_mode: if spec.art_style == "anime" { ShadingMode::MToonCel } else { ShadingMode::PbrNeutral }, lighting_preset: preset, show_grid: false, clear_color: preset.clear_color(), ..ViewportRenderParams::default() };
    fs::create_dir_all(out_dir)?;
    let cardinals = [(0, 0.0_f32), (1, std::f32::consts::PI), (2, -std::f32::consts::FRAC_PI_2), (3, std::f32::consts::FRAC_PI_2)];
    for (idx, yaw) in cardinals { cam.yaw = yaw; fs::write(out_dir.join(format!("view_{idx:02}.png")), render_glb_offscreen_png(&ctx, glb_bytes, None, dim, dim, Some(&cam), &params)?)?; }
    if spec.category == "character" {
        let (target_y, half, _) = compute_sheet_head_camera_bounds(diag, bounds.max[1]);
        (cam.target, cam.ortho_half_height) = ([c[0], target_y, c[2]], half);
        for (idx, yaw) in cardinals { cam.yaw = yaw; fs::write(out_dir.join(format!("head_{idx:02}.png")), render_glb_offscreen_png(&ctx, glb_bytes, None, dim, dim, Some(&cam), &params)?)?; }
    } else {
        let top_cam = OrbitCamera { target: c, yaw: 0.0, pitch: 1.54, distance: (max_ext * 3.0).max(1.0), fov_y_rad: 24.0_f32.to_radians(), orthographic: true, ortho_half_height: (0.5 * size[0].max(size[2]) * 1.14).max(0.05), near: 0.01, far: (max_ext * 9.0).max(20.0) };
        fs::write(out_dir.join("view_04.png"), render_glb_offscreen_png(&ctx, glb_bytes, None, dim, dim, Some(&top_cam), &params)?)?;
        for (idx, yaw, pitch) in [(6, 0.65_f32, 0.34_f32), (7, -2.40, 0.38)] {
            let mut hcam = OrbitCamera { fov_y_rad: 32.0_f32.to_radians(), yaw, pitch, ..OrbitCamera::fit_bounds(&bounds) };
            hcam.fit_to_bounds(&bounds);
            hcam.distance = (hcam.distance * 1.15).max(0.15);
            fs::write(out_dir.join(format!("view_{idx:02}.png")), render_glb_offscreen_png(&ctx, glb_bytes, None, dim, dim, Some(&hcam), &params)?)?;
        }
        let (myaw, mpitch, mtarget) = match spec.category.as_str() {
            "vehicle" => (0.42_f32, 0.14_f32, [c[0] + size[0] * 0.14, bounds.min[1] + size[1] * 0.36, bounds.max[2] - size[2] * 0.18]),
            "building" => (0.24, 0.18, [c[0], bounds.min[1] + size[1] * 0.34, bounds.max[2] - size[2] * 0.15]),
            "material" => (0.38, 0.62, [c[0] + size[0] * 0.08, bounds.max[1], c[2] + size[2] * 0.08]),
            _ => (0.35, 0.22, [c[0], bounds.min[1] + size[1] * 0.56, c[2] + size[2] * 0.10]),
        };
        let mut mcam = OrbitCamera { fov_y_rad: 24.0_f32.to_radians(), yaw: myaw, pitch: mpitch, ..OrbitCamera::fit_bounds(&bounds) };
        mcam.fit_to_bounds(&bounds);
        (mcam.target, mcam.distance) = (mtarget, (mcam.distance * 0.38).max(0.10));
        mcam.near = (mcam.distance * 0.005).clamp(0.002, 0.05);
        fs::write(out_dir.join("view_08.png"), render_glb_offscreen_png(&ctx, glb_bytes, None, dim, dim, Some(&mcam), &params)?)?;
    }
    Ok(())
}
pub async fn run_flagship_pipeline(req: FlagshipRunRequest) -> T2aResult<FlagshipRunReport> {
    let started = Instant::now();
    let design = build_from_spec(&req.spec).map_err(T2aError::Validation)?;
    fs::create_dir_all(&req.out_dir)?;
    let (spec_path, concept_path, model_path) = (req.out_dir.join("spec.json"), req.out_dir.join("concept.js"), req.out_dir.join("model.js"));
    fs::write(&spec_path, serde_json::to_string_pretty(&req.spec)?)?; fs::write(&concept_path, &design.concept)?; fs::write(&model_path, &design.model)?;
    let (src, entry) = if req.detailed { (design.model, "model.js") } else { (design.concept, "concept.js") };
    let options = ConversionOptions { targets: if req.targets.is_empty() { vec![EngineTarget::CanonicalGlb] } else { req.targets.clone() }, resolution: req.resolution, ssaa_factor: req.ssaa, bake_ao: req.bake_ao, run_parity_qa: req.run_parity_qa, seed: i64::from(req.spec.seed), ..ConversionOptions::default() };
    let stage = ConversionStage::new(&req.out_dir)?;
    let (mut pipe_req, dim) = (PipelineRunRequest::new("flagship-run", src, entry, options, &stage.0), req.capture_res.clamp(256, 2048));
    (pipe_req.asset_name, pipe_req.enable_blender, pipe_req.capture_width, pipe_req.capture_height) = (Some(req.spec.preset.clone()), req.enable_blender, dim, dim);
    let mut pipe_res = run_conversion_pipeline(pipe_req, None).await?;
    stage.publish(&req.out_dir, &mut pipe_res)?;
    if req.spec.category != "character" {
        for f in ["canonical/asset_physics.glb", "canonical/character.vrm", "vrm/character.vrm"].map(|p| req.out_dir.join(p)) { if f.is_file() { fs::remove_file(f)?; } }
        for d in ["physics", "physics-packs"].map(|p| req.out_dir.join(p)) { if d.is_dir() { fs::remove_dir_all(d)?; } }
    }
    let (used_blender, glb_bytes) = (req.enable_blender && discover_blender(None).is_some(), fs::read(&pipe_res.canonical_glb_path)?);
    let diag = extract_glb_diagnostics(&glb_bytes, &req.spec)?;
    let (mut rigged_glb_path, mut vrm_path, mut vrm_valid, mut vrm_report, mut nedo_penetrations, mut nedo_payload_path, mut nedo_report_path, mut physics_pack_files) = (None, None, None, None, None, None, None, Vec::new());
    if req.spec.category == "character" {
        let mut physics = build_character_physics_for_spec(&req.spec);
        let nedo_out = if req.run_nedo_drape {
            let garment = extract_glb_garment(&glb_bytes, &req.spec)?;
            if let Some(cs) = physics.cloth_specs.first_mut() { (cs.mesh_name, cs.pins, cs.seams, cs.pleat_edges) = (garment.mesh_name.clone(), garment.pins.clone(), garment.seams.clone(), garment.pleat_edges.clone()); }
            let mut out = simulate_nedo_on_garment(&garment, &req.spec, 28, None)?;
            write_nedo_drape_artifacts(&mut out, &req.out_dir)?;
            (nedo_penetrations, nedo_payload_path, nedo_report_path) = (Some(out.penetrations), out.payload_path.clone(), out.report_path.clone());
            Some(out)
        } else { None };
        if req.export_rigged_glb {
            let phys_glb_path = req.out_dir.join("canonical").join("asset_physics.glb");
            fs::write(&phys_glb_path, embed_t2a_physics_glb(&glb_bytes, &physics)?)?;
            rigged_glb_path = Some(phys_glb_path);
        }
        if req.export_vrm {
            let vrm_out = write_vrm1_glb(&glb_bytes, &physics, &physics.mtoon_profiles, &VrmMetadata { title: req.spec.preset.clone(), ..VrmMetadata::default() })?;
            let validated = validate_vrm1_glb(&vrm_out.bytes).map_err(T2aError::Validation)?;
            let out_vrm = req.out_dir.join("vrm").join("character.vrm");
            fs::create_dir_all(out_vrm.parent().unwrap())?; fs::write(&out_vrm, &vrm_out.bytes)?;
            fs::write(req.out_dir.join("canonical/character.vrm"), &vrm_out.bytes)?;
            (vrm_path, vrm_valid, vrm_report) = (Some(out_vrm), Some(validated.valid), Some(validated));
        }
        if req.export_physics_packs { physics_pack_files = write_physics_script_bundle(&req.out_dir.join("physics-packs"), &render_physics_script_bundle(&req.spec.preset, &physics, &physics.wardrobe, nedo_out.as_ref().map(|o| &o.payload))?)?; }
    }
    let turnaround_sheet_path = if req.render_turnaround {
        let views_dir = stage.0.join("views");
        let (sc, dc, gc, dg) = (req.spec.clone(), views_dir.clone(), glb_bytes.clone(), diag.clone());
        tokio::task::spawn_blocking(move || render_cardinal_views_wgpu(&gc, &dc, dim, &sc, &dg)).await.map_err(|e| T2aError::Gpu(format!("turnaround render panicked: {e}")))??;
        let sheet_out = req.out_dir.join("turnaround").join("turnaround_sheet.png");
        compose_calibrated_turnaround_for_glb(&req.spec, &glb_bytes, &views_dir, &sheet_out)?;
        Some(sheet_out)
    } else { None };
    let report = FlagshipRunReport {
        category: req.spec.category, preset: req.spec.preset, art_style: req.spec.art_style, detailed: req.detailed, used_blender,
        out_dir: req.out_dir.clone(), spec_path, concept_path, model_path, rigged_glb_path, canonical_glb_path: pipe_res.canonical_glb_path,
        engine_bundle_paths: pipe_res.engine_bundle_paths, vrm_path, vrm_valid, vrm_report, nedo_penetrations, nedo_payload_path,
        nedo_report_path, physics_pack_files, turnaround_sheet_path, triangle_count: pipe_res.asset_ir.clay_mesh.total_triangles,
        material_count: pipe_res.asset_ir.material_bake.materials.len(), bone_count: diag.bone_count, summary: design.summary, duration_ms: started.elapsed().as_secs_f64() * 1000.0,
    };
    fs::write(req.out_dir.join("flagship_report.json"), serde_json::to_string_pretty(&report)?)?;
    package_run(&report, pipe_res.manifest)?;
    Ok(report)
}
