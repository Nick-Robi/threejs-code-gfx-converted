use std::collections::BTreeMap;
use std::io::Cursor;

use glam::Mat4;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::Value;
use t2a_export::physics_scripts::{render_physics_script_bundle, write_physics_script_bundle};
use t2a_export::vrm_writer::{
    validate_vrm1_glb, write_vrm1_glb, VrmMetadata, VRM1_HUMANOID_BONES,
};
use t2a_export::{write_canonical_glb, CanonicalGlbInput};
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, Box3Bounds, CharacterPhysicsIr, ColliderShapeKind,
    ConditionedSubmeshData, EncodedMaterialTextures, ForwardAxis, KhrMaterialExtensionsIr,
    MaterialAlphaMode, MaterialRendererPath, PivotNormalization, SkeletonExtractionMethod,
    SkeletonIr, SkeletonNodeIr, SkeletonNodeKind, TinyNedoCollider, TinyNedoWebGpuPayload,
    TransformTrs, UpAxis, SCHEMA_VERSION,
};

fn make_mat(id: &str, name: &str, px: [u8; 4]) -> EncodedMaterialTextures {
    let encode = |rgba: [u8; 4]| {
        let mut buf = Cursor::new(Vec::new());
        RgbaImage::from_pixel(4, 4, Rgba(rgba)).write_to(&mut buf, ImageFormat::Png).unwrap();
        buf.into_inner()
    };
    let textures = BTreeMap::from([
        (BakeChannelKind::BaseColor, encode(px)),
        (BakeChannelKind::Normal, encode([128, 128, 255, 255])),
        (BakeChannelKind::Orm, encode([255, 160, 0, 255])),
    ]);
    EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: id.into(), name: name.into(), source_material_type: "MeshStandardMaterial".into(),
            renderer_path: MaterialRendererPath::Webgl2Mrt, alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5, double_sided: false, base_color_factor: [1.0; 4],
            metallic_factor: 0.0, roughness_factor: 0.65, emissive_factor: [0.0; 3],
            extensions: KhrMaterialExtensionsIr::default(), channels: Vec::new(),
            uses_vertex_colors: false, uses_source_uv_transform: false,
            uses_world_space_shading: false, synthetic_ao_baked: false, diagnostics: Vec::new(),
        },
        textures_by_channel: textures,
        max_emissive_channel: 0.0,
        emissive_strength: 1.0,
        coverage_ratio: 1.0,
        dispersion: None,
    }
}

fn make_submesh(id: &str, name: &str, node_id: &str, mat_id: &str, y0: f32) -> ConditionedSubmeshData {
    ConditionedSubmeshData {
        id: id.into(), name: name.into(), source_node_id: node_id.into(), material_id: mat_id.into(),
        positions: vec![-0.2, y0, 0.0, 0.2, y0, 0.0, 0.2, y0 + 0.4, 0.0, -0.2, y0 + 0.4, 0.0],
        normals: [0.0, 0.0, 1.0].repeat(4),
        bake_uvs: vec![0.1, 0.1, 0.9, 0.1, 0.9, 0.9, 0.1, 0.9],
        source_uvs: Some(vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]),
        tangents: Some([1.0, 0.0, 0.0, 1.0].repeat(4)),
        colors: None,
        indices: vec![0, 1, 2, 0, 2, 3],
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: Some([0, 0, 0, 0].repeat(4)),
        skin_weights: Some([1.0, 0.0, 0.0, 0.0].repeat(4)),
        skin_bone_node_ids: vec!["hips".into()],
        skin_inverse_bind_matrices: None,
    }
}

