use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use serde_json::{json, Value};
use t2a_geom::nedo_solver::BodyCollider;
use t2a_gpu::load_glb_bytes;
use t2a_ir::flagship::interpret_flagship;
use t2a_runtime::{
    build_character_physics_for_spec, compose_turnaround_from_dir, compute_glb_topology_stats,
    extract_glb_diagnostics, extract_glb_garment, run_flagship_pipeline, run_nedo_drape_for_spec,
    simulate_nedo_on_garment, FlagshipRunRequest, TurnaroundComposeRequest,
};
use t2a_types::{EngineTarget, NedoFabricPreset, SsaaFactor, TextureResolution};

fn unique_temp_dir(tag: &str) -> PathBuf {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("t2a-flagship-{tag}-{}-{ts}", std::process::id()))
}

fn glb_json_root(bytes: &[u8]) -> Value {
    assert!(bytes.len() >= 20 && &bytes[0..4] == b"glTF");
    let jlen = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + jlen]).expect("parse glb json")
}

fn build_synthetic_glb(positions: &[[f32; 3]], indices: &[u32]) -> Vec<u8> {
    let mut bin = Vec::new();
    for p in positions { for c in p { bin.extend_from_slice(&c.to_le_bytes()); } }
    let idx_off = bin.len();
    for &i in indices { bin.extend_from_slice(&i.to_le_bytes()); }
    let bpad = (4 - (bin.len() % 4)) % 4;
    bin.resize(bin.len() + bpad, 0);
    let root = json!({
        "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "TestMesh", "mesh": 0 }],
        "meshes": [{ "name": "TestMesh", "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": idx_off },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": indices.len() * 4 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": positions.len(), "type": "VEC3" },
            { "bufferView": 1, "componentType": 5125, "count": indices.len(), "type": "SCALAR" }
        ]
    });
    let mut jb = serde_json::to_vec(&root).expect("json");
    let jpad = (4 - (jb.len() % 4)) % 4;
    jb.resize(jb.len() + jpad, 0x20);
    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

#[test]
fn character_physics_ir_matches_flagship_spec() {
    let anime = interpret_flagship("anime vanguard heroine with twin tails, trench coat, katana, silk pleated skirt, sunset lighting");
    let phys = build_character_physics_for_spec(&anime);
    assert_eq!(phys.lighting_mood.name, "sunset");
    for name in ["Hair_Bangs", "Hair_Tail_L", "Hair_Tail_R", "Skirt_F", "CoatTail_L"] {
        assert!(phys.springs.iter().any(|s| s.name == name));
    }
    assert_eq!((phys.colliders.len(), phys.jiggle_zones.len()), (7, 6));
    assert!(phys.mtoon_profiles.iter().all(|m| m.shading_toony >= 0.85 && m.outline_width > 0.0));
    let realistic = interpret_flagship("realistic 180cm atelier character with blazer and slacks");
    let real_phys = build_character_physics_for_spec(&realistic);
    assert!(real_phys.mtoon_profiles.iter().all(|m| m.outline_width == 0.0 && m.shading_toony <= 0.3));
}

