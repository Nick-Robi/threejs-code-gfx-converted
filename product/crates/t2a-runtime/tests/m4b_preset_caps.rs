use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use t2a_export::{
    build_gltfpack_args, build_headless_recipe, discover_gltfpack, GltfpackOptions, RecipeBuildInput,
};
use t2a_geom::{condition_raw_scene_with_material_resolutions, encode_f32_b64, encode_u32_b64};
use t2a_gpu::encode_rgba8_png;
use t2a_ir::sha256_hex;
use t2a_runtime::pipeline_export::{run_canonical_and_engine_exports, ExportStageInput};
use t2a_types::{
    AssetIr, BakeChannelKind, BakePassConfig, BakedMaterialIr, BakedTextureFormat, Box3Bounds,
    ColorSpace, ConversionOptions, DisplacementReadbackStats, EncodedMaterialTextures,
    EngineTarget, ForwardAxis, InstanceExpansionStats, KhrMaterialExtensionsIr, MaterialAlphaMode,
    MaterialBakeIr, MaterialRendererPath, PivotNormalization, RawMaterialPbrMetadata,
    RawMaterialSummary, RawSceneExtract, RawScenePart, RendererMode, SkeletonExtractionMethod,
    SkeletonIr, SourceInputKind, SsaaFactor, TextureChannelDescriptor, TextureResolution, UpAxis,
    SCHEMA_VERSION,
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn scratch_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-m4b-caps-{label}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir scratch");
    dir
}

fn glb_chunks(bytes: &[u8]) -> (Value, &[u8]) {
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json_val: Value = serde_json::from_slice(&bytes[20..20 + json_len]).expect("glb json");
    let bin_hdr = 20 + json_len;
    let bin_len = u32::from_le_bytes(bytes[bin_hdr..bin_hdr + 4].try_into().unwrap()) as usize;
    let bin = &bytes[bin_hdr + 8..bin_hdr + 8 + bin_len];
    (json_val, bin)
}

