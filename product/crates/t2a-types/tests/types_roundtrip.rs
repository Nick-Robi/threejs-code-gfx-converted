use std::collections::BTreeMap;

use schemars::schema_for;
use t2a_types::{
    AssetIr, BakedMaterialIr, Box3Bounds, ClayTopologyMode, ComputeTier, ConversionOptions,
    EngineTarget, ForwardAxis, KhrMaterialExtensionsIr, MaterialAlphaMode, MaterialRendererPath,
    ParityCameraViewKind, ParityComparisonMode, ParityReport, ParityThresholds, PrepareBakeOptions,
    RawMaterialPbrMetadata, RawSceneExtract, RendererMode, SsaaFactor, TextureResolution, UpAxis,
};

#[test]
fn texture_resolution_and_ssaa_serialize_as_numbers() {
    let res_json = serde_json::to_string(&TextureResolution::Res2048).expect("serialize res");
    assert_eq!(res_json, "2048");
    let parsed: TextureResolution = serde_json::from_str("4096").expect("deserialize res");
    assert_eq!(parsed, TextureResolution::Res4096);
    assert!(serde_json::from_str::<TextureResolution>("1234").is_err());

    let ssaa_json = serde_json::to_string(&SsaaFactor::X2).expect("serialize ssaa");
    assert_eq!(ssaa_json, "2");
    let parsed_ssaa: SsaaFactor = serde_json::from_str("4").expect("deserialize ssaa");
    assert_eq!(parsed_ssaa, SsaaFactor::X4);
    assert!(serde_json::from_str::<SsaaFactor>("3").is_err());
}

#[test]
fn enum_wire_names_match_sandbox_and_api_contracts() {
    assert_eq!(
        serde_json::to_string(&RendererMode::WebgpuTsl).unwrap(),
        "\"webgpu-tsl\""
    );
    assert_eq!(
        serde_json::to_string(&EngineTarget::CanonicalGlb).unwrap(),
        "\"canonical-glb\""
    );
    assert_eq!(
        serde_json::to_string(&ClayTopologyMode::HardSurface).unwrap(),
        "\"hard-surface\""
    );
    assert_eq!(
        serde_json::to_string(&ComputeTier::ColabG4).unwrap(),
        "\"colab-g4\""
    );
    assert_eq!(serde_json::to_string(&UpAxis::PlusY).unwrap(), "\"+Y\"");
    assert_eq!(
        serde_json::to_string(&ForwardAxis::MinusZ).unwrap(),
        "\"-Z\""
    );
    assert_eq!(
        serde_json::to_string(&MaterialAlphaMode::Mask).unwrap(),
        "\"MASK\""
    );
}

#[test]
fn conversion_options_default_roundtrips_camel_case() {
    let opts = ConversionOptions::default();
    assert_eq!(opts.targets.len(), 7);
    assert_eq!(opts.resolution, TextureResolution::Res2048);
    assert_eq!(opts.ssaa_factor, SsaaFactor::X2);
    assert_eq!(opts.max_triangles_per_part, 20_000);
    assert!(opts.adaptive_material_resolution);

    let json = serde_json::to_string(&opts).expect("serialize options");
    assert!(json.contains("\"clayMode\":\"hard-surface\""));
    assert!(json.contains("\"ssaaFactor\":2"));
    assert!(json.contains("\"maxTrianglesPerPart\":20000"));
    assert!(json.contains("\"adaptiveMaterialResolution\":true"));
    let back: ConversionOptions = serde_json::from_str(&json).expect("deserialize options");
    assert_eq!(back, opts);

    let legacy_json = json.replace(",\"adaptiveMaterialResolution\":true", "");
    let legacy_opts: ConversionOptions =
        serde_json::from_str(&legacy_json).expect("deserialize legacy options");
    assert!(legacy_opts.adaptive_material_resolution);
}

