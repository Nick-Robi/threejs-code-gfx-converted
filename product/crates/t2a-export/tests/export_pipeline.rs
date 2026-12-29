mod common;

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::Path;

use glam::Vec3;
use image::{Rgba, RgbaImage};
use t2a_export::{
    build_and_write_manifest, build_gltfpack_args, build_headless_recipe, discover_blender,
    discover_gltfpack, guard_reject_vrm, needs_long_path_staging, pack_roblox_textures,
    pack_ue5_textures, pack_unity_textures, package_deterministic_zip, plan_export_partitions,
    render_reproduce_ps1, render_reproduce_sh, run_blender_asset_audit,
    run_blender_convert_engines, run_gltfpack_preset, spine_sample_frame_quat,
    validate_gltfpack_args, write_canonical_glb, write_canonical_glb_to_file, write_recipe_bundle,
    BlenderAuditRequest, BlenderBridgeConfig, BlenderConvertRequest, BundleManifestInput,
    CanonicalGlbInput, GltfpackOptions, RecipeBuildInput,
};
use t2a_types::{
    BakeChannelKind, ConversionOptions, EngineTarget, RendererMode, SourceInputKind,
};
use zip::ZipArchive;

use common::{
    compose_gltf_world_matrices, encode_rgba_png, encode_solid_png, fresh_temp_dir,
    make_baked_pbr_material, make_test_skeleton, make_unbaked_unlit_material,
    make_watertight_cube_submesh,
};