fn embedded_png_headers(glb_bytes: &[u8]) -> Vec<(u32, u32, u8)> {
    let (root, bin) = glb_chunks(glb_bytes);
    let images = root["images"].as_array().cloned().unwrap_or_default();
    let bvs = root["bufferViews"].as_array().cloned().unwrap_or_default();
    let mut out = Vec::with_capacity(images.len());
    for img in &images {
        let bv_idx = img["bufferView"].as_u64().expect("image bufferView") as usize;
        let bv = &bvs[bv_idx];
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = bv["byteLength"].as_u64().unwrap_or(0) as usize;
        let raw = &bin[off..off + len];
        assert_eq!(&raw[..8], b"\x89PNG\r\n\x1a\n", "expected PNG magic");
        assert_eq!(&raw[12..16], b"IHDR", "expected PNG IHDR");
        let w = u32::from_be_bytes(raw[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(raw[20..24].try_into().unwrap());
        out.push((w, h, raw[25]));
    }
    out
}

fn build_fixture_extract() -> RawSceneExtract {
    let positions = vec![-0.5, 0.0, -0.5, 0.5, 0.0, -0.5, 0.5, 0.0, 0.5, -0.5, 0.0, 0.5];
    let normals = [0.0f32, 1.0, 0.0].repeat(4);
    let uvs = vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0];
    let indices = vec![0u32, 2, 1, 0, 3, 2];
    let world_matrix = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    RawSceneExtract {
        parts: vec![RawScenePart {
            vertex_class_b64: None,
            id: "big_quad".to_string(),
            name: "big_quad".to_string(),
            source_node_id: "node_big".to_string(),
            material_id: "mat_big".to_string(),
            world_matrix,
            baked_instance_color: false,
            material_vertex_colors: false,
            material_mutates_vertex_normals: false,
            displaced_vertex_count: 0,
            vertex_count: 4,
            triangle_count: 2,
            positions_b64: encode_f32_b64(&positions),
            normals_b64: Some(encode_f32_b64(&normals)),
            bake_local_positions_b64: None,
            bake_local_normals_b64: None,
            uvs_b64: Some(encode_f32_b64(&uvs)),
            colors_b64: None,
            indices_b64: encode_u32_b64(&indices),
            skin_joints_b64: None,
            skin_weights_b64: None,
            skin_bone_node_ids: Vec::new(),
            skin_inverse_bind_matrices: None,
        }],
        materials: vec![RawMaterialSummary {
            material_id: "mat_big".to_string(),
            name: "mat_big".to_string(),
            source_material_type: "MeshStandardMaterial".to_string(),
            is_node_material: false,
            renderer_path: MaterialRendererPath::Webgl2Mrt,
            pbr: RawMaterialPbrMetadata {
                alpha_mode: MaterialAlphaMode::Opaque,
                alpha_cutoff: 0.5,
                double_sided: false,
                uses_vertex_colors: false,
                uses_source_uv_transform: false,
                uses_world_space_shading: false,
                base_color_factor: [1.0, 1.0, 1.0, 1.0],
                metallic_factor: 0.0,
                roughness_factor: 0.5,
                emissive_factor: [0.0, 0.0, 0.0],
                dispersion: None,
                extensions: KhrMaterialExtensionsIr::default(),
                diagnostics: Vec::new(),
            },
        }],
        instance_stats: InstanceExpansionStats::default(),
        displacement_stats: DisplacementReadbackStats::default(),
        skeleton: SkeletonIr {
            schema_version: SCHEMA_VERSION.to_string(),
            root_node_id: "root".to_string(),
            extraction_method: SkeletonExtractionMethod::Analytical,
            pivot_normalization: PivotNormalization {
                original_min_y: 0.0,
                translation_offset: [0.0, 0.0, 0.0],
                unit_scale: 1.0,
                up_axis: UpAxis::PlusY,
                forward_axis: ForwardAxis::MinusZ,
                normalized_bounds: Box3Bounds {
                    min: [-0.5, 0.0, -0.5],
                    max: [0.5, 0.1, 0.5],
                },
            },
            nodes: Vec::new(),
            primitive_spines: Vec::new(),
            curve_skeleton_joints: Vec::new(),
            symmetry_pairs: Vec::new(),
        },
    }
}

#[test]
fn preset_export_glb_flags_and_texture_size_caps() {
    let gp_default = GltfpackOptions::default();
    let unity_args = build_gltfpack_args(EngineTarget::Unity, &gp_default).unwrap();
    assert!(!unity_args
        .iter()
        .any(|a| matches!(a.as_str(), "-cz" | "-tc" | "-tu" | "-tw" | "-cc")));
    let r3f_args = build_gltfpack_args(EngineTarget::R3f, &gp_default).unwrap();
    assert!(!r3f_args.iter().any(|a| matches!(a.as_str(), "-tc" | "-tu" | "-tl")));
    assert!(r3f_args.contains(&"-noq".to_string()));
    for t in [EngineTarget::Godot, EngineTarget::Ue5, EngineTarget::Roblox] {
        let args = build_gltfpack_args(t, &gp_default).unwrap();
        assert!(args.contains(&"-noq".to_string()));
        assert!(!args.iter().any(|a| matches!(a.as_str(), "-tc" | "-tu" | "-tw")));
    }

    let raw = build_fixture_extract();
    let opts = ConversionOptions {
        targets: vec![
            EngineTarget::CanonicalGlb,
            EngineTarget::Ue5,
            EngineTarget::Unity,
            EngineTarget::Godot,
            EngineTarget::Roblox,
            EngineTarget::R3f,
            EngineTarget::Web,
        ],
        resolution: TextureResolution::Res2048,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: false,
        ..ConversionOptions::default()
    };
    let cond = condition_raw_scene_with_material_resolutions(&raw, &opts, &BTreeMap::new()).unwrap();
    let dim = 2560u32;
    let mut rgba = vec![255u8; (dim as usize) * (dim as usize) * 4];
    for y in 0..dim as usize {
        for x in 0..dim as usize {
            let off = (y * dim as usize + x) * 4;
            rgba[off] = ((x * 255) / dim as usize) as u8;
            rgba[off + 1] = ((y * 255) / dim as usize) as u8;
            rgba[off + 2] = 128;
        }
    }
    let big_png = encode_rgba8_png(&rgba, dim, dim).expect("encode 2560px png");
    let big_sha = sha256_hex(&big_png);
    let encoded = EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: "mat_big".to_string(),
            name: "mat_big".to_string(),
            source_material_type: "MeshStandardMaterial".to_string(),
            renderer_path: MaterialRendererPath::Webgl2Mrt,
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            metallic_factor: 0.0,
            roughness_factor: 0.5,
            emissive_factor: [0.0, 0.0, 0.0],
            extensions: KhrMaterialExtensionsIr::default(),
            channels: vec![TextureChannelDescriptor {
                channel: BakeChannelKind::BaseColor,
                uri: "textures/mat_big_baseColor.png".to_string(),
                width: dim,
                height: dim,
                color_space: ColorSpace::Srgb,
                format: BakedTextureFormat::Png8,
                bit_depth: 8,
                normal_convention: None,
                jfa_dilated: true,
                ssaa_factor: SsaaFactor::X1,
                sha256: big_sha,
            }],
            uses_vertex_colors: false,
            uses_source_uv_transform: false,
            uses_world_space_shading: false,
            synthetic_ao_baked: false,
            diagnostics: Vec::new(),
        },
        textures_by_channel: BTreeMap::from([(BakeChannelKind::BaseColor, big_png)]),
        max_emissive_channel: 0.0,
        emissive_strength: 1.0,
        coverage_ratio: 1.0,
        dispersion: None,
    };
    let recipe = build_headless_recipe(&RecipeBuildInput {
        source_code: "export default function A(){}".to_string(),
        entry_file: "a.js".to_string(),
        source_kind: SourceInputKind::ThreeJs,
        renderer_mode: RendererMode::Webgl2,
        options: opts.clone(),
        created_at_iso: None,
    })
    .unwrap();
    let asset_ir = AssetIr {
        schema_version: SCHEMA_VERSION.to_string(),
        asset_id: "asset_m4b".to_string(),
        name: "BigAsset".to_string(),
        source_hash: recipe.source_hash.clone(),
        recipe_hash: recipe.recipe_hash.clone(),
        renderer_mode: RendererMode::Webgl2,
        source_kind: SourceInputKind::ThreeJs,
        skeleton: cond.skeleton,
        clay_mesh: cond.clay_mesh,
        material_bake: MaterialBakeIr {
            schema_version: SCHEMA_VERSION.to_string(),
            renderer_mode: RendererMode::Webgl2,
            pass_config: BakePassConfig {
                resolution: TextureResolution::Res2048,
                ssaa_factor: SsaaFactor::X1,
                jfa_passes: 4,
                jfa_precision: "RGBA32F".to_string(),
                tone_mapping: "NoToneMapping".to_string(),
                msaa_samples: 0,
                ao_ray_count: 0,
                coverage_channel_format: "RGBA8".to_string(),
            },
            materials: vec![encoded.material_ir.clone()],
            diagnostics: Vec::new(),
            unbakeable_warnings_count: 0,
            bake_duration_ms: 1.0,
            ao_duration_ms: 0.0,
            jfa_duration_ms: 1.0,
        },
        recipe,
        studio_filter_summary: t2a_types::StudioFilterSummary {
            total_nodes: 1,
            asset_node_count: 1,
            excluded_node_count: 0,
            decisions: Vec::new(),
        },
        created_at_iso: "2026-12-14T00:00:00.000Z".to_string(),
    };

    let out_dir = scratch_dir("preset-caps");
    let exp = run_canonical_and_engine_exports(&ExportStageInput {
        asset_name: "BigAsset",
        output_dir: &out_dir,
        options: &opts,
        submeshes: &cond.submeshes,
        materials: &[encoded],
        asset_ir: &asset_ir,
        enable_blender: false,
    })
    .expect("export presets");

    let canon_pngs = embedded_png_headers(&fs::read(&exp.canonical_glb_path).unwrap());
    assert_eq!(canon_pngs[0], (2560, 2560, 2));

    if discover_gltfpack(None).is_some() {
        let r3f_bytes = fs::read(out_dir.join("presets/r3f/asset_r3f.glb")).unwrap();
        let (r3f_json, _) = glb_chunks(&r3f_bytes);
        let r3f_exts = r3f_json["extensionsRequired"].as_array().cloned().unwrap_or_default();
        assert!(!r3f_exts.iter().any(|v| v == "KHR_texture_basisu"));
        for (w, h, ct) in embedded_png_headers(&r3f_bytes) {
            assert!(w <= 2048 && h <= 2048 && ct == 2);
        }
        let unity_bytes = fs::read(out_dir.join("presets/unity/asset_unity_gltfast.glb")).unwrap();
        let (unity_json, _) = glb_chunks(&unity_bytes);
        let unity_used = unity_json["extensionsUsed"].as_array().cloned().unwrap_or_default();
        assert!(!unity_used
            .iter()
            .any(|v| v == "EXT_meshopt_compression" || v == "KHR_texture_basisu"));
        for (w, h, ct) in embedded_png_headers(&unity_bytes) {
            assert!(w <= 2048 && h <= 2048 && ct == 2);
        }
        for rel in ["presets/godot/asset_godot.glb", "presets/ue5/asset_ue5_interchange.glb"] {
            let bytes = fs::read(out_dir.join(rel)).unwrap();
            let (json, _) = glb_chunks(&bytes);
            let used = json["extensionsUsed"].as_array().cloned().unwrap_or_default();
            assert!(!used
                .iter()
                .any(|v| v == "KHR_mesh_quantization" || v == "KHR_texture_basisu"));
            for (w, h, ct) in embedded_png_headers(&bytes) {
                assert!(w <= 2048 && h <= 2048 && ct == 2);
            }
        }
        let rbx_bytes = fs::read(out_dir.join("presets/roblox/asset_roblox.glb")).unwrap();
        for (w, h, ct) in embedded_png_headers(&rbx_bytes) {
            assert!(w <= 1024 && h <= 1024 && ct == 2);
        }
    }
    let _ = fs::remove_dir_all(&out_dir);
}
