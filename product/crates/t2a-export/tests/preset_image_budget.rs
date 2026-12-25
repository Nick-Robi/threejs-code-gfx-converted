mod common {
    pub mod cube;
    pub mod glb_images;
    pub mod pbr_material;
    pub mod png;
    pub mod skeleton;
    pub mod temp;
}

use std::collections::BTreeMap;
use std::fs;

use gltf::binary::Glb;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::Value;
use t2a_export::{
    discover_blender, discover_gltfpack, optimize_glb_images_bytes_with_budget,
    pack_roblox_textures, pack_ue5_textures, pack_unity_textures, run_blender_convert_engines,
    write_canonical_glb, write_canonical_glb_to_file, BlenderBridgeConfig, BlenderConvertRequest,
    CanonicalGlbInput, GlbImageBudget,
};
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, Box3Bounds, ConditionedSubmeshData, EncodedMaterialTextures,
    EngineTarget, ForwardAxis, KhrMaterialExtensionsIr, MaterialAlphaMode, MaterialRendererPath,
    PivotNormalization, SkeletonExtractionMethod, SkeletonIr, UpAxis,
};

use common::cube::make_watertight_cube_submesh;
use common::glb_images::{decode_glb_images, encode_legacy_rgba8_png};
use common::pbr_material::make_baked_pbr_material;
use common::skeleton::make_test_skeleton;
use common::temp::fresh_temp_dir;

