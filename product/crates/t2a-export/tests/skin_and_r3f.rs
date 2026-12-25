use std::collections::BTreeMap;
use std::io::Cursor;

use glam::{Mat4, Quat, Vec3};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::Value;
use t2a_export::{
    build_gltfpack_args, render_r3f_component_tsx, validate_canonical_glb, write_canonical_glb,
    write_r3f_component_bundle, CanonicalGlbInput, GltfpackOptions,
};
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, Box3Bounds, ConditionedSubmeshData, EncodedMaterialTextures,
    EngineTarget, ForwardAxis, KhrMaterialExtensionsIr, MaterialAlphaMode, MaterialRendererPath,
    PivotNormalization, SkeletonExtractionMethod, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind,
    TransformTrs, UpAxis, SCHEMA_VERSION,
};

fn parse_glb_json(glb: &[u8]) -> (Value, Vec<u8>) {
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json_val: Value = serde_json::from_slice(&glb[20..20 + json_len]).expect("parse json");
    let bin_hdr = 20 + json_len;
    let bin_len = u32::from_le_bytes(glb[bin_hdr..bin_hdr + 4].try_into().unwrap()) as usize;
    let bin = glb[bin_hdr + 8..bin_hdr + 8 + bin_len].to_vec();
    (json_val, bin)
}

fn trs(position: [f32; 3], rotation: [f32; 4], scale: [f32; 3]) -> TransformTrs {
    TransformTrs { position, rotation, scale }
}

fn id_trs() -> TransformTrs {
    trs([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0])
}

fn make_quad_submesh(id: &str, source_node_id: &str, mat_id: &str) -> ConditionedSubmeshData {
    ConditionedSubmeshData {
        id: id.to_string(),
        name: format!("SM_{id}"),
        source_node_id: source_node_id.to_string(),
        material_id: mat_id.to_string(),
        positions: vec![
            -0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 1.0, 0.0, -0.5, 1.0, 0.0,
        ],
        normals: [0.0, 0.0, 1.0].repeat(4),
        bake_uvs: vec![0.1, 0.1, 0.9, 0.1, 0.9, 0.9, 0.1, 0.9],
        source_uvs: Some(vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]),
        tangents: Some([1.0, 0.0, 0.0, 1.0].repeat(4)),
        colors: None,
        indices: vec![0, 1, 2, 0, 2, 3],
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

fn make_solid_material(id: &str, name: &str) -> EncodedMaterialTextures {
    let encode = |px: [u8; 4]| {
        let mut buf = Cursor::new(Vec::new());
        RgbaImage::from_pixel(8, 8, Rgba(px))
            .write_to(&mut buf, ImageFormat::Png)
            .expect("png");
        buf.into_inner()
    };
    let mut textures = BTreeMap::new();
    textures.insert(BakeChannelKind::BaseColor, encode([180, 120, 80, 255]));
    textures.insert(BakeChannelKind::Normal, encode([128, 128, 255, 255]));
    textures.insert(BakeChannelKind::Orm, encode([255, 128, 64, 255]));
    EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: id.to_string(),
            name: name.to_string(),
            source_material_type: "MeshStandardMaterial".to_string(),
            renderer_path: MaterialRendererPath::Webgl2Mrt,
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            metallic_factor: 0.25,
            roughness_factor: 0.5,
            emissive_factor: [0.0, 0.0, 0.0],
            extensions: KhrMaterialExtensionsIr::default(),
            channels: Vec::new(),
            uses_vertex_colors: false,
            uses_source_uv_transform: false,
            uses_world_space_shading: false,
            synthetic_ao_baked: false,
            diagnostics: Vec::new(),
        },
        textures_by_channel: textures,
        max_emissive_channel: 0.0,
        emissive_strength: 1.0,
        coverage_ratio: 1.0,
        dispersion: None,
    }
}