#[test]
fn nedo_drape_zero_penetrations_and_writes_payload() {
    let out_dir = unique_temp_dir("nedo");
    for (prompt, expected) in [("anime girl in pleated skirt", NedoFabricPreset::Pleated), ("shrine maiden in silk skirt", NedoFabricPreset::Silk)] {
        let spec = interpret_flagship(prompt);
        let outcome = run_nedo_drape_for_spec(&spec, &out_dir.join(format!("{expected:?}"))).expect("nedo drape");
        assert_eq!((outcome.fabric, outcome.penetrations, outcome.all_finite), (expected, 0, true));
        assert!(outcome.particle_count > 0 && outcome.welded_seams > 0);
        let (rp, pp) = (outcome.report_path.as_ref().expect("report"), outcome.payload_path.as_ref().expect("payload"));
        assert!(rp.is_file() && pp.is_file());
        let pj: Value = serde_json::from_str(&fs::read_to_string(pp).expect("read")).expect("json");
        assert_eq!(pj["particleCount"].as_u64(), Some(u64::from(outcome.particle_count)));
    }
    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn topology_stats_and_empty_turnaround_dir_validation() {
    let glb = build_synthetic_glb(
        &[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., -1.], [0.5, 0., 0.]],
        &[0, 1, 2, 0, 1, 3, 0, 1, 4, 0, 1, 5],
    );
    let (deg, non_manifold) = compute_glb_topology_stats(&glb).expect("topology stats");
    assert_eq!(deg, 1, "expected 1 collinear degenerate triangle");
    assert_eq!(non_manifold, 1, "expected 1 non-manifold edge shared by 3 triangles");

    let empty = unique_temp_dir("empty-views");
    fs::create_dir_all(&empty).expect("mkdir");
    let err = compose_turnaround_from_dir(&TurnaroundComposeRequest {
        views_dir: empty.clone(), output_png: empty.join("sheet.png"), title: "Empty".into(),
        height_cm: 168.0, head_ratio: 6.55, triangle_count: 100, bone_count: 0, palette: Vec::new(),
    });
    assert!(err.is_err(), "empty viewsDir must fail");
    let _ = fs::remove_dir_all(&empty);
}

