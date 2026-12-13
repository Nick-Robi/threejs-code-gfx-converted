use schemars::schema_for;
use t2a_types::{
    AssetIr, Box3Bounds, ClayTopologyMode, ComputeTier, ConversionOptions, EngineTarget,
    ForwardAxis, MaterialAlphaMode, ParityCameraViewKind, ParityComparisonMode, ParityReport,
    ParityThresholds, RawSceneExtract, RendererMode, SsaaFactor, TextureResolution, UpAxis,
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

    let json = serde_json::to_string(&opts).expect("serialize options");
    assert!(json.contains("\"clayMode\":\"hard-surface\""));
    assert!(json.contains("\"ssaaFactor\":2"));
    assert!(json.contains("\"maxTrianglesPerPart\":20000"));
    let back: ConversionOptions = serde_json::from_str(&json).expect("deserialize options");
    assert_eq!(back, opts);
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
