use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gltf::binary::{Glb, Header};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{json, Value};
use t2a_export::{
    build_gltfpack_lod_args, optimize_glb_images_bytes_with_budget,
    prune_degenerate_lod_triangles, resize_rgba_box_srgb, write_canonical_glb, CanonicalGlbInput,
    GlbImageBudget,
};
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, Box3Bounds, ConditionedSubmeshData, EncodedMaterialTextures,
    ForwardAxis, KhrMaterialExtensionsIr, MaterialAlphaMode, MaterialRendererPath,
    PivotNormalization, SkeletonExtractionMethod, SkeletonIr, UpAxis,
};

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("t2a_export_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn build_gltfpack_lod_args_matches_engine_preset_flags() {
    let args = build_gltfpack_lod_args(Path::new("in.glb"), Path::new("out_lod1.glb"), 0.5, 0.02);
    assert_eq!(
        args,
        vec![
            "-i",
            "in.glb",
            "-o",
            "out_lod1.glb",
            "-noq",
            "-si",
            "0.50",
            "-se",
            "0.020",
            "-slb",
            "-sv",
            "-kv",
            "-kn",
            "-km",
            "-ke"
        ]
    );
}

#[test]
fn resize_rgba_box_srgb_preserves_linear_light_energy() {
    let mut checker = RgbaImage::new(8, 8);
    for (x, y, px) in checker.enumerate_pixels_mut() {
        let v = if (x + y) % 2 == 0 { 0 } else { 255 };
        *px = Rgba([v, v, v, 255]);
    }
    let down = resize_rgba_box_srgb(&checker, 4, 4);
    for px in down.pixels() {
        assert!((186..=189).contains(&px[0]), "expected linear half-energy ~188, got {}", px[0]);
        assert_eq!(px[3], 255);
    }

    let mut png_bytes = Vec::new();
    checker
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), ImageFormat::Png)
        .expect("encode checkerboard png");
    let mut textures_by_channel = BTreeMap::new();
    textures_by_channel.insert(BakeChannelKind::BaseColor, png_bytes);
    let mats = vec![EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: "m_chk".to_string(),
            name: "CheckerMat".to_string(),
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
    }];
    let subs = vec![ConditionedSubmeshData {
        id: "tri".to_string(),
        name: "tri".to_string(),
        source_node_id: "node_tri".to_string(),
        material_id: "m_chk".to_string(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        normals: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
        bake_uvs: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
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
    }];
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
            normalized_bounds: Box3Bounds { min: [0.0, 0.0, 0.0], max: [1.0, 1.0, 0.0] },
        },
        nodes: Vec::new(),
        primitive_spines: Vec::new(),
        curve_skeleton_joints: Vec::new(),
        symmetry_pairs: Vec::new(),
    };
    let glb = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "srgb_chk",
        submeshes: &subs,
        materials: &mats,
        skeleton: &skeleton,
        generator: None,
        include_source_uv: false,
    })
    .expect("write canonical");
    let budget = GlbImageBudget {
        base_color_max: 4,
        normal_max: 4,
        orm_max: 4,
        emissive_max: 4,
        extra_max: 4,
        min_dim: 4,
        fold_near_constant_tol: 0,
    };
    let (opt_bytes, _rep) =
        optimize_glb_images_bytes_with_budget(&glb.bytes, budget).expect("optimize");
    let parsed = Glb::from_slice(&opt_bytes).expect("parse");
    let root: Value = serde_json::from_slice(&parsed.json).expect("json");
    let bin = parsed.bin.as_deref().expect("bin");
    let bv = root["images"][0]["bufferView"].as_u64().expect("bv") as usize;
    let off = root["bufferViews"][bv]["byteOffset"].as_u64().unwrap_or(0) as usize;
    let len = root["bufferViews"][bv]["byteLength"].as_u64().expect("len") as usize;
    let img = image::load_from_memory_with_format(&bin[off..off + len], ImageFormat::Png)
        .expect("decode")
        .to_rgba8();
    assert!((186..=189).contains(&img.get_pixel(0, 0)[0]), "BaseColor must downscale in linear light");
}

#[test]
fn prune_degenerate_lod_triangles_drops_collinear_slivers() {
    let dir = temp_test_dir("prune_lod_slivers");
    let glb_path = dir.join("lod_sliver.glb");
    let positions: &[[f32; 3]] = &[
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.01, 0.0, 1.0],
        [0.02, 1.0e-12, 1.0],
    ];
    let indices: &[u16] = &[0, 1, 2, 3, 4, 5];
    let mut bin = Vec::new();
    for p in positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let idx_off = bin.len();
    for idx in indices {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let idx_len = indices.len() * 2;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let root = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1, "mode": 4 }] }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 6, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 1.0] },
            { "bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR", "min": [0], "max": [5] }
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": idx_off },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
        ],
        "buffers": [{ "byteLength": bin.len() }]
    });
    let raw = Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: Cow::Owned(serde_json::to_vec(&root).expect("serialize glb json")),
        bin: Some(Cow::Owned(bin)),
    }
    .to_vec()
    .expect("pack glb");
    fs::write(&glb_path, &raw).expect("write test glb");

    let pruned = prune_degenerate_lod_triangles(&glb_path).expect("prune degenerate lod triangles");
    assert_eq!(pruned, 1, "must prune the single collinear sliver triangle");

    let after_bytes = fs::read(&glb_path).expect("read pruned glb");
    let after = Glb::from_slice(&after_bytes).expect("parse pruned glb");
    let after_root: Value = serde_json::from_slice(&after.json).expect("json");
    assert_eq!(after_root["accessors"][1]["count"], json!(3));
    assert_eq!(after_root["accessors"][1]["min"], json!([0]));
    assert_eq!(after_root["accessors"][1]["max"], json!([2]));
    let doc = gltf::Gltf::from_slice(&after_bytes).expect("valid pruned glTF");
    assert_eq!(doc.meshes().count(), 1);
    let _ = fs::remove_dir_all(&dir);
}
