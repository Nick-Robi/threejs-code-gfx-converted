mod common {
    pub mod cube;
    pub mod glb_json;
    pub mod glb_patch;
    pub mod pbr_material;
    pub mod png;
    pub mod skeleton;
    pub mod temp;
}

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use t2a_export::{
    build_gltfpack_args, discover_gltfpack, optimize_glb_images_with_budget, run_gltfpack_preset,
    write_canonical_glb, CanonicalGlbInput, GlbImageBudget, GltfpackOptions,
};
use t2a_types::{EngineTarget, MaterialAlphaMode};

use common::cube::make_watertight_cube_submesh;
use common::glb_json::{glb_json, material_named};
use common::glb_patch::patch_glb_json;
use common::pbr_material::make_baked_pbr_material;
use common::skeleton::make_test_skeleton;
use common::temp::fresh_temp_dir;

const GLTFPACK_TARGETS: [EngineTarget; 6] = [
    EngineTarget::Web,
    EngineTarget::R3f,
    EngineTarget::Unity,
    EngineTarget::Godot,
    EngineTarget::Ue5,
    EngineTarget::Roblox,
];

fn view_shading_extras() -> Value {
    json!({ "t2aViewShading": { "fresnelPower": 2.5, "rimColor": [0.1, 0.2, 0.3], "mode": "rim" } })
}

fn write_alpha_fixture(dir: &Path) -> PathBuf {
    let mut glass = make_baked_pbr_material("glass", "lantern_glass_chamber", true);
    glass.material_ir.alpha_mode = MaterialAlphaMode::Blend;
    glass.material_ir.double_sided = true;
    let mut leaf = make_baked_pbr_material("leaf", "leaf_cutout", false);
    leaf.material_ir.alpha_mode = MaterialAlphaMode::Mask;
    leaf.material_ir.alpha_cutoff = 0.3;
    let body = make_baked_pbr_material("body", "brass_body", false);
    let skel = make_test_skeleton();
    let canonical = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "AlphaFidelity",
        submeshes: &[
            make_watertight_cube_submesh("cube_a", "glass", false),
            make_watertight_cube_submesh("cube_b", "leaf", false),
            make_watertight_cube_submesh("cube_c", "body", false),
        ],
        materials: &[glass, leaf, body],
        skeleton: &skel,
        generator: None,
        include_source_uv: false,
    })
    .expect("write canonical");
    let with_extras = patch_glb_json(&canonical.bytes, |root| {
        let mats = root["materials"].as_array_mut().expect("materials");
        for mat in mats.iter_mut() {
            if mat["name"].as_str() == Some("lantern_glass_chamber") {
                mat["extras"] = view_shading_extras();
            }
        }
    });
    let path = dir.join("canonical.glb");
    fs::write(&path, with_extras).expect("write canonical fixture");
    path
}

fn close(value: &Value, want: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - want).abs() < 1.0e-5)
}

#[test]
fn every_gltfpack_preset_keeps_extras_flag() {
    for target in GLTFPACK_TARGETS {
        let args = build_gltfpack_args(target, &GltfpackOptions::default()).expect("args");
        for flag in ["-ke", "-km", "-kn"] {
            assert!(args.iter().any(|a| a == flag), "{target:?} preset lost {flag}: {args:?}");
        }
    }
}

#[test]
fn gltfpack_presets_preserve_alpha_mode_transmission_and_extras() {
    assert!(discover_gltfpack(None).is_some(), "local gltfpack 1.3 must be installed");
    let dir = fresh_temp_dir("preset_material_fidelity");
    let canonical = write_alpha_fixture(&dir);
    let src = glb_json(&fs::read(&canonical).unwrap());
    assert_eq!(material_named(&src, "lantern_glass_chamber")["alphaMode"], "BLEND");

    for target in GLTFPACK_TARGETS {
        let capped = dir.join(format!("capped_{target:?}.glb"));
        optimize_glb_images_with_budget(&canonical, &capped, GlbImageBudget::for_target(target))
            .expect("image budget");
        let out = dir.join(format!("preset_{target:?}.glb"));
        run_gltfpack_preset(target, &capped, &out, &GltfpackOptions::default())
            .unwrap_or_else(|err| panic!("{target:?} gltfpack: {err}"));
        let packed = glb_json(&fs::read(&out).unwrap());

        let glass = material_named(&packed, "lantern_glass_chamber");
        assert_eq!(glass["alphaMode"], "BLEND", "{target:?} glass alphaMode");
        assert_eq!(glass["doubleSided"], true, "{target:?} glass doubleSided");
        assert_eq!(glass["extras"], view_shading_extras(), "{target:?} glass extras");
        let ext = &glass["extensions"];
        assert!(
            close(&ext["KHR_materials_transmission"]["transmissionFactor"], 0.65),
            "{target:?} transmission: {ext}"
        );
        assert!(close(&ext["KHR_materials_ior"]["ior"], 1.33), "{target:?} ior: {ext}");
        assert!(
            close(&ext["KHR_materials_emissive_strength"]["emissiveStrength"], 3.5),
            "{target:?} emissive strength: {ext}"
        );
        assert!(
            close(&ext["KHR_materials_clearcoat"]["clearcoatFactor"], 0.9),
            "{target:?} clearcoat: {ext}"
        );

        let leaf = material_named(&packed, "leaf_cutout");
        assert_eq!(leaf["alphaMode"], "MASK", "{target:?} leaf alphaMode");
        assert!(close(&leaf["alphaCutoff"], 0.3), "{target:?} leaf alphaCutoff: {leaf}");

        let body = material_named(&packed, "brass_body");
        assert!(
            body.get("alphaMode").is_none_or(|m| m == "OPAQUE"),
            "{target:?} opaque body gained alphaMode: {body}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
