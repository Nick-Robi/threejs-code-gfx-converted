mod common {
    pub mod cube;
    pub mod glb_json;
    pub mod pbr_material;
    pub mod png;
    pub mod skeleton;
    pub mod temp;
}

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use gltf::binary::Glb;
use image::{Rgba, RgbaImage};
use serde_json::Value;
use t2a_export::{
    build_gltfpack_args, discover_gltfpack, optimize_glb_images_with_budget, run_gltfpack_preset,
    write_canonical_glb, CanonicalGlbInput, GlbImageBudget, GltfpackOptions,
};
use t2a_types::{BakeChannelKind, EngineTarget};

use common::cube::make_watertight_cube_submesh;
use common::glb_json::{glb_json, material_named};
use common::pbr_material::make_baked_pbr_material;
use common::png::encode_rgba_png;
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

fn saturated_stripes() -> RgbaImage {
    RgbaImage::from_fn(64, 64, |x, y| {
        if (x + y / 8) % 2 == 0 {
            Rgba([255, 16, 16, 255])
        } else {
            Rgba([0, 224, 255, 255])
        }
    })
}

fn write_fixture(dir: &Path) -> PathBuf {
    let mut body = make_baked_pbr_material("body", "striped_enamel_panel", false);
    body.textures_by_channel
        .insert(BakeChannelKind::BaseColor, encode_rgba_png(&saturated_stripes()));
    let mut panel = make_watertight_cube_submesh("cube_a", "body", false);
    for (i, p) in panel.positions.iter_mut().enumerate() {
        *p = *p * 0.618_034 + 0.000_43 * ((i % 3) as f32 + 1.0);
    }
    let skel = make_test_skeleton();
    let canonical = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "LosslessPreset",
        submeshes: &[panel],
        materials: &[body],
        skeleton: &skel,
        generator: None,
        include_source_uv: false,
    })
    .expect("write canonical");
    let path = dir.join("canonical.glb");
    fs::write(&path, &canonical.bytes).expect("write fixture");
    path
}

fn run_preset(dir: &Path, canonical: &Path, target: EngineTarget) -> Vec<u8> {
    let capped = dir.join(format!("capped_{target:?}.glb"));
    optimize_glb_images_with_budget(canonical, &capped, GlbImageBudget::for_target(target)).expect("budget");
    let out = dir.join(format!("preset_{target:?}.glb"));
    let opts = GltfpackOptions { web_max_texture_size: Some(2048), ..Default::default() };
    run_gltfpack_preset(target, &capped, &out, &opts).unwrap_or_else(|err| panic!("{target:?}: {err}"));
    fs::read(out).expect("read preset")
}

fn base_color_image_bytes(glb_bytes: &[u8], material: &str) -> Vec<u8> {
    let root = glb_json(glb_bytes);
    let tex_idx = material_named(&root, material)["pbrMetallicRoughness"]["baseColorTexture"]["index"]
        .as_u64()
        .expect("baseColorTexture") as usize;
    let tex = &root["textures"][tex_idx];
    let source = tex["source"]
        .as_u64()
        .unwrap_or_else(|| panic!("baseColor texture needs a non-core codec: {tex}")) as usize;
    let bv = &root["bufferViews"][root["images"][source]["bufferView"].as_u64().unwrap() as usize];
    let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
    let len = bv["byteLength"].as_u64().unwrap() as usize;
    let glb = Glb::from_slice(glb_bytes).expect("glb");
    glb.bin.as_deref().expect("bin")[off..off + len].to_vec()
}

fn position_accessors(root: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    for mesh in root["meshes"].as_array().expect("meshes") {
        for prim in mesh["primitives"].as_array().expect("primitives") {
            let idx = prim["attributes"]["POSITION"].as_u64().expect("POSITION") as usize;
            out.push(&root["accessors"][idx]);
        }
    }
    out
}