#[test]
fn engine_packers_emit_rgb8_and_blender_roblox_isolates_shared_images_from_usdz() {
    let dir = fresh_temp_dir("packer_rgb8_blender");
    let sub = make_watertight_cube_submesh("cube", "m1", false);
    let mut mat = make_baked_pbr_material("m1", "IsoMat", false);
    let img_2k = RgbaImage::from_pixel(2048, 2048, Rgba([180, 90, 45, 255]));
    mat.textures_by_channel.insert(BakeChannelKind::BaseColor, encode_legacy_rgba8_png(&img_2k));
    mat.textures_by_channel.insert(
        BakeChannelKind::Normal,
        encode_legacy_rgba8_png(&RgbaImage::from_pixel(2048, 2048, Rgba([128, 128, 255, 255]))),
    );
    mat.textures_by_channel.insert(
        BakeChannelKind::Orm,
        encode_legacy_rgba8_png(&RgbaImage::from_pixel(2048, 2048, Rgba([255, 128, 32, 255]))),
    );

    let ue5_dir = dir.join("ue5_pack");
    let ue5 = pack_ue5_textures(std::slice::from_ref(&mat), &ue5_dir).unwrap();
    assert_eq!(fs::read(ue5_dir.join(&ue5.materials["IsoMat"]["base_color"])).unwrap()[25], 2);
    assert_eq!(fs::read(ue5_dir.join(&ue5.materials["IsoMat"]["normal_dx"])).unwrap()[25], 2);

    let unity_dir = dir.join("unity_pack");
    let unity = pack_unity_textures(std::slice::from_ref(&mat), &unity_dir).unwrap();
    assert_eq!(fs::read(unity_dir.join(&unity.materials["IsoMat"]["base_map"])).unwrap()[25], 2);
    assert_eq!(fs::read(unity_dir.join(&unity.materials["IsoMat"]["urp_metallic_smoothness"])).unwrap()[25], 6);

    let rbx_dir = dir.join("rbx_pack");
    let rbx = pack_roblox_textures(std::slice::from_ref(&mat), std::slice::from_ref(&sub), &rbx_dir, 1024).unwrap();
    assert_eq!(fs::read(rbx_dir.join(&rbx.materials["IsoMat"].color_map)).unwrap()[25], 2);

    if discover_blender(None).is_some() {
        let skel = make_test_skeleton();
        let in_glb = dir.join("canonical_2k.glb");
        write_canonical_glb_to_file(
            &CanonicalGlbInput {
                asset_name: "Iso2K",
                submeshes: &[sub],
                materials: &[mat],
                skeleton: &skel,
                generator: None,
                include_source_uv: false,
            },
            &in_glb,
        )
        .unwrap();
        let cfg = BlenderBridgeConfig { gltfpack_path: discover_gltfpack(None), ..Default::default() };
        let conv_dir = dir.join("presets");
        let conv = run_blender_convert_engines(
            &cfg,
            &BlenderConvertRequest {
                input_glb: in_glb,
                out_dir: conv_dir.clone(),
                targets: vec![EngineTarget::Roblox, EngineTarget::Usdz],
                roblox_studs: false,
                roblox_max_res: 1024,
            },
        )
        .expect("blender roblox + usdz");
        assert!(conv.ok);
        let rbx_glb = fs::read(conv_dir.join("roblox/asset_roblox.glb")).unwrap();
        for png in decode_glb_images(&rbx_glb) {
            let decoded = image::load_from_memory(&png).unwrap();
            assert!(decoded.width() <= 1024 && decoded.height() <= 1024);
        }
        assert!(conv_dir.join("usdz/asset.usdz").is_file());
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn glb_image_budget_folds_near_constant_and_scales_by_role_and_area() {
    let make_gradient_png = |dim: u32, seed: u32| -> Vec<u8> {
        let mut img = RgbaImage::new(dim, dim);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgba([
                ((x * 7 + seed * 13) % 255) as u8,
                ((y * 11 + seed * 29) % 255) as u8,
                (((x + y) * 5 + seed * 41) % 255) as u8,
                255,
            ]);
        }
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png)
            .expect("png");
        out
    };

    let make_flat_jitter_png = |dim: u32| -> Vec<u8> {
        let mut img = RgbaImage::new(dim, dim);
        for (x, _y, px) in img.enumerate_pixels_mut() {
            let v = if x % 2 == 0 { 120 } else { 121 };
            *px = Rgba([v, 180, 90, 255]);
        }
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png)
            .expect("png");
        out
    };

    let make_sub = |id: &str, mat: &str, scale: f32| ConditionedSubmeshData {
        id: id.to_string(),
        name: id.to_string(),
        source_node_id: format!("node_{id}"),
        material_id: mat.to_string(),
        positions: vec![0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, scale, 0.0],
        normals: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
        bake_uvs: vec![0.1, 0.1, 0.9, 0.1, 0.1, 0.9],
        source_uvs: None,
        tangents: Some(vec![1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0]),
        colors: None,
        indices: vec![0, 1, 2],
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    };

    let make_mat = |id: &str, base: Vec<u8>, orm: Vec<u8>| {
        let mut textures_by_channel = BTreeMap::new();
        textures_by_channel.insert(BakeChannelKind::BaseColor, base);
        textures_by_channel.insert(BakeChannelKind::Orm, orm);
        EncodedMaterialTextures {
            material_ir: BakedMaterialIr {
                id: id.to_string(),
                name: id.to_string(),
                source_material_type: "MeshStandardMaterial".to_string(),
                renderer_path: MaterialRendererPath::Webgl2Mrt,
                alpha_mode: MaterialAlphaMode::Opaque,
                alpha_cutoff: 0.5,
                double_sided: false,
                base_color_factor: [1.0, 1.0, 1.0, 1.0],
                metallic_factor: 0.0,
                roughness_factor: 1.0,
                emissive_factor: [0.0, 0.0, 0.0],
                extensions: KhrMaterialExtensionsIr::default(),
                channels: Vec::new(),
                uses_vertex_colors: false,
                uses_source_uv_transform: false,
                uses_world_space_shading: false,
                synthetic_ao_baked: false,
                diagnostics: Vec::new(),
            },
            textures_by_channel,
            max_emissive_channel: 0.0,
            emissive_strength: 1.0,
            coverage_ratio: 1.0,
            dispersion: None,
        }
    };

    let mats = vec![
        make_mat("m_hero", make_gradient_png(256, 1), make_gradient_png(256, 2)),
        make_mat("m_trim1", make_flat_jitter_png(64), make_gradient_png(256, 3)),
        make_mat("m_trim2", make_gradient_png(256, 4), make_gradient_png(256, 5)),
        make_mat("m_trim3", make_gradient_png(256, 6), make_gradient_png(256, 7)),
    ];
    let subs = vec![
        make_sub("hero", "m_hero", 10.0),
        make_sub("trim1", "m_trim1", 0.1),
        make_sub("trim2", "m_trim2", 0.1),
        make_sub("trim3", "m_trim3", 0.1),
    ];
    let skeleton = SkeletonIr {
        schema_version: "1.0.0".to_string(),
        root_node_id: "root".to_string(),
        extraction_method: SkeletonExtractionMethod::Analytical,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0,
            translation_offset: [0.0, 0.0, 0.0],
            unit_scale: 1.0,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds { min: [0.0, 0.0, 0.0], max: [10.0, 10.0, 0.1] },
        },
        nodes: Vec::new(),
        primitive_spines: Vec::new(),
        curve_skeleton_joints: Vec::new(),
        symmetry_pairs: Vec::new(),
    };
    let canonical = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "budget_test",
        submeshes: &subs,
        materials: &mats,
        skeleton: &skeleton,
        generator: None,
        include_source_uv: false,
    })
    .expect("write canonical");

    let budget = GlbImageBudget {
        base_color_max: 256,
        normal_max: 128,
        orm_max: 128,
        emissive_max: 128,
        extra_max: 128,
        min_dim: 64,
        fold_near_constant_tol: 2,
    };
    let (out_bytes, report) =
        optimize_glb_images_bytes_with_budget(&canonical.bytes, budget).expect("budget opt");
    assert!(report.output_bytes < report.input_bytes);

    let parsed = Glb::from_slice(&out_bytes).expect("parse glb");
    let root: Value = serde_json::from_slice(&parsed.json).expect("json");
    let bin = parsed.bin.as_deref().expect("bin");
    let imgs = root["images"].as_array().expect("images");
    let bvs = root["bufferViews"].as_array().expect("bvs");
    let dims_for = |mat_idx: usize, is_orm: bool| -> (u32, u32) {
        let tex_idx = if is_orm {
            root["materials"][mat_idx]["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"]
                .as_u64()
                .expect("orm tex") as usize
        } else {
            root["materials"][mat_idx]["pbrMetallicRoughness"]["baseColorTexture"]["index"]
                .as_u64()
                .expect("bc tex") as usize
        };
        let src = root["textures"][tex_idx]["source"].as_u64().expect("src") as usize;
        let bv = imgs[src]["bufferView"].as_u64().expect("bv") as usize;
        let off = bvs[bv]["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = bvs[bv]["byteLength"].as_u64().expect("len") as usize;
        image::load_from_memory_with_format(&bin[off..off + len], ImageFormat::Png)
            .expect("decode")
            .to_rgba8()
            .dimensions()
    };

    assert_eq!(dims_for(0, false), (256, 256), "hero BaseColor kept full budget");
    assert_eq!(dims_for(0, true), (128, 128), "hero ORM capped at orm_max=128");
    assert_eq!(dims_for(1, false), (4, 4), "near-constant BaseColor folded to 4x4");
    assert_eq!(dims_for(2, false), (64, 64), "tiny-area BaseColor downscaled to min_dim=64");
}
