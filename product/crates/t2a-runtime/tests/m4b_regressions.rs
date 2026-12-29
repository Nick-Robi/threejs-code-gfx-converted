use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use t2a_geom::{condition_raw_scene_with_material_resolutions, encode_f32_b64, encode_u32_b64};
use t2a_runtime::{compute_per_material_resolutions, run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{
    BakeChannelKind, Box3Bounds, ConversionOptions, DisplacementReadbackStats, EngineTarget,
    ForwardAxis, InstanceExpansionStats, KhrMaterialExtensionsIr, MaterialAlphaMode,
    MaterialRendererPath, PivotNormalization, RawMaterialPbrMetadata, RawMaterialSummary,
    RawSceneExtract, RawScenePart, SkeletonExtractionMethod, SkeletonIr, SsaaFactor,
    TextureResolution, UpAxis, SCHEMA_VERSION,
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn scratch_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-m4b-{label}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir scratch");
    dir
}

fn glb_chunks(bytes: &[u8]) -> (Value, &[u8]) {
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json_val: Value = serde_json::from_slice(&bytes[20..20 + json_len]).expect("glb json");
    let bin_hdr = 20 + json_len;
    let bin_len = u32::from_le_bytes(bytes[bin_hdr..bin_hdr + 4].try_into().unwrap()) as usize;
    let bin = &bytes[bin_hdr + 8..bin_hdr + 8 + bin_len];
    (json_val, bin)
}

fn embedded_png_headers(glb_bytes: &[u8]) -> Vec<(u32, u32, u8)> {
    let (root, bin) = glb_chunks(glb_bytes);
    let images = root["images"].as_array().cloned().unwrap_or_default();
    let bvs = root["bufferViews"].as_array().cloned().unwrap_or_default();
    let mut out = Vec::with_capacity(images.len());
    for img in &images {
        let bv_idx = img["bufferView"].as_u64().expect("image bufferView") as usize;
        let bv = &bvs[bv_idx];
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = bv["byteLength"].as_u64().unwrap_or(0) as usize;
        let raw = &bin[off..off + len];
        assert_eq!(&raw[..8], b"\x89PNG\r\n\x1a\n", "expected PNG magic");
        assert_eq!(&raw[12..16], b"IHDR", "expected PNG IHDR");
        let w = u32::from_be_bytes(raw[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(raw[20..24].try_into().unwrap());
        let color_type = raw[25];
        out.push((w, h, color_type));
    }
    out
}

fn quad_part(id: &str, mat_id: &str, size: f32, scale_x: f32) -> RawScenePart {
    let h = size * 0.5;
    let positions = vec![-h, 0.0, -h, h, 0.0, -h, h, 0.0, h, -h, 0.0, h];
    let normals = [0.0f32, 1.0, 0.0].repeat(4);
    let uvs = vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0];
    let indices = vec![0u32, 2, 1, 0, 3, 2];
    let world_matrix = [
        scale_x, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    RawScenePart {
        vertex_class_b64: None,
        id: id.to_string(),
        name: id.to_string(),
        source_node_id: format!("node_{id}"),
        material_id: mat_id.to_string(),
        world_matrix,
        baked_instance_color: false,
        material_vertex_colors: false,
        material_mutates_vertex_normals: false,
        displaced_vertex_count: 0,
        vertex_count: 4,
        triangle_count: 2,
        positions_b64: encode_f32_b64(&positions),
        normals_b64: Some(encode_f32_b64(&normals)),
        bake_local_positions_b64: None,
        bake_local_normals_b64: None,
        uvs_b64: Some(encode_f32_b64(&uvs)),
        colors_b64: None,
        indices_b64: encode_u32_b64(&indices),
        skin_joints_b64: None,
        skin_weights_b64: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

fn mat_summary(id: &str) -> RawMaterialSummary {
    RawMaterialSummary {
        material_id: id.to_string(),
        name: id.to_string(),
        source_material_type: "MeshStandardMaterial".to_string(),
        is_node_material: false,
        renderer_path: MaterialRendererPath::Webgl2Mrt,
        pbr: RawMaterialPbrMetadata {
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            uses_vertex_colors: false,
            uses_source_uv_transform: false,
            uses_world_space_shading: false,
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            metallic_factor: 0.0,
            roughness_factor: 0.5,
            emissive_factor: [0.0, 0.0, 0.0],
            dispersion: None,
            extensions: KhrMaterialExtensionsIr::default(),
            diagnostics: Vec::new(),
        },
    }
}

fn empty_skeleton() -> SkeletonIr {
    SkeletonIr {
        schema_version: SCHEMA_VERSION.to_string(),
        root_node_id: "root".to_string(),
        extraction_method: SkeletonExtractionMethod::Analytical,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0,
            translation_offset: [0.0, 0.0, 0.0],
            unit_scale: 1.0,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds {
                min: [-0.5, 0.0, -0.5],
                max: [0.5, 0.1, 0.5],
            },
        },
        nodes: Vec::new(),
        primitive_spines: Vec::new(),
        curve_skeleton_joints: Vec::new(),
        symmetry_pairs: Vec::new(),
    }
}

#[test]
fn adaptive_material_resolution_budgeting_and_uniform_opt_out() {
    let raw = RawSceneExtract {
        parts: vec![
            quad_part("hero_plate", "mat_hero", 10.0, 1.0),
            quad_part("med_trim", "mat_med", 3.0, 1.0),
            quad_part("tiny_rivet", "mat_tiny", 0.5, 1.0),
        ],
        materials: vec![
            mat_summary("mat_hero"),
            mat_summary("mat_med"),
            mat_summary("mat_tiny"),
        ],
        instance_stats: InstanceExpansionStats::default(),
        displacement_stats: DisplacementReadbackStats::default(),
        skeleton: empty_skeleton(),
    };

    let opts_4k = ConversionOptions {
        resolution: TextureResolution::Res4096,
        adaptive_material_resolution: true,
        ..ConversionOptions::default()
    };
    let res_4k = compute_per_material_resolutions(&raw, &opts_4k);
    assert_eq!(res_4k.get("mat_hero"), Some(&4096));
    assert_eq!(res_4k.get("mat_med"), Some(&2048));
    assert_eq!(res_4k.get("mat_tiny"), Some(&512));

    let opts_8k = ConversionOptions {
        resolution: TextureResolution::Res8192,
        adaptive_material_resolution: true,
        ..ConversionOptions::default()
    };
    let res_8k = compute_per_material_resolutions(&raw, &opts_8k);
    assert_eq!(res_8k.get("mat_hero"), Some(&8192));
    assert_eq!(res_8k.get("mat_tiny"), Some(&512));

    let opts_uniform = ConversionOptions {
        resolution: TextureResolution::Res4096,
        adaptive_material_resolution: false,
        ..ConversionOptions::default()
    };
    let res_uniform = compute_per_material_resolutions(&raw, &opts_uniform);
    assert_eq!(res_uniform.get("mat_hero"), Some(&4096));
    assert_eq!(res_uniform.get("mat_med"), Some(&4096));
    assert_eq!(res_uniform.get("mat_tiny"), Some(&4096));

    let conditioned = condition_raw_scene_with_material_resolutions(&raw, &opts_4k, &res_4k)
        .expect("condition with per-material resolutions");
    assert_eq!(conditioned.overlapping_chart_pairs, 0);
}

#[tokio::test]
async fn e2e_adaptive_material_resolution_propagates_to_bake_descriptors() {
    let out_dir = scratch_dir("adaptive-res-e2e");
    let scene_js = r##"
import * as THREE from "three";
function gradTex(c1, c2) {
  const c = document.createElement("canvas");
  c.width = 64; c.height = 64;
  const ctx = c.getContext("2d");
  const g = ctx.createLinearGradient(0, 0, 64, 64);
  g.addColorStop(0, c1); g.addColorStop(1, c2);
  ctx.fillStyle = g; ctx.fillRect(0, 0, 64, 64);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  t.needsUpdate = true;
  return t;
}
export function createScene() {
  const scene = new THREE.Scene();
  const hero = new THREE.Mesh(
    new THREE.BoxGeometry(2.0, 0.2, 2.0),
    new THREE.MeshStandardMaterial({ name: "hero_plate", map: gradTex("#334155", "#64748b"), roughness: 0.4 }),
  );
  hero.name = "hero_mesh";
  const tiny = new THREE.Mesh(
    new THREE.BoxGeometry(0.05, 0.05, 0.05),
    new THREE.MeshStandardMaterial({ name: "tiny_rivet", map: gradTex("#d97706", "#fbbf24"), roughness: 0.3 }),
  );
  tiny.name = "tiny_mesh";
  tiny.position.set(0, 0.14, 0);
  scene.add(hero, tiny);
  return scene;
}
export default createScene;
"##;
    let opts = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res2048,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: false,
        adaptive_material_resolution: true,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new("m4b-adaptive-e2e", scene_js, "adaptive.js", opts, out_dir.clone());
    req.enable_blender = false;
    let res = run_conversion_pipeline(req, None).await.expect("adaptive e2e pipeline");
    let hero_mat = res.asset_ir.material_bake.materials.iter().find(|m| m.name == "hero_plate").expect("hero_plate");
    let tiny_mat = res.asset_ir.material_bake.materials.iter().find(|m| m.name == "tiny_rivet").expect("tiny_rivet");
    let hero_bc = hero_mat.channels.iter().find(|c| c.channel == BakeChannelKind::BaseColor).expect("hero baseColor");
    let tiny_bc = tiny_mat.channels.iter().find(|c| c.channel == BakeChannelKind::BaseColor).expect("tiny baseColor");
    assert_eq!((hero_bc.width, hero_bc.height), (2048, 2048));
    assert_eq!((tiny_bc.width, tiny_bc.height), (512, 512));
    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn e2e_concave_mesh_bake_ao_vs_no_ao_synthetic_ao_parity() {
    let scene_js = r##"
import * as THREE from "three";
export function createScene() {
  const scene = new THREE.Scene();
  const mat = new THREE.MeshStandardMaterial({ name: "concave_stone", color: "#94a3b8", roughness: 0.65, metalness: 0.1 });
  const floor = new THREE.Mesh(new THREE.BoxGeometry(1.0, 0.12, 1.0), mat);
  floor.position.set(0, 0.06, 0);
  const back = new THREE.Mesh(new THREE.BoxGeometry(1.0, 0.8, 0.12), mat);
  back.position.set(0, 0.52, -0.44);
  const side = new THREE.Mesh(new THREE.BoxGeometry(0.12, 0.8, 0.88), mat);
  side.position.set(-0.44, 0.52, 0.06);
  scene.add(floor, back, side);
  return scene;
}
export default createScene;
"##;
    for bake_ao in [true, false] {
        let out_dir = scratch_dir(if bake_ao { "concave-ao" } else { "concave-no-ao" });
        let opts = ConversionOptions {
            targets: vec![EngineTarget::CanonicalGlb],
            resolution: TextureResolution::Res512,
            ssaa_factor: SsaaFactor::X1,
            bake_ao,
            ao_ray_count: 32,
            run_parity_qa: true,
            ..ConversionOptions::default()
        };
        let mut req = PipelineRunRequest::new("m4b-ao-parity", scene_js, "concave.js", opts, out_dir.clone());
        req.enable_blender = false;
        let res = run_conversion_pipeline(req, None).await.expect("concave parity pipeline");
        let parity = res.parity_report.as_ref().expect("parity report");
        assert!(parity.passed, "bake_ao={bake_ao} parity failed: {:?}", parity.failed_reasons);
        assert!(res.asset_ir.material_bake.materials.iter().all(|m| m.synthetic_ao_baked == bake_ao));

        let (root, _) = glb_chunks(&fs::read(&res.canonical_glb_path).expect("read canonical glb"));
        for mat in root["materials"].as_array().expect("materials") {
            let has_syn_ao = mat["extras"]["three2assetSyntheticAo"].as_bool() == Some(true);
            assert_eq!(has_syn_ao, bake_ao, "GLB three2assetSyntheticAo mismatch for bake_ao={bake_ao}");
        }
        let _ = fs::remove_dir_all(&out_dir);
    }
}

#[tokio::test]
async fn e2e_constant_map_4x4_descriptor_and_rgb8_opaque_png_in_canonical_glb() {
    let out_dir = scratch_dir("const-4x4-rgb8");
    let scene_js = r##"
import * as THREE from "three";
export function createScene() {
  const scene = new THREE.Scene();
  const box = new THREE.Mesh(
    new THREE.BoxGeometry(0.8, 0.8, 0.8),
    new THREE.MeshStandardMaterial({ name: "uniform_steel", color: "#4f6d7a", roughness: 0.4, metalness: 0.8 }),
  );
  scene.add(box);
  return scene;
}
export default createScene;
"##;
    let opts = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: false,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new("m4b-const-4x4", scene_js, "uniform.js", opts, out_dir.clone());
    req.enable_blender = false;
    let res = run_conversion_pipeline(req, None).await.expect("uniform 4x4 pipeline");
    let mat = &res.asset_ir.material_bake.materials[0];
    for ch in &mat.channels {
        assert_eq!((ch.width, ch.height), (4, 4), "expected 4x4 folded descriptor for {:?}", ch.channel);
    }
    let glb_bytes = fs::read(&res.canonical_glb_path).expect("read canonical glb");
    let headers = embedded_png_headers(&glb_bytes);
    assert!(!headers.is_empty());
    for (w, h, color_type) in headers {
        assert_eq!((w, h), (4, 4));
        assert_eq!(color_type, 2, "expected Rgb8 (color_type=2) opaque PNG");
    }
    let _ = fs::remove_dir_all(&out_dir);
}