#[test]
fn canonical_glb_roundtrip_skeleton_tangents_extensions_and_color0_stripping() {
    let sub_baked = make_watertight_cube_submesh("cube_a", "mat_baked", true);
    let mut sub_unbaked = make_watertight_cube_submesh("cube_b", "mat_unbaked", true);
    sub_unbaked.positions.splice(0..0, [0.0, 0.0, 0.0]);
    sub_unbaked.normals.splice(0..0, [0.0, 1.0, 0.0]);
    sub_unbaked.bake_uvs.splice(0..0, [0.0, 0.0]);
    sub_unbaked.source_uvs.as_mut().unwrap().splice(0..0, [0.0, 0.0]);
    sub_unbaked.tangents.as_mut().unwrap().splice(0..0, [1.0, 0.0, 0.0, 1.0]);
    sub_unbaked.colors.as_mut().unwrap().splice(0..0, [1.0, 1.0, 1.0, 1.0]);
    for idx in &mut sub_unbaked.indices { *idx += 1; }
    let mut mat_baked = make_baked_pbr_material("mat_baked", "PaintedMetal", true);
    mat_baked.material_ir.synthetic_ao_baked = true;
    let mut mat_unbaked = make_unbaked_unlit_material("mat_unbaked", "VertexColorUnlit");
    mat_unbaked.material_ir.extensions.specular_factor = Some(2.4);
    let skeleton = make_test_skeleton();

    let out = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "TestCube",
        submeshes: &[sub_baked, sub_unbaked],
        materials: &[mat_baked, mat_unbaked],
        skeleton: &skeleton,
        generator: None,
        include_source_uv: true,
    })
    .expect("write canonical glb");

    assert!(out.validation.valid && out.validation.has_glb_magic && out.validation.gltf_version == 2);
    assert!(out.validation.has_tangents_on_all_primitives && out.validation.has_skeleton_extras);
    assert_eq!(out.validation.nan_count, 0);

    let doc = gltf::Gltf::from_slice(&out.bytes).expect("parse emitted glb");
    let meshes: Vec<_> = doc.meshes().collect();
    assert_eq!(meshes.len(), 2);

    let prim_baked = meshes[0].primitives().next().expect("prim 0");
    for sem in [
        gltf::Semantic::Positions, gltf::Semantic::Normals, gltf::Semantic::Tangents,
        gltf::Semantic::TexCoords(0), gltf::Semantic::TexCoords(1),
    ] {
        assert!(prim_baked.get(&sem).is_some(), "missing {sem:?}");
    }
    assert!(prim_baked.get(&gltf::Semantic::Colors(0)).is_none());

    let prim_unbaked = meshes[1].primitives().next().expect("prim 1");
    assert!(prim_unbaked.get(&gltf::Semantic::Colors(0)).is_some());
    assert_eq!(prim_unbaked.indices().unwrap().min(), Some(serde_json::json!([1])));
    assert_eq!(prim_unbaked.indices().unwrap().max(), Some(serde_json::json!([24])));

    let raw_glb = gltf::binary::Glb::from_slice(&out.bytes).unwrap();
    let glb_json: serde_json::Value = serde_json::from_slice(&raw_glb.json).unwrap();
    let m0_ext = &glb_json["materials"][0]["extensions"];
    assert_eq!(m0_ext["KHR_materials_specular"]["specularFactor"], 1.0);
    assert_eq!(m0_ext["KHR_materials_specular"]["specularColorFactor"], serde_json::json!([1.0, 1.0, 1.0]));
    assert_eq!(m0_ext["KHR_materials_sheen"]["sheenColorFactor"], serde_json::json!([1.0, 1.0, 1.0]));
    assert_eq!(m0_ext["KHR_materials_anisotropy"]["anisotropyStrength"], 1.0);
    assert_eq!(glb_json["materials"][0]["extras"]["three2assetSyntheticAo"], true);
    assert_eq!(glb_json["materials"][1]["extensions"]["KHR_materials_specular"]["specularFactor"], 1.0);

    let pbr = doc.materials().next().expect("mat 0").pbr_metallic_roughness();
    assert_eq!((pbr.base_color_factor(), pbr.metallic_factor(), pbr.roughness_factor()), ([1.0, 1.0, 1.0, 1.0], 1.0, 1.0));

    let exts: HashSet<_> = doc.extensions_used().collect();
    for expected in [
        "KHR_materials_unlit", "KHR_materials_emissive_strength", "KHR_materials_ior",
        "KHR_materials_transmission", "KHR_materials_volume", "KHR_materials_specular",
        "KHR_materials_clearcoat", "KHR_materials_dispersion", "KHR_materials_sheen",
        "KHR_materials_anisotropy",
    ] {
        assert!(exts.contains(expected), "missing extension {expected}");
    }

    let worlds = compose_gltf_world_matrices(&doc);
    let assert_pos = |name: &str, expected: [f32; 3]| {
        let got = worlds[name].w_axis.truncate();
        assert!((got - Vec3::from_array(expected)).length() < 1e-4, "{name}: {got:?} != {expected:?}");
    };
    assert_pos("HierarchyParent", [2.0, 0.5, -1.0]);
    assert_pos("HierarchyChild", [2.0, 2.5, -1.0]);
    assert_pos("JointRoot", [0.0, 0.2, 0.0]);
    assert_pos("JointMid", [0.0, 1.0, 0.5]);
    assert_pos("Spine_spine_0_00", [2.0, 0.5, -1.0]);
    assert_pos("Spine_spine_0_01", [2.5, 1.5, -0.5]);

    for (idx, sample) in skeleton.primitive_spines[0].samples.iter().enumerate() {
        let name = format!("Spine_spine_0_{idx:02}");
        let (_, rot, _) = worlds[&name].to_scale_rotation_translation();
        assert!(rot.dot(spine_sample_frame_quat(sample)).abs() > 0.999);
    }
    let child_t = doc.nodes().find(|n| n.name() == Some("HierarchyChild")).unwrap().transform().decomposed().0;
    assert!((Vec3::from_array(child_t) - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-4);
    let joint_t = doc.nodes().find(|n| n.name() == Some("JointMid")).unwrap().transform().decomposed().0;
    assert!((Vec3::from_array(joint_t) - Vec3::new(0.0, 0.8, 0.5)).length() < 1e-4);
}

