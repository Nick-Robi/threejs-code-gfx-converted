use std::env;
use std::fs;
use std::path::PathBuf;

use t2a_export::{
    optimize_glb_images_with_budget, run_gltfpack_preset, GlbImageBudget, GltfpackOptions,
};
use t2a_types::EngineTarget;

fn preset_file(target: EngineTarget) -> Option<&'static str> {
    match target {
        EngineTarget::Web => Some("web/asset_web.glb"),
        EngineTarget::R3f => Some("r3f/asset_r3f.glb"),
        EngineTarget::Unity => Some("unity/asset_unity_gltfast.glb"),
        EngineTarget::Godot => Some("godot/asset_godot.glb"),
        EngineTarget::Ue5 => Some("ue5/asset_ue5_interchange.glb"),
        EngineTarget::Roblox => Some("roblox/asset_roblox_opt.glb"),
        EngineTarget::CanonicalGlb | EngineTarget::Usdz => None,
    }
}

fn parse_target(name: &str) -> EngineTarget {
    match name.trim() {
        "web" => EngineTarget::Web,
        "r3f" => EngineTarget::R3f,
        "unity" => EngineTarget::Unity,
        "godot" => EngineTarget::Godot,
        "ue5" => EngineTarget::Ue5,
        "roblox" => EngineTarget::Roblox,
        other => panic!("unknown preset target '{other}'"),
    }
}

#[test]
#[ignore = "export-stage driver: set T2A_PRESET_REGEN_SOURCE and T2A_PRESET_REGEN_OUT"]
fn regenerate_gltfpack_presets_from_existing_glb() {
    let source = PathBuf::from(env::var("T2A_PRESET_REGEN_SOURCE").expect("T2A_PRESET_REGEN_SOURCE"));
    let out_root = PathBuf::from(env::var("T2A_PRESET_REGEN_OUT").expect("T2A_PRESET_REGEN_OUT"));
    let targets = env::var("T2A_PRESET_REGEN_TARGETS").unwrap_or_else(|_| "web,r3f,unity,godot,ue5".to_string());
    let capped_dir = out_root.join("_capped");
    fs::create_dir_all(&capped_dir).expect("capped dir");
    let options = GltfpackOptions { web_max_texture_size: Some(2048), ..Default::default() };
    for target in targets.split(',').map(parse_target) {
        let rel = preset_file(target).expect("gltfpack preset target");
        let capped = capped_dir.join(format!("{target:?}.glb"));
        let report = optimize_glb_images_with_budget(&source, &capped, GlbImageBudget::for_target(target))
            .expect("image budget");
        let run = run_gltfpack_preset(target, &capped, &out_root.join(rel), &options).expect("gltfpack preset");
        println!(
            "{target:?}: capped {} -> {} bytes, preset {} bytes, args {:?}, fallback {}",
            report.input_bytes, report.output_bytes, run.output_bytes, run.args_used, run.fallback_used
        );
    }
}
