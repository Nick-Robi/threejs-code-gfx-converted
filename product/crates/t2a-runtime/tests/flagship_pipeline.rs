use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use t2a_ir::flagship::interpret_flagship;
use t2a_runtime::{
    build_character_physics_for_spec, run_flagship_pipeline, run_nedo_drape_for_spec,
    FlagshipRunRequest,
};
use t2a_types::{EngineTarget, NedoFabricPreset, SsaaFactor, TextureResolution};

fn unique_temp_dir(tag: &str) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("t2a-flagship-{tag}-{}-{ts}", std::process::id()))
}

#[test]
fn character_physics_ir_matches_flagship_spec() {
    let anime = interpret_flagship(
        "anime vanguard heroine with twin tails, trench coat, katana, silk pleated skirt, sunset lighting",
    );
    let phys = build_character_physics_for_spec(&anime);
    assert_eq!(phys.lighting_mood.name, "sunset");
    assert!(phys.springs.iter().any(|s| s.name == "Hair_Bangs"));
    assert!(phys.springs.iter().any(|s| s.name == "Hair_Tail_L"));
    assert!(phys.springs.iter().any(|s| s.name == "Hair_Tail_R"));
    assert!(phys.springs.iter().any(|s| s.name == "Skirt_F"));
    assert!(phys.springs.iter().any(|s| s.name == "CoatTail_L"));
    assert_eq!(phys.colliders.len(), 7);
    assert!(phys.collider_groups.contains_key("head"));
    assert!(phys.collider_groups.contains_key("lower_body"));
    assert!(phys.collider_groups.contains_key("torso"));
    assert_eq!(phys.jiggle_zones.len(), 6);
    assert!(phys.mtoon_profiles.iter().all(|m| m.shading_toony >= 0.85 && m.outline_width > 0.0));
    assert!(phys.wardrobe.zones.iter().any(|z| z.mesh_name == "T2A_Part_Outerwear"));
    assert!(phys.wardrobe.zones.iter().any(|z| z.mesh_name == "T2A_Part_Accessory"));

    let realistic = interpret_flagship("realistic 180cm atelier character with blazer and slacks");
    let real_phys = build_character_physics_for_spec(&realistic);
    assert!(real_phys.mtoon_profiles.iter().all(|m| m.outline_width == 0.0 && m.shading_toony <= 0.3));
}

#[test]
fn nedo_drape_zero_penetrations_and_writes_payload() {
    let out_dir = unique_temp_dir("nedo");
    for (prompt, expected) in [
        ("anime girl in pleated skirt", NedoFabricPreset::Pleated),
        ("shrine maiden in silk skirt", NedoFabricPreset::Silk),
    ] {
        let spec = interpret_flagship(prompt);
        let run_dir = out_dir.join(format!("{expected:?}"));
        let outcome = run_nedo_drape_for_spec(&spec, &run_dir).expect("nedo drape");
        assert_eq!(outcome.fabric, expected);
        assert_eq!(outcome.penetrations, 0);
        assert!(outcome.all_finite);
        assert!(outcome.particle_count > 0);
        assert!(outcome.welded_seams > 0);
        let report_path = outcome.report_path.as_ref().expect("report path");
        let payload_path = outcome.payload_path.as_ref().expect("payload path");
        assert!(report_path.is_file());
        assert!(payload_path.is_file());
        let report_json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(report_path).expect("read report")).expect("json");
        assert_eq!(report_json["penetrations"], 0);
        let payload_json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(payload_path).expect("read payload")).expect("json");
        assert_eq!(payload_json["particleCount"].as_u64(), Some(u64::from(outcome.particle_count)));
    }
    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn zero_blender_flagship_pipeline_character_end_to_end() {
    let out_dir = unique_temp_dir("e2e");
    let spec = interpret_flagship("anime vanguard heroine with twin tails and pleated skirt");
    let req = FlagshipRunRequest {
        spec,
        detailed: false,
        out_dir: out_dir.clone(),
        resolution: TextureResolution::Res512,
        ssaa: SsaaFactor::X1,
        targets: vec![EngineTarget::CanonicalGlb],
        export_vrm: true,
        export_physics_packs: true,
        export_rigged_glb: true,
        run_nedo_drape: true,
        render_turnaround: true,
        enable_blender: false,
        run_parity_qa: false,
        bake_ao: false,
        capture_res: 256,
    };
    let report = run_flagship_pipeline(req).await.expect("flagship pipeline");
    assert!(!report.used_blender);
    assert_eq!(report.category, "character");
    assert!(report.spec_path.is_file());
    assert!(report.concept_path.is_file());
    assert!(report.model_path.is_file());
    assert!(report.canonical_glb_path.is_file());
    assert!(report.rigged_glb_path.as_ref().is_some_and(|p| p.is_file()));
    assert!(report.triangle_count > 0);
    assert!(report.material_count > 0);

    let vrm_path = report.vrm_path.as_ref().expect("vrm path");
    assert!(vrm_path.is_file());
    let vrm_bytes = fs::read(vrm_path).expect("read vrm");
    assert!(vrm_bytes.starts_with(b"glTF"));
    assert_eq!(report.vrm_valid, Some(true));
    let vrm_rep = report.vrm_report.as_ref().expect("vrm report");
    assert!(vrm_rep.valid);
    assert!(vrm_rep.required_bones_present);
    assert!(!vrm_rep.has_meshopt_compression);
    assert!(vrm_rep.has_t2a_physics);
    assert!(vrm_rep.spring_chain_count > 0);

    assert_eq!(report.nedo_penetrations, Some(0));
    assert!(report.nedo_payload_path.as_ref().is_some_and(|p| p.is_file()));
    assert!(report.nedo_report_path.as_ref().is_some_and(|p| p.is_file()));

    assert_eq!(report.physics_pack_files.len(), 6);
    for file in &report.physics_pack_files {
        assert!(file.is_file(), "missing physics pack file {}", file.display());
    }

    let sheet_path = report.turnaround_sheet_path.as_ref().expect("turnaround sheet");
    assert!(sheet_path.is_file());
    let sheet_bytes = fs::read(sheet_path).expect("read turnaround");
    assert!(sheet_bytes.starts_with(&[0x89, b'P', b'N', b'G']));

    let report_file = out_dir.join("flagship_report.json");
    assert!(report_file.is_file());
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report_file).expect("read report")).expect("json");
    assert_eq!(parsed["usedBlender"], false);
    assert_eq!(parsed["vrmValid"], true);
    assert_eq!(parsed["nedoPenetrations"], 0);

    let _ = fs::remove_dir_all(&out_dir);
}