fn make_test_skeleton() -> SkeletonIr {
    let bone_tip_trs = trs([0.0, 1.2, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0]);
    let bone_tip_mat = Mat4::from_translation(Vec3::new(0.0, 1.2, 0.0));
    let rigid_rot = Quat::from_rotation_y(0.5);
    let rigid_trs = trs([1.5, 0.25, -0.5], rigid_rot.to_array(), [1.0, 1.0, 1.0]);
    let rigid_mat = Mat4::from_scale_rotation_translation(
        Vec3::ONE,
        rigid_rot,
        Vec3::new(1.5, 0.25, -0.5),
    );
    let mirror_trs = trs([-1.5, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [-1.0, 1.0, 1.0]);
    let mirror_mat = Mat4::from_scale_rotation_translation(
        Vec3::new(-1.0, 1.0, 1.0),
        Quat::IDENTITY,
        Vec3::new(-1.5, 0.0, 0.0),
    );
    let node = |id: &str, name: &str, kind: SkeletonNodeKind, parent: Option<&str>, children: Vec<&str>, lt: TransformTrs, wm: Mat4, meshes: Vec<&str>, det: f32| {
        SkeletonNodeIr {
            id: id.to_string(),
            name: name.to_string(),
            node_kind: kind,
            parent_id: parent.map(str::to_string),
            child_ids: children.into_iter().map(str::to_string).collect(),
            local_transform: lt,
            world_transform: lt,
            world_matrix: wm.to_cols_array(),
            local_bounds: None,
            world_bounds: None,
            pivot_origin: lt.position,
            mesh_ids: meshes.into_iter().map(str::to_string).collect(),
            primitive_spine_id: None,
            determinant: det,
            negative_scale: det < 0.0,
        }
    };
    SkeletonIr {
        schema_version: SCHEMA_VERSION.to_string(),
        root_node_id: "node_root".to_string(),
        extraction_method: SkeletonExtractionMethod::Hybrid,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0,
            unit_scale: 1.0,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            translation_offset: [0.0, 0.0, 0.0],
            normalized_bounds: Box3Bounds { min: [-2.0, 0.0, -1.0], max: [2.0, 2.0, 1.0] },
        },
        nodes: vec![
            node("node_root", "rig_root", SkeletonNodeKind::Group, None, vec!["bone_root", "rigid_node", "mirror_node"], id_trs(), Mat4::IDENTITY, vec![], 1.0),
            node("bone_root", "spine_base", SkeletonNodeKind::BoneHint, Some("node_root"), vec!["bone_tip"], id_trs(), Mat4::IDENTITY, vec![], 1.0),
            node("bone_tip", "spine_tip", SkeletonNodeKind::BoneHint, Some("bone_root"), vec![], bone_tip_trs, bone_tip_mat, vec![], 1.0),
            node("rigid_node", "turret_pod", SkeletonNodeKind::Mesh, Some("node_root"), vec![], rigid_trs, rigid_mat, vec!["sub_rigid"], 1.0),
            node("mirror_node", "wing_mirror", SkeletonNodeKind::Mesh, Some("node_root"), vec![], mirror_trs, mirror_mat, vec!["sub_mirror"], -1.0),
        ],
        primitive_spines: Vec::new(),
        curve_skeleton_joints: Vec::new(),
        symmetry_pairs: Vec::new(),
    }
}