#[test]
fn m4a_serde_defaults_remain_backward_compatible() {
    let default_bake_opts = PrepareBakeOptions::default();
    let bake_json = serde_json::to_string(&default_bake_opts).expect("serialize bake opts");
    assert!(!bake_json.contains("perMaterialResolutions"));
    let decoded_bake: PrepareBakeOptions =
        serde_json::from_str(&bake_json).expect("deserialize bake opts");
    assert!(decoded_bake.per_material_resolutions.is_empty());

    let custom_bake_opts = PrepareBakeOptions {
        per_material_resolutions: BTreeMap::from([("mat_0".to_string(), 1024)]),
        ..PrepareBakeOptions::default()
    };
    let custom_json = serde_json::to_string(&custom_bake_opts).expect("serialize custom bake opts");
    assert!(custom_json.contains("\"perMaterialResolutions\":{\"mat_0\":1024}"));
    let custom_back: PrepareBakeOptions =
        serde_json::from_str(&custom_json).expect("deserialize custom bake opts");
    assert_eq!(custom_back.per_material_resolutions.get("mat_0"), Some(&1024));

    let raw_pbr = RawMaterialPbrMetadata {
        alpha_mode: MaterialAlphaMode::Opaque,
        alpha_cutoff: 0.5,
        double_sided: false,
        uses_vertex_colors: false,
        uses_source_uv_transform: false,
        uses_world_space_shading: true,
        base_color_factor: [1.0, 1.0, 1.0, 1.0],
        metallic_factor: 0.0,
        roughness_factor: 1.0,
        emissive_factor: [0.0, 0.0, 0.0],
        dispersion: None,
        extensions: KhrMaterialExtensionsIr::default(),
        diagnostics: Vec::new(),
    };
    let raw_json = serde_json::to_string(&raw_pbr).expect("serialize raw pbr");
    assert!(raw_json.contains("\"usesWorldSpaceShading\":true"));
    let legacy_raw_json = raw_json.replace(",\"usesWorldSpaceShading\":true", "");
    let legacy_raw: RawMaterialPbrMetadata =
        serde_json::from_str(&legacy_raw_json).expect("deserialize legacy raw pbr");
    assert!(!legacy_raw.uses_world_space_shading);

    let baked_mat = BakedMaterialIr {
        id: "mat_0".to_string(),
        name: "mat_0".to_string(),
        source_material_type: "MeshStandardNodeMaterial".to_string(),
        renderer_path: MaterialRendererPath::WebgpuTsl,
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
        uses_world_space_shading: true,
        synthetic_ao_baked: false,
        diagnostics: Vec::new(),
    };
    let baked_json = serde_json::to_string(&baked_mat).expect("serialize baked mat");
    assert!(baked_json.contains("\"usesWorldSpaceShading\":true"));
    let legacy_baked_json = baked_json.replace(",\"usesWorldSpaceShading\":true", "");
    let legacy_baked: BakedMaterialIr =
        serde_json::from_str(&legacy_baked_json).expect("deserialize legacy baked mat");
    assert!(!legacy_baked.uses_world_space_shading);
}

#[test]
fn parity_views_and_thresholds_cover_all_14_angles() {
    assert_eq!(ParityCameraViewKind::ALL.len(), 14);
    assert_eq!(ParityCameraViewKind::OrthoFront.file_name(), "view_00.png");
    assert_eq!(ParityCameraViewKind::Persp000.file_name(), "view_06.png");
    assert_eq!(ParityCameraViewKind::Persp315.file_name(), "view_13.png");
    assert_eq!(
        serde_json::to_string(&ParityCameraViewKind::Persp045).unwrap(),
        "\"persp-045\""
    );

    let same = ParityThresholds::for_mode(ParityComparisonMode::SameRenderer);
    assert!((same.flip_mean_max - 0.05).abs() < 1e-9);
    assert!((same.silhouette_iou_min - 0.99).abs() < 1e-9);
    let cross = ParityThresholds::for_mode(ParityComparisonMode::CrossEngine);
    assert!((cross.flip_mean_max - 0.12).abs() < 1e-9);
    assert!((cross.silhouette_iou_min - 0.97).abs() < 1e-9);
}

#[test]
fn json_schemas_generate_for_core_ir_types() {
    let asset_schema = schema_for!(AssetIr);
    let parity_schema = schema_for!(ParityReport);
    let raw_schema = schema_for!(RawSceneExtract);
    assert!(serde_json::to_string(&asset_schema).unwrap().contains("clayMesh"));
    assert!(serde_json::to_string(&parity_schema).unwrap().contains("silhouetteIoU"));
    assert!(serde_json::to_string(&raw_schema).unwrap().contains("bakeLocalPositionsB64"));

    let b = Box3Bounds {
        min: [-1.0, 0.0, -2.0],
        max: [3.0, 4.0, 2.0],
    };
    assert_eq!(b.size(), [4.0, 4.0, 4.0]);
    assert_eq!(b.center(), [1.0, 2.0, 0.0]);
    assert!(b.is_finite());
}
