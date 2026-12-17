use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::process::Command;
use glam::{Mat4, Quat, Vec3};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{json, Value};
use t2a_export::physics_scripts::{render_physics_script_bundle, write_physics_script_bundle};
use t2a_export::vrm_writer::{embed_t2a_physics_glb, validate_vrm1_glb, write_vrm1_glb, VrmMetadata, VRM1_HUMANOID_BONES};
use t2a_export::{write_canonical_glb, CanonicalGlbInput};
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, Box3Bounds, CharacterPhysicsIr, ColliderShapeKind, ConditionedSubmeshData,
    EncodedMaterialTextures, ForwardAxis, KhrMaterialExtensionsIr, MaterialAlphaMode, MaterialRendererPath,
    PivotNormalization, SkeletonExtractionMethod, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind, TinyNedoCollider,
    TinyNedoWebGpuPayload, TransformTrs, UpAxis, VrmMtoonProfile, SCHEMA_VERSION,
};
fn make_mat(id: &str, name: &str, px: [u8; 4]) -> EncodedMaterialTextures {
    let enc = |rgba: [u8; 4]| { let mut b = Cursor::new(Vec::new()); RgbaImage::from_pixel(4, 4, Rgba(rgba)).write_to(&mut b, ImageFormat::Png).unwrap(); b.into_inner() };
    let textures = BTreeMap::from([(BakeChannelKind::BaseColor, enc(px)), (BakeChannelKind::Normal, enc([128, 128, 255, 255])), (BakeChannelKind::Orm, enc([255, 160, 0, 255]))]);
    EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: id.into(), name: name.into(), source_material_type: "MeshStandardMaterial".into(),
            renderer_path: MaterialRendererPath::Webgl2Mrt, alpha_mode: MaterialAlphaMode::Opaque, alpha_cutoff: 0.5,
            double_sided: false, base_color_factor: [1.0; 4], metallic_factor: 0.0, roughness_factor: 0.65,
            emissive_factor: [0.0; 3], extensions: KhrMaterialExtensionsIr::default(), channels: Vec::new(),
            uses_vertex_colors: false, uses_source_uv_transform: false, uses_world_space_shading: false,
            synthetic_ao_baked: false, diagnostics: Vec::new(),
        },
        textures_by_channel: textures, max_emissive_channel: 0.0, emissive_strength: 1.0, coverage_ratio: 1.0, dispersion: None,
    }
}
fn make_submesh(id: &str, name: &str, node_id: &str, mat_id: &str, y0: f32) -> ConditionedSubmeshData {
    ConditionedSubmeshData {
        id: id.into(), name: name.into(), source_node_id: node_id.into(), material_id: mat_id.into(),
        positions: vec![-0.12, y0, 0.06, 0.12, y0, 0.06, 0.12, y0 + 0.24, 0.06, -0.12, y0 + 0.24, 0.06, -0.05, y0 + 0.10, 0.10, 0.05, y0 + 0.10, 0.10, 0.0, y0 + 0.04, 0.10],
        normals: [0.0, 0.0, 1.0].repeat(7),
        bake_uvs: vec![0.1, 0.1, 0.9, 0.1, 0.9, 0.9, 0.1, 0.9, 0.3, 0.5, 0.7, 0.5, 0.5, 0.2],
        source_uvs: Some(vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.3, 0.5, 0.7, 0.5, 0.5, 0.2]),
        tangents: Some([1.0, 0.0, 0.0, 1.0].repeat(7)), colors: None, indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6],
        bake_local_positions: None, bake_local_normals: None, orig_world_matrix: None,
        skin_joints: Some([0, 0, 0, 0].repeat(7)), skin_weights: Some([1.0, 0.0, 0.0, 0.0].repeat(7)),
        skin_bone_node_ids: vec!["hips".into()], skin_inverse_bind_matrices: None,
    }
}
fn make_skel_node(id: &str, name: &str, parent: Option<&str>, kind: SkeletonNodeKind, local: TransformTrs, wm: Mat4, meshes: Vec<String>) -> SkeletonNodeIr {
    let (s, r, t) = wm.to_scale_rotation_translation();
    let wt = TransformTrs { position: t.to_array(), rotation: r.normalize().to_array(), scale: s.to_array() };
    SkeletonNodeIr {
        id: id.into(), name: name.into(), parent_id: parent.map(str::to_string), child_ids: Vec::new(), node_kind: kind,
        local_transform: local, world_transform: wt, world_matrix: wm.to_cols_array(), local_bounds: None, world_bounds: None,
        pivot_origin: t.to_array(), mesh_ids: meshes, primitive_spine_id: None, determinant: wm.determinant(), negative_scale: wm.determinant() < 0.0,
    }
}
fn build_humanoid_nodes() -> Vec<SkeletonNodeIr> {
    let mut names: Vec<&str> = VRM1_HUMANOID_BONES.to_vec();
    names.extend(["HairBack_0", "HairBack_1", "HairLeft_0", "HairLeft_1", "SkirtBack_0", "SkirtBack_1", "ChestJiggle_L", "ChestJiggle_R"]);
    names.iter().enumerate().map(|(i, &b)| {
        let (parent, y) = (if i == 0 { None } else { Some("hips") }, 0.90 + (i as f32) * 0.01);
        let ly = if i == 0 { y } else { y - 0.90 };
        let local = TransformTrs { position: [0.0, ly, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] };
        make_skel_node(b, b, parent, SkeletonNodeKind::BoneHint, local, Mat4::from_translation(Vec3::new(0.0, y, 0.0)), Vec::new())
    }).collect()
}
fn make_skeleton_ir(root_id: &str, nodes: Vec<SkeletonNodeIr>) -> SkeletonIr {
    SkeletonIr {
        schema_version: SCHEMA_VERSION.into(), root_node_id: root_id.into(), extraction_method: SkeletonExtractionMethod::Hybrid,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0, translation_offset: [0.0; 3], unit_scale: 1.0, up_axis: UpAxis::PlusY, forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds { min: [-0.3, 0.0, -0.3], max: [0.3, 1.7, 0.3] },
        },
        nodes, primitive_spines: Vec::new(), curve_skeleton_joints: Vec::new(), symmetry_pairs: Vec::new(),
    }
}
fn build_full_humanoid_canonical_glb() -> Vec<u8> {
    let skel = make_skeleton_ir("hips", build_humanoid_nodes());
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
    write_canonical_glb(&CanonicalGlbInput {
        asset_name: "AnimeVanguard", submeshes: &submeshes, materials: &materials, skeleton: &skel,
        generator: Some("Three2Asset/Test"), include_source_uv: false,
    }).expect("canonical GLB generation").bytes
}
fn extract_json_chunk(glb: &[u8]) -> Value {
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&glb[20..20 + json_len]).expect("parse GLB JSON")
}
fn repack_glb_with_json(glb: &[u8], root: &Value) -> Vec<u8> {
    let mut doc = gltf::binary::Glb::from_slice(glb).unwrap();
    doc.json = serde_json::to_vec(root).unwrap().into();
    doc.to_vec().unwrap()
}
fn count_mesh_descendants(node: gltf::Node<'_>) -> usize { usize::from(node.mesh().is_some()) + node.children().map(count_mesh_descendants).sum::<usize>() }
fn collect_world_matrices(node: gltf::Node<'_>, parent: Mat4, out: &mut HashMap<String, Mat4>) {
    let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if let Some(n) = node.name() { out.insert(n.to_string(), world); }
    for ch in node.children() { collect_world_matrices(ch, world, out); }
}

#[test]
fn vrm1_writer_emits_valid_vrm_with_humanoid_springs_mtoon_and_t2a_physics() {
    let canonical = build_full_humanoid_canonical_glb();
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let meta = VrmMetadata { title: "Vanguard Test Avatar".into(), authors: vec!["Three2Asset QA".into()], ..VrmMetadata::default() };
    let out = write_vrm1_glb(&canonical, &physics, &physics.mtoon_profiles, &meta).expect("write_vrm1_glb");
    assert_eq!(&out.bytes[0..4], b"glTF");
    assert_eq!(out.bytes.len() % 4, 0);
    let json_len = u32::from_le_bytes(out.bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(json_len % 4, 0);
    assert!(out.bytes[20..20 + json_len].iter().rev().take_while(|&&b| b == 0x20).count() < 4);
    let parsed = gltf::Gltf::from_slice(&out.bytes).expect("gltf::Gltf::from_slice must parse .vrm");
    assert!(parsed.nodes().count() >= VRM1_HUMANOID_BONES.len());
    let report = validate_vrm1_glb(&out.bytes).expect("validate_vrm1_glb must pass");
    assert!(report.valid && report.spec_version == "1.0" && report.required_bones_present && report.has_t2a_physics && !report.has_meshopt_compression);
    assert_eq!((report.humanoid_bone_count, report.spring_chain_count, report.spring_joint_count, report.collider_count, report.mtoon_material_count), (VRM1_HUMANOID_BONES.len(), 4, 8, 5, 3));
    let root = extract_json_chunk(&out.bytes);
    let nodes = root["nodes"].as_array().unwrap();
    let hb = root["extensions"]["VRMC_vrm"]["humanoid"]["humanBones"].as_object().unwrap();
    for &bname in VRM1_HUMANOID_BONES { assert_eq!(nodes[hb[bname]["node"].as_u64().unwrap() as usize]["name"].as_str(), Some(bname)); }
    let presets = root["extensions"]["VRMC_vrm"]["expressions"]["preset"].as_object().unwrap();
    assert_eq!(presets.len(), 10);
    for (k, v) in presets {
        assert!(!v["morphTargetBinds"].as_array().unwrap_or_else(|| panic!("missing binds on {k}")).is_empty(), "empty morphTargetBinds on {k}");
    }
    let targets = root["meshes"][0]["primitives"][0]["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 10);
    let blink_acc = &root["accessors"][targets[0]["POSITION"].as_u64().unwrap() as usize];
    let (bmin, bmax) = (blink_acc["min"].as_array().unwrap(), blink_acc["max"].as_array().unwrap());
    assert!(bmin.iter().chain(bmax).all(|v| v.as_f64().is_some_and(f64::is_finite)));
    assert!(bmin[1].as_f64().unwrap() < 0.0);
}

#[test]
fn vrm1_rejects_meshopt_corrupt_expressions_and_mtoon_collapse() {
    let canonical = build_full_humanoid_canonical_glb();
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let meta = VrmMetadata::default();
    let mut meshopt = extract_json_chunk(&canonical);
    meshopt["extensionsUsed"] = json!(["EXT_meshopt_compression"]);
    assert!(write_vrm1_glb(&repack_glb_with_json(&canonical, &meshopt), &physics, &physics.mtoon_profiles, &meta).is_err());
    let valid = write_vrm1_glb(&canonical, &physics, &physics.mtoon_profiles, &meta).unwrap();
    let reject = |edit: fn(&mut Value)| {
        let mut root = extract_json_chunk(&valid.bytes);
        edit(&mut root);
        assert!(validate_vrm1_glb(&repack_glb_with_json(&valid.bytes, &root)).is_err());
    };
    reject(|r| r["extensionsUsed"].as_array_mut().unwrap().push(json!("EXT_meshopt_compression")));
    reject(|r| r["extensions"]["VRMC_vrm"]["humanoid"]["humanBones"]["hips"]["node"] = json!(99999));
    reject(|r| r["extensions"]["VRMC_vrm"]["expressions"]["preset"]["angry"] = json!({"isBinary":false, "morphTargetBinds":[]}));
    reject(|r| r["extensions"]["VRMC_vrm"]["expressions"]["preset"]["blink"]["morphTargetBinds"][0]["index"] = json!(999));
    reject(|r| r["extensions"]["VRMC_vrm"]["expressions"]["preset"]["blink"]["morphTargetBinds"][0]["node"] = json!(9999));
    reject(|r| { let i = r["meshes"][0]["primitives"][0]["targets"][0]["POSITION"].as_u64().unwrap() as usize; r["accessors"][i]["max"][1] = json!(1.0); });
    let mut collapsed = extract_json_chunk(&valid.bytes);
    let m0 = collapsed["materials"][0]["extensions"]["VRMC_materials_mtoon"].clone();
    for m in collapsed["materials"].as_array_mut().unwrap() { m["extensions"]["VRMC_materials_mtoon"] = m0.clone(); }
    assert!(validate_vrm1_glb(&repack_glb_with_json(&valid.bytes, &collapsed)).is_err());
    assert!(validate_vrm1_glb(b"not a glb").is_err() && validate_vrm1_glb(&canonical).is_err());
}

#[test]
fn glb_writer_preserves_t2a_part_hierarchy_and_embed_t2a_physics() {
    let mut nodes = vec![make_skel_node("asm", "T2A_Assembly", None, SkeletonNodeKind::Group, TransformTrs::default(), Mat4::IDENTITY, Vec::new())];
    for mut b in build_humanoid_nodes() { if b.parent_id.is_none() { b.parent_id = Some("asm".into()); } nodes.push(b); }
    let hair_rot = Quat::from_rotation_y(0.35);
    let hair_trs = TransformTrs { position: [0.0, 1.5, 0.0], rotation: hair_rot.to_array(), scale: [1.0; 3] };
    let hair_m = Mat4::from_scale_rotation_translation(Vec3::ONE, hair_rot, Vec3::new(0.0, 1.5, 0.0));
    nodes.extend([
        make_skel_node("part_body", "T2A_Part_Body", Some("asm"), SkeletonNodeKind::Group, TransformTrs::default(), Mat4::IDENTITY, Vec::new()),
        make_skel_node("part_hair", "T2A_Part_Hair", Some("asm"), SkeletonNodeKind::Group, hair_trs, hair_m, Vec::new()),
        make_skel_node("part_hw", "T2A_Part_Headwear", Some("asm"), SkeletonNodeKind::BoneHint, TransformTrs::default(), Mat4::IDENTITY, Vec::new()),
        make_skel_node("part_bot", "T2A_Part_Bottom", Some("asm"), SkeletonNodeKind::Group, TransformTrs::default(), Mat4::IDENTITY, Vec::new()),
        make_skel_node("m_face", "FaceSculpt", Some("part_body"), SkeletonNodeKind::Mesh, TransformTrs::default(), Mat4::IDENTITY, vec!["sub_face".into()]),
        make_skel_node("m_scalp", "Scalp", Some("part_hair"), SkeletonNodeKind::Mesh, TransformTrs::default(), hair_m, vec!["sub_hair".into()]),
        make_skel_node("m_beret", "Beret", Some("part_hw"), SkeletonNodeKind::Mesh, TransformTrs::default(), Mat4::IDENTITY, vec!["sub_hw".into()]),
        make_skel_node("m_skirt", "Skirt_Pleated", Some("part_bot"), SkeletonNodeKind::Mesh, TransformTrs::default(), Mat4::IDENTITY, vec!["sub_bot".into()]),
    ]);
    let skel = make_skeleton_ir("asm", nodes);
    let submeshes = vec![
        make_submesh("sub_face", "FaceSculpt", "m_face", "mat_skin", 1.45), make_submesh("sub_hair", "Scalp", "m_scalp", "mat_hair", 1.52),
        make_submesh("sub_hw", "Beret", "m_beret", "mat_felt", 1.62), make_submesh("sub_bot", "Skirt_Pleated", "m_skirt", "mat_fabric", 0.65),
    ];
    let materials = vec![
        make_mat("mat_skin", "skin#ffdfd5", [255, 223, 213, 255]), make_mat("mat_hair", "hair#ffffff", [255, 255, 255, 255]),
        make_mat("mat_felt", "felt#292d42", [41, 45, 66, 255]), make_mat("mat_fabric", "fabric#364679", [54, 70, 121, 255]),
    ];
    let glb = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "FlagshipHero", submeshes: &submeshes, materials: &materials, skeleton: &skel,
        generator: Some("Three2Asset/Test"), include_source_uv: false,
    }).expect("write_canonical_glb with T2A_Part_* hierarchy");
    let doc = gltf::Gltf::from_slice(&glb.bytes).expect("parse canonical GLB");
    let mut world_by_name = HashMap::new();
    for s in doc.scenes() { for n in s.nodes() { collect_world_matrices(n, Mat4::IDENTITY, &mut world_by_name); } }
    for part in ["T2A_Part_Body", "T2A_Part_Hair", "T2A_Part_Headwear", "T2A_Part_Bottom"] {
        assert!(count_mesh_descendants(doc.nodes().find(|n| n.name() == Some(part)).unwrap()) >= 1, "{part} missing mesh descendant");
    }
    let hair_mesh_node = doc.nodes().find(|n| n.mesh().is_some() && n.name().is_some_and(|s| s.starts_with("Scalp"))).unwrap();
    assert!(world_by_name[hair_mesh_node.name().unwrap()].abs_diff_eq(Mat4::IDENTITY, 1e-4));
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let phys_glb = embed_t2a_physics_glb(&glb.bytes, &physics).expect("embed_t2a_physics_glb");
    let phys_json = extract_json_chunk(&phys_glb);
    assert!(phys_json["extensionsUsed"].as_array().unwrap().iter().any(|v| v == "T2A_physics"));
    assert!(phys_json["extensions"]["T2A_physics"]["springs"].as_array().unwrap().len() >= 4);
    let vrm = write_vrm1_glb(&glb.bytes, &physics, &physics.mtoon_profiles, &VrmMetadata::default()).expect("VRM from hierarchy");
    let vrm_doc = gltf::Gltf::from_slice(&vrm.bytes).unwrap();
    for part in ["T2A_Part_Body", "T2A_Part_Hair", "T2A_Part_Headwear", "T2A_Part_Bottom"] {
        assert!(count_mesh_descendants(vrm_doc.nodes().find(|n| n.name() == Some(part)).unwrap()) >= 1);
    }
}

#[test]
fn vrm1_mtoon_matches_sanitized_names_and_omits_presets_without_face() {
    let skel = make_skeleton_ir("hips", build_humanoid_nodes());
    let submeshes = vec![
        make_submesh("s0", "FaceSculpt", "head", "m0", 1.4), make_submesh("s1", "Hair_Main", "head", "m1", 1.5),
        make_submesh("s2", "Skirt", "hips", "m2", 0.6), make_submesh("s3", "Blouse", "hips", "m3", 1.0),
        make_submesh("s4", "Iris_L", "head", "m4", 1.48), make_submesh("s5", "Buckle", "hips", "m5", 0.9),
    ];
    let materials = vec![
        make_mat("m0", "skin#ffdfd5", [255, 223, 213, 255]), make_mat("m1", "hair#ffffff", [255, 255, 255, 255]),
        make_mat("m2", "fabric#364679", [54, 70, 121, 255]), make_mat("m3", "fabric#f7f3ee", [247, 243, 238, 255]),
        make_mat("m4", "iris#ffffff", [255, 255, 255, 255]), make_mat("m5", "metal#d8c7a6", [216, 199, 166, 255]),
    ];
    let glb = write_canonical_glb(&CanonicalGlbInput { asset_name: "MToonTest", submeshes: &submeshes, materials: &materials, skeleton: &skel, generator: None, include_source_uv: false }).unwrap();
    let prof = |n: &str, s: [f32; 3]| VrmMtoonProfile { material_name: n.into(), shade_color: s, shading_toony: 0.9, shading_shift: -0.06, outline_width: 0.0011, outline_color: [0.16, 0.09, 0.14], rim_color: [0.95; 3], rim_power: 4.2 };
    let profiles = vec![prof("skin#ffdfd5", [0.68, 0.50, 0.45]), prof("hair#ffffff", [0.40, 0.05, 0.04]), prof("fabric#364679", [0.03, 0.05, 0.14]), prof("*", [0.03, 0.05, 0.14])];
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let vrm = write_vrm1_glb(&glb.bytes, &physics, &profiles, &VrmMetadata::default()).expect("MToon VRM");
    let root = extract_json_chunk(&vrm.bytes);
    let mats = root["materials"].as_array().unwrap();
    let shade = |i: usize| -> Vec<f64> { mats[i]["extensions"]["VRMC_materials_mtoon"]["shadeColorFactor"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect() };
    let (s_skin, s_hair, s_fab1, s_fab2, s_metal) = (shade(0), shade(1), shade(2), shade(3), shade(5));
    assert!(s_skin[0] > s_skin[2] && s_skin != s_fab1 && s_hair != s_skin && s_hair != s_fab1 && s_fab2 != s_fab1 && s_metal != s_fab1);
    assert_eq!(mats[4]["extensions"]["VRMC_materials_mtoon"]["outlineWidthMode"].as_str(), Some("none"));
    assert_eq!(mats[4]["extensions"]["VRMC_materials_mtoon"]["outlineWidthFactor"].as_f64(), Some(0.0));
    let box_glb = write_canonical_glb(&CanonicalGlbInput { asset_name: "MetalCrate", submeshes: &[make_submesh("b", "CrateMesh", "hips", "mb", 0.0)], materials: &[make_mat("mb", "metal#888888", [136, 136, 136, 255])], skeleton: &skel, generator: None, include_source_uv: false }).unwrap();
    let no_face_vrm = write_vrm1_glb(&box_glb.bytes, &physics, &profiles, &VrmMetadata::default()).expect("no-face VRM valid");
    assert!(extract_json_chunk(&no_face_vrm.bytes)["extensions"]["VRMC_vrm"]["expressions"]["preset"].as_object().unwrap().is_empty());
}
#[test]
fn physics_scripts_verify_unity_godot_ue5_python_and_web_node() {
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let payload = TinyNedoWebGpuPayload {
        version: "1.0.0".into(), mesh_name: "Skirt_Pleated".into(), particle_count: 2, vertex_to_particle: vec![0, 1],
        garment_meshes: vec!["Skirt_Pleated".into()], rest_particles: vec![[0.0, 0.9, 0.15], [0.0, 0.6, 0.22]],
        particles: vec![[0.0, 0.9, 0.15], [0.0, 0.6, 0.22]], welded_seams: Vec::new(), stretch_edges: vec![[0, 1]],
        rest_edge_lengths: vec![0.308], bend_pairs: Vec::new(), pins: vec![0],
        fabric_params: physics.cloth_specs[0].fabric.params(), clearance_m: 0.004, iterations: 6,
        colliders: vec![TinyNedoCollider { name: "Col_Hips".into(), shape: ColliderShapeKind::Capsule, point_a: [0.0, 0.92, 0.0], point_b: [0.0, 0.78, 0.0], radius: 0.125 }],
    };
    let bundle = render_physics_script_bundle("AnimeVanguard", &physics, &physics.wardrobe, Some(&payload)).unwrap();
    assert_eq!(bundle.web_tiny_nedo_runtime_mjs.matches("@binding(").count(), 10);
    assert!(bundle.web_tiny_nedo_runtime_mjs.contains("@binding(9) var<storage, read> anchor_pos: array<vec4<f32>>"));
    assert!(bundle.unity_physics_setup_cs.contains("RestLocalRotation") && bundle.unity_physics_setup_cs.contains("RestWorldDir"));
    assert!(bundle.unity_physics_setup_cs.contains("Quaternion.FromToRotation(restDir,") && bundle.unity_physics_setup_cs.contains("* restWorldRot"));
    assert!(!bundle.unity_physics_setup_cs.contains("* s.Bone.rotation"));
    assert!(bundle.unity_wardrobe_controller_cs.contains("T2A_Part_") && bundle.unity_wardrobe_controller_cs.contains("if (renderers.Count == 0) return false;"));
    assert!(bundle.godot_physics_setup_gd.contains("get_bone_rest") && bundle.godot_physics_setup_gd.contains("_project_colliders"));
    assert!(bundle.godot_physics_setup_gd.contains("_skeleton.set_bone_pose_rotation(bone_idx,"));
    assert!(bundle.godot_physics_setup_gd.contains("func set_wardrobe_zone_visible") && bundle.godot_physics_setup_gd.contains("MeshInstance3D"));
    let out_dir = std::env::temp_dir().join(format!("t2a_physics_b06_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    assert_eq!(write_physics_script_bundle(&out_dir, &bundle).unwrap().len(), 6);
    let py_check = r#"import importlib.util, sys
spec = importlib.util.spec_from_file_location("t2a_ue5", sys.argv[1]); mod = importlib.util.module_from_spec(spec); spec.loader.exec_module(mod)
from types import SimpleNamespace as Obj
class Props:
    def __init__(self, **props): self.p = props
    def get_editor_property(self, k): return self.p[k]
    def set_editor_property(self, k, v): self.p[k] = v
pa = Props(skeletal_body_setups=[]); sm = Props(physics_asset=pa)
def body(): return Props(bone_name="", agg_geom=Obj(sphyl_elems=[], sphere_elems=[]))
UE = Obj(Vector=lambda *v: Obj(x=v[0], y=v[1], z=v[2]), KSphylElem=Obj, KSphereElem=Obj, SkeletalBodySetup=body, logs=[], tags={}, saved=[])
UE.log = UE.logs.append
UE.EditorAssetLibrary = Obj(load_asset=lambda p: UE.EditorAssetLibrary.assets.get(p), set_metadata_tag=lambda a,k,v: UE.tags.update({k:v}), save_loaded_asset=UE.saved.append)
UE.EditorAssetLibrary.assets = {"/Game/Three2Asset/AnimeVanguard": sm, "/Game/Three2Asset/AnimeVanguard_PhysicsAsset": pa}
res = mod.run_physics_setup("/Game/Three2Asset", ue=UE, manifest_path=sys.argv[2])
assert res["appliedColliders"] == 5 and res["appliedTags"] == 4
assert sum(len(b.p["agg_geom"].sphyl_elems) for b in pa.p["skeletal_body_setups"]) == 4 and sum(len(b.p["agg_geom"].sphere_elems) for b in pa.p["skeletal_body_setups"]) == 1
UE.EditorAssetLibrary.assets = {}
for fn in [lambda: mod.run_physics_setup("/Game/Three2Asset", ue=UE, manifest_path=sys.argv[2]), lambda: mod.apply_physics_to_assets({"colliders": [{"name": "c", "boneName": "hips", "shape": "sphere", "offset": [0,0,0], "radius": 0.1}]}, Props(physics_asset=None), None, UE)]:
    try: fn(); raise AssertionError("expected RuntimeError")
    except RuntimeError: pass
"#;
    let py_out = Command::new("python").arg("-c").arg(py_check)
        .arg(out_dir.join("t2a_ue5_physics_import.py")).arg(out_dir.join("t2a_ue5_physics_manifest.json")).output().expect("python UE5 check");
    assert!(py_out.status.success(), "UE5 python check failed: {}", String::from_utf8_lossy(&py_out.stderr));
    let node_out = Command::new("node").arg("../../sandbox-js/tests/web_nedo_runtime.test.mjs").arg(out_dir.join("t2a_tiny_nedo_runtime.mjs")).output().expect("node TinyNedo check");
    let _ = std::fs::remove_dir_all(&out_dir);
    assert!(node_out.status.success(), "Web node check failed: {} {}", String::from_utf8_lossy(&node_out.stdout), String::from_utf8_lossy(&node_out.stderr));
}
fn multi_mesh_face() -> Vec<u8> {
    let mut parts = vec![make_submesh("face", "FaceSculpt", "head", "skin", 1.4)];
    for (side, x) in [("Left", 0.045), ("Right", -0.045)] {
        for (part, w, y, h, z) in [("Sclera",0.020,1.5,0.014,0.103),("Iris",0.011,1.5,0.011,0.105),
            ("UpperLash",0.019,1.514,0.001,0.106),("LowerLash",0.019,1.486,0.001,0.106),("Brow",0.017,1.53,0.002,0.1),
            ("EyeHighlight",0.002,1.505,0.002,0.107),("Lip",0.011,1.44,0.002,0.101)] {
            let name = format!("{side}{part}");
            let mut mesh = make_submesh(&name, &name, "head", "skin", 0.0);
            for p in mesh.positions.as_chunks_mut::<3>().0 { p[0] = x + p[0] * w / 0.12; p[1] = y + (p[1] - 0.12) * h / 0.12; p[2] = z; }
            parts.push(mesh);
        }
    }
    write_canonical_glb(&CanonicalGlbInput { asset_name: "Face", submeshes: &parts, materials: &[make_mat("skin","Skin",[255;4])],
        skeleton: &make_skeleton_ir("hips",build_humanoid_nodes()), generator: None, include_source_uv: false }).unwrap().bytes
}
fn eye_samples(doc: &gltf::Gltf, binds: &[Value]) -> ([usize;2], [usize;2]) {
    let (mut world, mut triangles) = (HashMap::new(), Vec::new());
    for scene in doc.scenes() { for node in scene.nodes() { collect_world_matrices(node, Mat4::IDENTITY, &mut world); } }
    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let name = mesh.name().unwrap();
        let layer = if name.contains("Iris") { 1 } else if name.contains("Sclera") || name.contains("Highlight") { 2 }
            else if name.contains("FaceSculpt") { 0 } else if ["Lash","Lid","Brow","Head"].iter().any(|s| name.contains(s)) { 3 } else { continue };
        for prim in mesh.primitives() {
            let reader = prim.reader(|_| doc.blob.as_deref());
            let mut pts: Vec<_> = reader.read_positions().unwrap().map(Vec3::from_array).collect();
            for b in binds.iter().filter(|b| b["node"] == node.index()) {
                let delta = reader.read_morph_targets().nth(b["index"].as_u64().unwrap() as usize).unwrap().0.unwrap();
                assert_eq!(delta.len(), pts.len());
                for (p,d) in pts.iter_mut().zip(delta) { *p += Vec3::from_array(d) * b["weight"].as_f64().unwrap() as f32; }
            }
            for p in &mut pts { *p = world[node.name().unwrap()].transform_point3(*p) * 6000.0; assert!(p.is_finite()); }
            for t in reader.read_indices().unwrap().into_u32().collect::<Vec<_>>().as_chunks::<3>().0 {
                triangles.push((layer, t.map(|i| pts[i as usize])));
            }
        }
    }
    let eyes = triangles.iter().filter(|(k,_)| matches!(k,1|2)).flat_map(|(_,t)| t.iter().copied());
    let lo = eyes.clone().reduce(Vec3::min).unwrap().floor();
    let size = (eyes.reduce(Vec3::max).unwrap().ceil() - lo).as_uvec3();
    let mut depth = vec![[f32::NEG_INFINITY;4]; (size.x * size.y) as usize];
    for (layer, tri) in triangles {
        let [a,b,c] = tri.map(|p| p - lo);
        let (u,v) = (b-a,c-a);
        let det = u.cross(v).z;
        if det.abs() < 1e-7 { continue; }
        let min = a.min(b).min(c).as_uvec3();
        let max = a.max(b).max(c).ceil().as_uvec3().min(size);
        for y in min.y..max.y { for x in min.x..max.x {
            let q = Vec3::new(x as f32 + 0.5,y as f32 + 0.5,0.0) - a;
            let (s,t) = (q.cross(v).z / det, u.cross(q).z / det);
            if s >= 0.0 && t >= 0.0 && s+t <= 1.0 {
                let d = &mut depth[(y*size.x+x) as usize][layer];
                *d = d.max(a.z + s*u.z + t*v.z);
            }
        } }
    }
    let (mut visible,mut exposed) = ([0;2],[0;2]);
    for (i,[skin,iris,white,lid]) in depth.into_iter().enumerate() {
        let side = usize::from(lo.x + (i % size.x as usize) as f32 + 0.5 < 0.0);
        visible[side] += usize::from(iris > skin.max(white).max(lid));
        exposed[side] += usize::from(iris.max(white) > skin);
    }
    (visible, exposed)
}
#[test]
fn full_blink_occludes_each_eye_in_front_projection() {
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    for name in ["fixture","anime_vanguard","anime_swapped","realistic_atelier"] {
        let path = format!("../../../out/hillclimb/pass4/{name}/canonical/asset.glb");
        let bytes = if name == "fixture" { multi_mesh_face() } else if std::path::Path::new(&path).exists() { std::fs::read(path).unwrap() } else { continue };
        let out = write_vrm1_glb(&bytes,&physics,&physics.mtoon_profiles,&VrmMetadata::default()).unwrap();
        let doc = gltf::Gltf::from_slice(&out.bytes).unwrap();
        let presets = &extract_json_chunk(&out.bytes)["extensions"]["VRMC_vrm"]["expressions"]["preset"];
        for key in ["happy","aa","ih","ou","ee","oh"] {
            assert!(presets[key]["morphTargetBinds"].as_array().unwrap().len() >= 15, "{name} {key} missing facial part");
        }
        for (key,closed) in [("rest",[false,false]),("blink",[true,true]),("blinkLeft",[true,false]),("blinkRight",[false,true])] {
            let (iris, exposed) = eye_samples(&doc, if key == "rest" { &[] } else { presets[key]["morphTargetBinds"].as_array().unwrap() });
            println!("{name} {key} iris={iris:?} uncovered={exposed:?}");
            for i in 0..2 { if closed[i] { assert_eq!((iris[i],exposed[i]),(0,0)); } else { assert!(iris[i] > 100); } }
        }
    }
}