#[test]
fn skinned_mesh_rigid_hierarchy_and_r3f_component_export() {
    let skeleton = make_test_skeleton();
    let mat = make_solid_material("mat_0", "Armor");

    let mut skinned = make_quad_submesh("sub_skin", "bone_root", "mat_0");
    skinned.skin_joints = Some([0, 1, 0, 0].repeat(4));
    skinned.skin_weights = Some([0.75, 0.25, 0.0, 0.0].repeat(4));
    skinned.skin_bone_node_ids = vec!["bone_root".to_string(), "bone_tip".to_string()];

    let rigid = make_quad_submesh("sub_rigid", "rigid_node", "mat_0");
    let rigid_orig_pos = rigid.positions.clone();
    let mirror = make_quad_submesh("sub_mirror", "mirror_node", "mat_0");

    let out = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "HeroRig",
        submeshes: &[skinned, rigid, mirror],
        materials: &[mat],
        skeleton: &skeleton,
        generator: Some("three2asset-test"),
        include_source_uv: true,
    })
    .expect("write canonical glb");

    let val = validate_canonical_glb(&out.bytes).expect("validate glb");
    assert!(val.valid, "invalid glb: {:?}", val.issues);

    let (json, bin) = parse_glb_json(&out.bytes);
    let skins = json["skins"].as_array().expect("skins array");
    assert_eq!(skins.len(), 1);
    assert_eq!(skins[0]["joints"].as_array().unwrap().len(), 2);

    let ibm_acc_idx = skins[0]["inverseBindMatrices"].as_u64().unwrap() as usize;
    let ibm_bv_idx = json["accessors"][ibm_acc_idx]["bufferView"].as_u64().unwrap() as usize;
    assert!(
        json["bufferViews"][ibm_bv_idx].get("target").is_none(),
        "glTF 2.0 forbids bufferView.target on inverseBindMatrices"
    );
    let off = json["bufferViews"][ibm_bv_idx]["byteOffset"].as_u64().unwrap() as usize;
    let tip_ibm_floats: [f32; 16] = std::array::from_fn(|k| {
        let b = off + 64 + k * 4;
        f32::from_le_bytes(bin[b..b + 4].try_into().unwrap())
    });
    let prod = Mat4::from_translation(Vec3::new(0.0, 1.2, 0.0)) * Mat4::from_cols_array(&tip_ibm_floats);
    assert!((prod - Mat4::IDENTITY).abs_diff_eq(Mat4::ZERO, 1.0e-5));

    let nodes = json["nodes"].as_array().unwrap();
    let rigid_skel = nodes.iter().find(|n| n["name"] == "turret_pod").unwrap();
    let rigid_children = rigid_skel["children"].as_array().expect("rigid child under skeleton node");
    let rigid_mesh_node = &nodes[rigid_children[0].as_u64().unwrap() as usize];
    assert_eq!(rigid_mesh_node["name"], "SM_sub_rigid");
    let rigid_mesh_idx = rigid_mesh_node["mesh"].as_u64().unwrap() as usize;
    let pos_acc_idx = json["meshes"][rigid_mesh_idx]["primitives"][0]["attributes"]["POSITION"].as_u64().unwrap() as usize;
    let pos_bv = &json["bufferViews"][json["accessors"][pos_acc_idx]["bufferView"].as_u64().unwrap() as usize];
    let p_off = pos_bv["byteOffset"].as_u64().unwrap() as usize;
    let p0_local = Vec3::new(
        f32::from_le_bytes(bin[p_off..p_off + 4].try_into().unwrap()),
        f32::from_le_bytes(bin[p_off + 4..p_off + 8].try_into().unwrap()),
        f32::from_le_bytes(bin[p_off + 8..p_off + 12].try_into().unwrap()),
    );
    let rigid_mat = Mat4::from_scale_rotation_translation(
        Vec3::ONE,
        Quat::from_rotation_y(0.5),
        Vec3::new(1.5, 0.25, -0.5),
    );
    let p0_world = rigid_mat.transform_point3(p0_local);
    let expected = Vec3::new(rigid_orig_pos[0], rigid_orig_pos[1], rigid_orig_pos[2]);
    assert!((p0_world - expected).length() < 1.0e-4);

    let mirror_node = nodes.iter().find(|n| n["name"] == "SM_sub_mirror").unwrap();
    assert_eq!(mirror_node["extras"]["three2assetBoundNodeId"], "mirror_node");

    let (comp_name, tsx) =
        render_r3f_component_tsx(&out.bytes, "HeroRig", "./asset_r3f.glb").expect("render tsx");
    assert_eq!(comp_name, "HeroRig");
    assert!(tsx.contains("import type { ThreeElements } from \"@react-three/fiber\";"));
    assert!(tsx.contains("ThreeElements[\"group\"]"));
    assert!(!tsx.contains("JSX.IntrinsicElements"));
    assert!(tsx.contains("useGLTF"));
    assert!(tsx.contains("<skinnedMesh"));
    assert!(tsx.contains("<mesh"));
    assert!(tsx.contains("useGLTF.preload"));

    let dir = std::env::temp_dir().join(format!("t2a_r3f_bundle_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bundle = write_r3f_component_bundle(&out.bytes, "hero-rig", &dir, "./asset_r3f.glb")
        .expect("write r3f bundle");
    assert!(bundle.tsx_path.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gltfpack_web_splits_ktx2_and_r3f_stays_usegltf_compatible() {
    let opts = GltfpackOptions {
        web_max_texture_size: Some(2048),
        ..GltfpackOptions::default()
    };
    let web_args = build_gltfpack_args(EngineTarget::Web, &opts).expect("web args");
    assert!(!web_args.contains(&"-tc".to_string()), "{web_args:?}");
    assert!(!web_args.contains(&"-tw".to_string()), "{web_args:?}");
    assert!(web_args.contains(&"-noq".to_string()), "{web_args:?}");
    assert!(web_args.windows(2).any(|w| w == ["-tu", "normal,attrib"]), "{web_args:?}");
    assert!(web_args.windows(2).any(|w| w == ["-tq", "10"]), "{web_args:?}");
    assert!(web_args.windows(2).any(|w| w == ["-tl", "2048"]), "{web_args:?}");

    let r3f_args = build_gltfpack_args(EngineTarget::R3f, &opts).expect("r3f args");
    assert!(r3f_args.contains(&"-cc".to_string()), "{r3f_args:?}");
    assert!(r3f_args.contains(&"-noq".to_string()), "{r3f_args:?}");
    assert!(
        !r3f_args.contains(&"-tc".to_string())
            && !r3f_args.contains(&"-tu".to_string())
            && !r3f_args.contains(&"-tw".to_string())
            && !r3f_args.contains(&"-tl".to_string()),
        "{r3f_args:?}"
    );
}

#[test]
fn rigid_mesh_and_skeleton_same_name_disambiguates_for_r3f_usegltf() {
    let mut skeleton = make_test_skeleton();
    let mat = make_solid_material("mat_0", "Armor");
    let mut same_name = make_quad_submesh("sub_rigid", "rigid_node", "mat_0");
    same_name.name = "turret_pod".to_string();
    skeleton.nodes.retain(|n| matches!(n.id.as_str(), "node_root" | "rigid_node"));
    skeleton.nodes[0].child_ids = vec!["rigid_node".to_string()];

    let out = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "SameNameRig",
        submeshes: &[same_name],
        materials: &[mat],
        skeleton: &skeleton,
        generator: Some("three2asset-test"),
        include_source_uv: false,
    })
    .expect("write glb");

    let (json, _) = parse_glb_json(&out.bytes);
    let node_names: Vec<&str> = json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["name"].as_str())
        .collect();
    let unique_names: std::collections::HashSet<&str> = node_names.iter().copied().collect();
    assert_eq!(node_names.len(), unique_names.len(), "duplicate glTF node names: {node_names:?}");

    let (_, tsx) = render_r3f_component_tsx(&out.bytes, "SameNameRig", "./asset_r3f.glb").expect("tsx");
    assert!(tsx.contains("turret_pod_mesh: THREE.Mesh;"), "expected unique mesh node in tsx:\n{tsx}");
    assert!(tsx.contains("geometry={nodes.turret_pod_mesh.geometry}"), "expected unique geometry lookup:\n{tsx}");
}