fn position_bits(glb_bytes: &[u8]) -> BTreeSet<[u32; 3]> {
    let root = glb_json(glb_bytes);
    let glb = Glb::from_slice(glb_bytes).expect("glb");
    let bin = glb.bin.as_deref().expect("bin");
    let mut set = BTreeSet::new();
    for acc in position_accessors(&root) {
        assert_eq!(acc["componentType"], 5126, "positions must stay float: {acc}");
        let bv = &root["bufferViews"][acc["bufferView"].as_u64().unwrap() as usize];
        let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = bv["byteStride"].as_u64().unwrap_or(12) as usize;
        for i in 0..acc["count"].as_u64().unwrap() as usize {
            let p = base + i * stride;
            let word = |k: usize| u32::from_le_bytes(bin[p + k * 4..p + k * 4 + 4].try_into().unwrap());
            set.insert([word(0), word(1), word(2)]);
        }
    }
    set
}

fn bounds_bits(glb_bytes: &[u8]) -> Vec<Vec<u32>> {
    let root = glb_json(glb_bytes);
    let mut out = Vec::new();
    for acc in position_accessors(&root) {
        for key in ["min", "max"] {
            let row = acc[key].as_array().expect("bounds");
            out.push(row.iter().map(|v| (v.as_f64().unwrap() as f32).to_bits()).collect());
        }
    }
    out.sort();
    out
}

#[test]
fn web_args_keep_base_color_lossless_and_reject_lossy_color_codecs() {
    let args = build_gltfpack_args(EngineTarget::Web, &GltfpackOptions::default()).expect("web args");
    assert!(!args.iter().any(|a| a == "-tw" || a == "-tc"), "{args:?}");
    assert!(args.windows(2).any(|w| w == ["-tu", "normal,attrib"]), "{args:?}");
    for extra in [vec!["-tw", "color"], vec!["-tw"], vec!["-tc", "color,normal"], vec!["-tc"]] {
        let opts = GltfpackOptions {
            extra_args: extra.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        assert!(build_gltfpack_args(EngineTarget::Web, &opts).is_err(), "{extra:?} must be rejected");
    }
}

#[test]
fn every_gltfpack_preset_disables_quantization() {
    for target in GLTFPACK_TARGETS {
        let args = build_gltfpack_args(target, &GltfpackOptions::default()).expect("args");
        assert!(args.iter().any(|a| a == "-noq"), "{target:?} must pass -noq: {args:?}");
        assert!(!args.iter().any(|a| a == "-vp" || a == "-vt"), "{target:?}: {args:?}");
    }
}

#[test]
fn web_preset_base_color_pixels_are_bit_exact() {
    assert!(discover_gltfpack(None).is_some(), "local gltfpack 1.3 must be installed");
    let dir = fresh_temp_dir("preset_lossless_color");
    let canonical = write_fixture(&dir);
    let web = run_preset(&dir, &canonical, EngineTarget::Web);
    let raw = base_color_image_bytes(&web, "striped_enamel_panel");
    assert!(raw.starts_with(b"\x89PNG"), "web baseColor must stay PNG, got {:?}", &raw[..12]);
    let decoded = image::load_from_memory(&raw).expect("decode").to_rgba8();
    assert_eq!(decoded, saturated_stripes(), "web baseColor pixels changed");
    let root = glb_json(&web);
    let used = root["extensionsUsed"].as_array().cloned().unwrap_or_default();
    assert!(!used.iter().any(|e| e == "EXT_texture_webp"), "{used:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unity_and_web_presets_keep_canonical_positions_bit_exact() {
    assert!(discover_gltfpack(None).is_some(), "local gltfpack 1.3 must be installed");
    let dir = fresh_temp_dir("preset_exact_positions");
    let canonical = write_fixture(&dir);
    let source = fs::read(&canonical).unwrap();

    let unity = run_preset(&dir, &canonical, EngineTarget::Unity);
    assert_eq!(position_bits(&unity), position_bits(&source), "Unity positions moved");

    for target in [EngineTarget::Unity, EngineTarget::Web] {
        let packed = run_preset(&dir, &canonical, target);
        let root = glb_json(&packed);
        let used = root["extensionsUsed"].as_array().cloned().unwrap_or_default();
        assert!(!used.iter().any(|e| e == "KHR_mesh_quantization"), "{target:?}: {used:?}");
        for acc in position_accessors(&root) {
            assert_eq!(acc["componentType"], 5126, "{target:?} positions must stay float");
        }
        assert_eq!(bounds_bits(&packed), bounds_bits(&source), "{target:?} position bounds moved");
    }
    let _ = fs::remove_dir_all(&dir);
}