#[tokio::test]
async fn zero_blender_flagship_pipeline_all_six_targets_real_nedo_and_zip() {
    let out_dir = unique_temp_dir("e2e-6targets");
    let spec = interpret_flagship("anime vanguard heroine");
    let req = FlagshipRunRequest {
        spec: spec.clone(), detailed: false, out_dir: out_dir.clone(),
        resolution: TextureResolution::Res512, ssaa: SsaaFactor::X1,
        targets: vec![EngineTarget::CanonicalGlb, EngineTarget::Web, EngineTarget::Unity, EngineTarget::Godot, EngineTarget::Ue5, EngineTarget::Roblox],
        export_vrm: true, export_physics_packs: true, export_rigged_glb: true,
        run_nedo_drape: true, render_turnaround: true, enable_blender: false,
        run_parity_qa: false, bake_ao: false, capture_res: 256,
    };
    let report = run_flagship_pipeline(req).await.expect("flagship pipeline 6 targets");
    assert!(!report.used_blender && report.category == "character");
    assert_eq!(report.bone_count, 104, "bone_count must reflect real GLB skin joints, not 105 hints");

    let rigged = report.rigged_glb_path.as_ref().expect("rigged_glb_path");
    assert_eq!(rigged, &out_dir.join("canonical").join("asset_physics.glb"));
    assert_ne!(rigged, &report.canonical_glb_path);
    let phys_root = glb_json_root(&fs::read(rigged).expect("read physics glb"));
    let ext_used: Vec<&str> = phys_root["extensionsUsed"].as_array().expect("extensionsUsed").iter().filter_map(Value::as_str).collect();
    assert!(ext_used.contains(&"T2A_physics"));
    assert!(!phys_root["extensions"]["T2A_physics"]["springs"].as_array().expect("springs").is_empty());

    for target in [EngineTarget::CanonicalGlb, EngineTarget::Web, EngineTarget::Unity, EngineTarget::Godot, EngineTarget::Ue5, EngineTarget::Roblox] {
        let p = report.engine_bundle_paths.get(&target).unwrap_or_else(|| panic!("missing target {target:?}"));
        assert!(p.is_file(), "missing bundle for {target:?}: {}", p.display());
    }
    let roblox_glb = fs::read(report.engine_bundle_paths.get(&EngineTarget::Roblox).expect("roblox")).expect("read roblox glb");
    let roblox_scene = load_glb_bytes(&roblox_glb).expect("load roblox glb");
    assert!(roblox_scene.primitives.iter().all(|p| p.indices.len() / 3 <= 20_000), "Roblox MeshPart > 20k tris");

    let vrm_rep = report.vrm_report.as_ref().expect("vrm report");
    assert!(vrm_rep.valid && vrm_rep.required_bones_present && !vrm_rep.has_meshopt_compression && vrm_rep.has_t2a_physics);
    assert_eq!(report.nedo_penetrations, Some(0));
    let nedo_json: Value = serde_json::from_str(&fs::read_to_string(report.nedo_payload_path.as_ref().expect("nedo")).expect("read")).expect("json");
    assert_eq!(nedo_json["meshName"].as_str(), Some("asymmetric_pleated_skirt"));
    assert!(nedo_json["particleCount"].as_u64().unwrap_or(0) >= 500, "expected real garment mesh >= 500 particles, got {}", nedo_json["particleCount"]);

    let canon_bytes = fs::read(&report.canonical_glb_path).expect("canonical glb");
    let mut tampered = extract_glb_garment(&canon_bytes, &spec).expect("extract garment");
    let center = tampered.positions.iter().fold([0.0f32; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]).map(|v| v / tampered.positions.len() as f32);
    tampered.colliders.push(BodyCollider::capsule("Col_Sabotage", [center[0], center[1] - 0.1, center[2]], [center[0], center[1] + 0.1, center[2]], 0.45));
    assert!(simulate_nedo_on_garment(&tampered, &spec, 4, None).is_err(), "penetrating collider must fail NeDO cleanly");

    let manifest: Value = serde_json::from_str(&fs::read_to_string(out_dir.join("manifest.json")).expect("manifest")).expect("json");
    let m_files: BTreeSet<String> = manifest["files"].as_array().expect("files").iter().filter_map(|e| e["relativePath"].as_str().map(String::from)).collect();
    let zip_file = fs::File::open(out_dir.join("asset-bundle.zip")).expect("open zip");
    let mut archive = zip::ZipArchive::new(zip_file).expect("parse zip");
    let z_files: BTreeSet<String> = (0..archive.len()).map(|i| archive.by_index(i).expect("entry").name().expect("name").into_owned()).collect();
    for required in [
        "canonical/asset.glb", "canonical/asset_physics.glb", "vrm/character.vrm",
        "physics/tiny_nedo_webgpu.json", "physics/nedo_report.json",
        "turnaround/turnaround_sheet.png", "flagship_report.json",
    ] {
        assert!(m_files.contains(required), "manifest.json missing {required}");
        assert!(z_files.contains(required), "asset-bundle.zip missing {required}");
    }
    assert!(z_files.contains("manifest.json"));
    assert!(z_files.iter().filter(|p| p.starts_with("physics-packs/")).count() >= 6);
    assert!(z_files.iter().any(|p| p.starts_with("presets/roblox/")));
    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn realistic_atelier_glb_diagnostics_match_real_eye_bone_within_1mm() {
    let out_dir = unique_temp_dir("realistic-diag");
    let spec = interpret_flagship("realistic atelier character");
    let req = FlagshipRunRequest {
        spec: spec.clone(), detailed: false, out_dir: out_dir.clone(),
        resolution: TextureResolution::Res512, ssaa: SsaaFactor::X1,
        targets: vec![EngineTarget::CanonicalGlb], export_vrm: false, export_physics_packs: false,
        export_rigged_glb: false, run_nedo_drape: true, render_turnaround: false,
        enable_blender: false, run_parity_qa: false, bake_ao: false, capture_res: 256,
    };
    let report = run_flagship_pipeline(req).await.expect("realistic pipeline");
    assert_eq!(report.bone_count, 104);
    assert_eq!(report.nedo_penetrations, Some(0));
    let glb_bytes = fs::read(&report.canonical_glb_path).expect("read glb");
    let scene = load_glb_bytes(&glb_bytes).expect("load glb");
    let diag = extract_glb_diagnostics(&glb_bytes, &spec).expect("diagnostics");
    let left_eye_cm = f64::from(scene.bone_world_positions["LeftEye"][1] - diag.body_min_y) * 100.0;
    let eyeline = diag.landmarks.iter().find(|l| l.label == "Eyeline").expect("Eyeline landmark");
    let eyeline_cm = diag.height_cm * eyeline.height_fraction;
    assert!((eyeline_cm - left_eye_cm).abs() < 0.1, "Eyeline {eyeline_cm:.3}cm diverged from GLB LeftEye {left_eye_cm:.3}cm");
    let _ = fs::remove_dir_all(&out_dir);
}