#[test]
fn duplicate_and_unnamed_materials_disambiguate_in_glb_and_r3f_tsx() {
    let mut skeleton = make_test_skeleton();
    skeleton.nodes.retain(|n| n.id == "node_root");
    skeleton.nodes[0].child_ids.clear();

    let m0 = make_solid_material("mat_0", "MeshStandardMaterial");
    let m1 = make_solid_material("mat_1", "MeshStandardMaterial");
    let m2 = make_solid_material("mat_2", "MeshStandardMaterial");
    let m3 = make_solid_material("mat_3", "");
    let m4 = make_solid_material("mat_4", "");

    let s0 = make_quad_submesh("sub_red", "node_root", "mat_0");
    let s1 = make_quad_submesh("sub_green", "node_root", "mat_1");
    let s2 = make_quad_submesh("sub_blue", "node_root", "mat_2");
    let s3 = make_quad_submesh("sub_blank_a", "node_root", "mat_3");
    let s4 = make_quad_submesh("sub_blank_b", "node_root", "mat_4");

    let out = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "MultiUnnamedR3f",
        submeshes: &[s0, s1, s2, s3, s4],
        materials: &[m0, m1, m2, m3, m4],
        skeleton: &skeleton,
        generator: Some("three2asset-test"),
        include_source_uv: false,
    })
    .expect("write glb");

    let (json, _) = parse_glb_json(&out.bytes);
    let mat_names: Vec<&str> = json["materials"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["name"].as_str())
        .collect();
    assert_eq!(
        mat_names,
        vec![
            "MeshStandardMaterial",
            "MeshStandardMaterial_2",
            "MeshStandardMaterial_3",
            "Material",
            "Material_2",
        ]
    );

    let (_, tsx) = render_r3f_component_tsx(&out.bytes, "MultiUnnamedR3f", "./asset_r3f.glb").expect("tsx");
    for expected in [
        "material={materials.MeshStandardMaterial}",
        "material={materials.MeshStandardMaterial_2}",
        "material={materials.MeshStandardMaterial_3}",
        "material={materials.Material}",
        "material={materials.Material_2}",
    ] {
        assert!(tsx.contains(expected), "missing `{expected}` in generated tsx:\n{tsx}");
    }
}