#[test]
fn channel_packer_ue5_unity_and_roblox_pixel_accuracy() {
    let dir = fresh_temp_dir("packer");
    let mut mat = make_baked_pbr_material("m1", "Armor Plate!", true);
    mat.textures_by_channel.insert(BakeChannelKind::BaseColor, encode_solid_png(8, 8, [120, 140, 160, 255]));
    mat.textures_by_channel.insert(BakeChannelKind::Normal, encode_solid_png(8, 8, [64, 190, 250, 255]));
    mat.textures_by_channel.insert(BakeChannelKind::Orm, encode_solid_png(8, 8, [200, 70, 220, 255]));
    mat.textures_by_channel.insert(BakeChannelKind::Emissive, encode_solid_png(8, 8, [255, 100, 50, 255]));

    let ue5_dir = dir.join("ue5");
    let ue5 = pack_ue5_textures(std::slice::from_ref(&mat), &ue5_dir).expect("pack ue5");
    assert_eq!(image::open(ue5_dir.join(&ue5.materials["Armor_Plate"]["normal_dx"])).unwrap().to_rgba8().get_pixel(0, 0).0, [64, 65, 250, 255]);
    assert_eq!(image::open(ue5_dir.join(&ue5.materials["Armor_Plate"]["orm"])).unwrap().to_rgba8().get_pixel(0, 0).0, [200, 70, 220, 255]);
    let ue5_py = fs::read_to_string(&ue5.import_script).unwrap();
    assert!(ue5_py.contains("TC_MASKS") && ue5_py.contains("TC_NORMALMAP"));

    let unity_dir = dir.join("unity");
    let unity = pack_unity_textures(std::slice::from_ref(&mat), &unity_dir).expect("pack unity");
    assert_eq!(image::open(unity_dir.join(&unity.materials["Armor_Plate"]["normal_gl"])).unwrap().to_rgba8().get_pixel(0, 0).0, [64, 190, 250, 255]);
    assert_eq!(image::open(unity_dir.join(&unity.materials["Armor_Plate"]["urp_metallic_smoothness"])).unwrap().to_rgba8().get_pixel(0, 0).0, [220, 220, 220, 185]);
    assert_eq!(image::open(unity_dir.join(&unity.materials["Armor_Plate"]["hdrp_mask_map"])).unwrap().to_rgba8().get_pixel(0, 0).0, [220, 200, 0, 185]);
    let cs = fs::read_to_string(&unity.postprocessor_script).unwrap();
    for kw in ["Regex.Replace", "_NORMALMAP", "_METALLICSPECGLOSSMAP", "_MASKMAP", "_EMISSION"] {
        assert!(cs.contains(kw), "Unity postprocessor missing {kw}");
    }

    let hi_img = RgbaImage::from_pixel(2048, 2048, Rgba([100, 150, 200, 255]));
    let mut rbx_mat = mat.clone();
    rbx_mat.textures_by_channel.insert(BakeChannelKind::BaseColor, encode_rgba_png(&hi_img));
    let sub_ok = make_watertight_cube_submesh("cube", "m1", false);
    let rbx_dir = dir.join("roblox");
    let rbx = pack_roblox_textures(&[rbx_mat.clone()], &[sub_ok], &rbx_dir, 1024).expect("pack roblox");
    assert_eq!(rbx.materials["Armor_Plate"].resolution, [1024, 1024]);
    let rbx_col = image::open(rbx_dir.join(&rbx.materials["Armor_Plate"].color_map)).unwrap().to_rgba8();
    assert_eq!(rbx_col.dimensions(), (1024, 1024));
    assert_eq!(rbx_col.get_pixel(512, 512).0, [100, 150, 200, 255]);

    let mut sub_oob = make_watertight_cube_submesh("cube_oob", "m1", false);
    sub_oob.bake_uvs[0] = 1.4;
    assert!(pack_roblox_textures(&[rbx_mat], &[sub_oob], &dir.join("roblox_oob"), 1024).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn gltfpack_real_presets_guards_and_long_path_staging() {
    let dir = fresh_temp_dir("gltfpack");
    assert!(guard_reject_vrm(Path::new("avatar.vrm")).unwrap_err().to_string().contains("GAME-001"));
    assert!(guard_reject_vrm(Path::new("AVATAR.VRM")).is_err());
    for bad in [vec!["-cz".into()], vec!["-tw".into()], vec!["-ce".into(), "khr".into()]] {
        assert!(validate_gltfpack_args(EngineTarget::Unity, &bad).is_err());
    }
    let unity_args = build_gltfpack_args(
        EngineTarget::Unity,
        &GltfpackOptions { unity_meshopt_package: true, ..Default::default() },
    )
    .unwrap();
    assert!(unity_args.contains(&"-cc".to_string()));
    assert!(unity_args.contains(&"-noq".to_string()));
    for target in EngineTarget::ALL {
        let options = GltfpackOptions {
            web_max_texture_size: Some(2048),
            ..Default::default()
        };
        if let Ok(args) = build_gltfpack_args(target, &options) {
            assert_eq!(t2a_ir::engine_target_profile(target).gltfpack_args, args, "{target:?}");
        }
    }

    let plan = plan_export_partitions(&EngineTarget::ALL, &dir.join("presets"), true, true);
    let mut seen_paths = HashSet::new();
    for job in &plan.gltfpack_jobs { assert!(seen_paths.insert(job.output_path.clone())); }
    for p in plan.blender_expected_outputs.values().flatten() {
        assert!(seen_paths.insert(p.clone()), "partition collision on {}", p.display());
    }

    assert!(discover_gltfpack(None).is_some(), "local gltfpack 1.3 must be installed");
    let sub = make_watertight_cube_submesh("cube", "m1", false);
    let mat = make_baked_pbr_material("m1", "CubeMat", false);
    let skel = make_test_skeleton();
    let in_glb = dir.join("canonical.glb");
    write_canonical_glb_to_file(
        &CanonicalGlbInput { asset_name: "PackCube", submeshes: &[sub], materials: &[mat], skeleton: &skel, generator: None, include_source_uv: false },
        &in_glb,
    )
    .unwrap();

    for target in [EngineTarget::Unity, EngineTarget::Godot, EngineTarget::Ue5, EngineTarget::Web] {
        let out_glb = dir.join(format!("out_{target:?}.glb"));
        let res = run_gltfpack_preset(target, &in_glb, &out_glb, &GltfpackOptions::default()).unwrap();
        assert_eq!(res.exit_code, 0);
        assert!(res.output_bytes > 0);
        let raw = fs::read(&out_glb).unwrap();
        let glb = gltf::binary::Glb::from_slice(&raw).expect("valid glb container");
        let root_json: serde_json::Value = serde_json::from_slice(&glb.json).unwrap();
        let req_exts: Vec<&str> = root_json["extensionsRequired"].as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
        if matches!(target, EngineTarget::Godot | EngineTarget::Ue5) {
            assert!(gltf::Gltf::from_slice(&raw).is_ok() && !req_exts.contains(&"KHR_mesh_quantization"));
        } else if target == EngineTarget::Web {
            assert!(req_exts.contains(&"EXT_meshopt_compression"));
        }
    }

    let deep_out = dir
        .join("very_long_segment_for_windows_max_path_staging_validation_alpha_0001")
        .join("very_long_segment_for_windows_max_path_staging_validation_beta_0002")
        .join("very_long_segment_for_windows_max_path_staging_validation_gamma_0003")
        .join("staged_godot_output.glb");
    assert!(needs_long_path_staging(&in_glb, &deep_out));
    let staged_res = run_gltfpack_preset(EngineTarget::Godot, &in_glb, &deep_out, &GltfpackOptions::default()).unwrap();
    assert!(staged_res.staged_for_long_path && deep_out.is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blender_52_real_audit_and_convert_engines_smoke() {
    let dir = fresh_temp_dir("blender");
    assert!(discover_blender(None).is_some(), "local Blender 5.2.3 LTS must be installed");
    let sub = make_watertight_cube_submesh("cube", "m1", false);
    let mat = make_baked_pbr_material("m1", "AuditCubeMat", false);
    let skel = make_test_skeleton();
    let in_glb = dir.join("canonical.glb");
    write_canonical_glb_to_file(
        &CanonicalGlbInput { asset_name: "AuditCube", submeshes: &[sub], materials: &[mat], skeleton: &skel, generator: None, include_source_uv: false },
        &in_glb,
    )
    .unwrap();

    let cfg = BlenderBridgeConfig { gltfpack_path: discover_gltfpack(None), ..Default::default() };
    let mut audit_req = BlenderAuditRequest::for_game(in_glb.clone());
    audit_req.strict = true;
    let audit = run_blender_asset_audit(&cfg, &audit_req).expect("blender asset_audit.py");
    assert!(audit.ok && audit.pass && audit.full_qa_verified, "audit errors: {:?}", audit.errors);

    let conv_dir = dir.join("presets");
    let conv = run_blender_convert_engines(&cfg, &BlenderConvertRequest {
        input_glb: in_glb, out_dir: conv_dir.clone(),
        targets: vec![EngineTarget::Ue5, EngineTarget::Unity, EngineTarget::Roblox, EngineTarget::Usdz],
        roblox_studs: true, roblox_max_res: 1024,
    }).expect("blender convert_engines.py");
    assert!(conv.ok && (conv.blender_version.contains("5.2") || conv.blender_version.contains("5.3")));
    for rel in ["ue5/asset_ue5.fbx", "ue5/asset_ue5.usd", "unity/asset_unity.fbx", "roblox/asset_roblox.glb", "usdz/asset.usdz"] {
        let p = conv_dir.join(rel);
        assert!(p.is_file() && fs::metadata(&p).unwrap().len() > 0, "missing {rel}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_recipe_and_deterministic_zip_allowlist() {
    let dir = fresh_temp_dir("package");
    let bundle_dir = dir.join("bundle");
    for sub in ["canonical", "textures", "presets/godot", "qa-work", "tmp-scratch"] {
        fs::create_dir_all(bundle_dir.join(sub)).unwrap();
    }

    let opts = ConversionOptions { seed: 4242, freeze_time_sec: 1.25, ..Default::default() };
    let recipe = build_headless_recipe(&RecipeBuildInput {
        source_code: "export function createScene() { return null; }\n".to_string(),
        entry_file: "hero.tsx".to_string(),
        source_kind: SourceInputKind::R3fTsx,
        renderer_mode: RendererMode::WebgpuTsl,
        options: opts.clone(),
        created_at_iso: Some("2026-01-01T00:00:00Z".to_string()),
    })
    .unwrap();
    assert!(recipe.cli_command.contains("three2asset convert hero.tsx") && recipe.cli_command.contains("--seed 4242"));
    assert!(render_reproduce_ps1(&recipe).contains("--freeze-time 1.25"));
    assert!(render_reproduce_sh(&recipe).contains("three2asset convert"));
    write_recipe_bundle(&bundle_dir, &recipe).unwrap();

    fs::write(bundle_dir.join("canonical/asset.glb"), b"glTF_payload").unwrap();
    fs::write(bundle_dir.join("textures/albedo.png"), b"png_payload").unwrap();
    fs::write(bundle_dir.join("presets/godot/asset_godot.glb"), b"godot_payload").unwrap();
    fs::write(bundle_dir.join("qa-contact-sheet.png"), b"sheet_payload").unwrap();
    fs::write(bundle_dir.join("parity-report.json"), b"{\"passed\":true}").unwrap();
    fs::write(bundle_dir.join("qa-work/render_00.png"), b"should_never_ship").unwrap();
    fs::write(bundle_dir.join("tmp-scratch/junk.bin"), b"junk").unwrap();
    fs::write(bundle_dir.join("unlisted.txt"), b"leak").unwrap();

    let manifest = build_and_write_manifest(&bundle_dir, &BundleManifestInput {
        asset_id: "hero-0001".to_string(), asset_name: "Hero".to_string(),
        source_hash: recipe.source_hash.clone(), recipe_hash: recipe.recipe_hash.clone(),
        targets: opts.targets, created_at_iso: "2026-01-01T00:00:00Z".to_string(),
        canonical_glb: "canonical/asset.glb".to_string(), headless_recipe: "recipe.json".to_string(),
    }).unwrap();
    assert!(!manifest.files.iter().any(|f| f.relative_path.starts_with("qa-work")));

    let (zip_a, zip_b) = (dir.join("bundle_a.zip"), dir.join("bundle_b.zip"));
    let (res_a, res_b) = (package_deterministic_zip(&bundle_dir, &zip_a).unwrap(), package_deterministic_zip(&bundle_dir, &zip_b).unwrap());
    assert_eq!(res_a.sha256, res_b.sha256);
    assert_eq!(fs::read(&zip_a).unwrap(), fs::read(&zip_b).unwrap());
    for bad in ["qa-work/", "tmp-scratch/", "unlisted.txt"] { assert!(res_a.excluded_top_level.contains(&bad.to_string())); }

    let mut archive = ZipArchive::new(File::open(&zip_a).unwrap()).unwrap();
    let names: HashSet<String> = (0..archive.len()).map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned()).collect();
    for expected in [
        "manifest.json", "recipe.json", "reproduce.ps1", "reproduce.sh",
        "canonical/asset.glb", "textures/albedo.png", "presets/godot/asset_godot.glb",
        "qa-contact-sheet.png", "parity-report.json",
    ] {
        assert!(names.contains(expected), "ZIP missing {expected}");
    }
    assert!(!names.iter().any(|n| n.starts_with("qa-work") || n.starts_with("tmp-scratch") || n == "unlisted.txt"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn glb_image_dedup_never_aliases_srgb_and_linear_slots() {
    let sub = make_watertight_cube_submesh("cube_cs", "m_cs", false);
    let mut mat = make_baked_pbr_material("m_cs", "SameBytes", false);
    let identical_png = encode_solid_png(8, 8, [255, 255, 255, 255]);
    mat.textures_by_channel.clear();
    mat.textures_by_channel.insert(BakeChannelKind::BaseColor, identical_png.clone());
    mat.textures_by_channel.insert(BakeChannelKind::Orm, identical_png);
    let skeleton = make_test_skeleton();
    let glb = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "ColorSpaceTest",
        skeleton: &skeleton,
        submeshes: &[sub],
        materials: &[mat],
        generator: None,
        include_source_uv: true,
    })
    .expect("canonical glb");
    let doc = gltf::Gltf::from_slice(&glb.bytes).expect("parse glb");
    let gmat = doc.materials().next().expect("material");
    let bc_img = gmat.pbr_metallic_roughness().base_color_texture().unwrap().texture().source().index();
    let mr_img = gmat.pbr_metallic_roughness().metallic_roughness_texture().unwrap().texture().source().index();
    assert_ne!(bc_img, mr_img, "sRGB BaseColor and Non-Color ORM must not alias one glTF Image");
}