fn build_full_humanoid_canonical_glb() -> Vec<u8> {
    let mut bone_names: Vec<&str> = VRM1_HUMANOID_BONES.to_vec();
    bone_names.extend([
        "HairBack_0", "HairBack_1", "HairLeft_0", "HairLeft_1",
        "SkirtBack_0", "SkirtBack_1", "ChestJiggle_L", "ChestJiggle_R",
    ]);
    let nodes: Vec<SkeletonNodeIr> = bone_names.iter().enumerate().map(|(i, &bname)| {
        let parent = if i == 0 { None } else { Some("hips".to_string()) };
        let y = 0.90 + (i as f32) * 0.01;
        let trs = TransformTrs { position: [0.0, y, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] };
        let wm = Mat4::from_translation(glam::Vec3::new(0.0, y, 0.0)).to_cols_array();
        SkeletonNodeIr {
            id: bname.into(), name: bname.into(), parent_id: parent, child_ids: Vec::new(),
            node_kind: SkeletonNodeKind::BoneHint, local_transform: trs, world_transform: trs,
            world_matrix: wm, local_bounds: None, world_bounds: None, pivot_origin: [0.0, y, 0.0],
            mesh_ids: Vec::new(), primitive_spine_id: None, determinant: 1.0, negative_scale: false,
        }
    }).collect();

    let skel = SkeletonIr {
        schema_version: SCHEMA_VERSION.into(),
        root_node_id: "hips".into(),
        extraction_method: SkeletonExtractionMethod::Hybrid,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0, translation_offset: [0.0; 3], unit_scale: 1.0,
            up_axis: UpAxis::PlusY, forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds { min: [-0.3, 0.0, -0.3], max: [0.3, 1.7, 0.3] },
        },
        nodes,
        primitive_spines: Vec::new(),
        curve_skeleton_joints: Vec::new(),
        symmetry_pairs: Vec::new(),
    };
    let submeshes = vec![
        make_submesh("body", "Body_Base", "hips", "m_skin", 0.5),
        make_submesh("hair", "Hair_Main", "head", "m_hair", 1.3),
        make_submesh("outfit", "Skirt_Pleated", "hips", "m_outfit", 0.6),
    ];
    let materials = vec![
        make_mat("m_skin", "Skin", [255, 223, 213, 255]),
        make_mat("m_hair", "Hair", [198, 60, 52, 255]),
        make_mat("m_outfit", "Outfit", [54, 70, 121, 255]),
    ];
    let glb = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "AnimeVanguard",
        submeshes: &submeshes,
        materials: &materials,
        skeleton: &skel,
        generator: Some("Three2Asset/Test"),
        include_source_uv: false,
    }).expect("canonical GLB generation");
    glb.bytes
}

fn extract_json_chunk(glb: &[u8]) -> Value {
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&glb[20..20 + json_len]).expect("parse GLB JSON")
}

fn repack_glb_with_json(glb: &[u8], root: &Value) -> Vec<u8> {
    let old_jlen = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let bin_tail = &glb[20 + old_jlen..];
    let mut json_bytes = serde_json::to_vec(root).unwrap();
    let pad = (4 - (json_bytes.len() % 4)) % 4;
    json_bytes.resize(json_bytes.len() + pad, 0x20);
    let total_len = 20 + json_bytes.len() + bin_tail.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(bin_tail);
    out
}

#[test]
fn vrm1_writer_emits_valid_vrm_with_humanoid_springs_mtoon_and_t2a_physics() {
    let canonical = build_full_humanoid_canonical_glb();
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let meta = VrmMetadata {
        title: "Vanguard Test Avatar".into(),
        authors: vec!["Three2Asset QA".into()],
        ..VrmMetadata::default()
    };

    let out = write_vrm1_glb(&canonical, &physics, &physics.mtoon_profiles, &meta)
        .expect("write_vrm1_glb should succeed");

    assert_eq!(&out.bytes[0..4], b"glTF");
    assert_eq!(out.bytes.len() % 4, 0, "GLB byte length must be 4-byte aligned");
    let json_len = u32::from_le_bytes(out.bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(json_len % 4, 0);
    assert!(out.bytes[20..20 + json_len].iter().rev().take_while(|&&b| b == 0x20).count() < 4);

    let parsed = gltf::Gltf::from_slice(&out.bytes).expect("gltf::Gltf::from_slice must parse .vrm cleanly");
    assert!(parsed.nodes().count() >= VRM1_HUMANOID_BONES.len());

    let report = validate_vrm1_glb(&out.bytes).expect("validate_vrm1_glb must pass");
    assert!(report.valid);
    assert_eq!(report.spec_version, "1.0");
    assert_eq!(report.humanoid_bone_count, VRM1_HUMANOID_BONES.len());
    assert!(report.required_bones_present);
    assert_eq!(report.spring_chain_count, 4);
    assert_eq!(report.spring_joint_count, 8);
    assert_eq!(report.collider_count, 5);
    assert_eq!(report.mtoon_material_count, 3);
    assert!(report.has_t2a_physics);
    assert!(!report.has_meshopt_compression);

    let root = extract_json_chunk(&out.bytes);
    let nodes = root["nodes"].as_array().unwrap();
    let hb = root["extensions"]["VRMC_vrm"]["humanoid"]["humanBones"].as_object().unwrap();
    for &bname in VRM1_HUMANOID_BONES {
        let idx = hb[bname]["node"].as_u64().unwrap() as usize;
        assert_eq!(nodes[idx]["name"].as_str(), Some(bname));
    }
    let springs = root["extensions"]["VRMC_springBone"]["springs"].as_array().unwrap();
    let hair_back_node = springs[0]["joints"][0]["node"].as_u64().unwrap() as usize;
    assert_eq!(nodes[hair_back_node]["name"].as_str(), Some("HairBack_0"));
    assert!(root["extensions"]["T2A_physics"]["wardrobe"]["zones"].as_array().unwrap().len() >= 8);
}

#[test]
fn vrm1_rejects_meshopt_and_corrupt_inputs() {
    let canonical = build_full_humanoid_canonical_glb();
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let meta = VrmMetadata::default();

    let mut meshopt_json = extract_json_chunk(&canonical);
    meshopt_json["extensionsUsed"] = serde_json::json!(["EXT_meshopt_compression"]);
    let meshopt_glb = repack_glb_with_json(&canonical, &meshopt_json);
    assert!(write_vrm1_glb(&meshopt_glb, &physics, &physics.mtoon_profiles, &meta).is_err());

    let valid_vrm = write_vrm1_glb(&canonical, &physics, &physics.mtoon_profiles, &meta).unwrap();
    let mut poisoned = extract_json_chunk(&valid_vrm.bytes);
    poisoned["extensionsUsed"].as_array_mut().unwrap().push(serde_json::json!("EXT_meshopt_compression"));
    assert!(validate_vrm1_glb(&repack_glb_with_json(&valid_vrm.bytes, &poisoned)).is_err());

    let mut bad_idx = extract_json_chunk(&valid_vrm.bytes);
    bad_idx["extensions"]["VRMC_vrm"]["humanoid"]["humanBones"]["hips"]["node"] = serde_json::json!(99999);
    assert!(validate_vrm1_glb(&repack_glb_with_json(&valid_vrm.bytes, &bad_idx)).is_err());

    assert!(validate_vrm1_glb(b"not a glb").is_err());
    assert!(validate_vrm1_glb(&canonical).is_err());
}

#[test]
fn physics_scripts_emit_unity_godot_ue5_and_web_bundles() {
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let payload = TinyNedoWebGpuPayload {
        version: "1.0.0".into(),
        mesh_name: "Skirt_Pleated".into(),
        particle_count: 2,
        vertex_to_particle: vec![0, 1],
        particles: vec![[0.0, 0.9, 0.15], [0.0, 0.6, 0.22]],
        welded_seams: Vec::new(),
        stretch_edges: vec![[0, 1]],
        rest_edge_lengths: vec![0.308],
        bend_pairs: Vec::new(),
        pins: vec![0],
        fabric_params: physics.cloth_specs[0].fabric.params(),
        clearance_m: 0.004,
        iterations: 8,
        colliders: vec![TinyNedoCollider {
            name: "Col_Hips".into(), shape: ColliderShapeKind::Capsule,
            point_a: [0.0, 0.92, 0.0], point_b: [0.0, 0.78, 0.0], radius: 0.125,
        }],
    };
    let bundle = render_physics_script_bundle("AnimeVanguard", &physics, &physics.wardrobe, Some(&payload))
        .expect("render physics script bundle");

    assert!(bundle.unity_physics_setup_cs.contains("class T2A_PhysicsSetup"));
    assert!(bundle.unity_physics_setup_cs.contains("HairBack_0"));
    assert!(bundle.unity_wardrobe_controller_cs.contains("class T2A_WardrobeController"));
    assert!(bundle.unity_wardrobe_controller_cs.contains("Skirt_Pleated"));
    assert!(bundle.godot_physics_setup_gd.contains("extends Node3D") && bundle.godot_physics_setup_gd.contains("set_wardrobe_slot"));
    let ue5_val: Value = serde_json::from_str(&bundle.ue5_physics_manifest_json).expect("valid UE5 JSON manifest");
    assert_eq!(ue5_val["coordinateScaleCm"].as_f64(), Some(100.0));
    assert!(bundle.ue5_physics_import_py.contains("t2a_ue5_physics_manifest.json"));
    assert!(bundle.web_tiny_nedo_runtime_mjs.contains("TINY_NEDO_WGSL") && bundle.web_tiny_nedo_runtime_mjs.contains("TinyNedoClothRuntime"));

    let out_dir = std::env::temp_dir().join("t2a_physics_bundle_test");
    let paths = write_physics_script_bundle(&out_dir, &bundle).expect("write physics bundle");
    assert_eq!(paths.len(), 6);
    for p in &paths {
        assert!(p.is_file(), "expected generated file {}", p.display());
    }
    let _ = std::fs::remove_dir_all(&out_dir);
}
