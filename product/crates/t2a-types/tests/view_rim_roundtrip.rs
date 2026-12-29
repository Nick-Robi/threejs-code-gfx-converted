use t2a_types::{
    BakePassConfig, BakedMaterialIr, KhrMaterialExtensionsIr, MaterialAlphaMode, MaterialBakeIr,
    MaterialRendererPath, RendererMode, ShaderCapabilityDiagnostic, ShaderDiagnosticSeverity, SsaaFactor,
    TextureResolution, UnbakeableTermKind, ViewDependentRimIr, ViewRimBackface, ViewRimColorSpace,
    SCHEMA_VERSION,
};

#[test]
fn view_rim_uses_the_sandbox_payload_field_names() {
    let json = r#"{"unlit":true,"viewDependentRim":{"color":[0.1,0.9,1.0],"strength":1.35,"power":2.8,"colorSpace":"srgb","backface":"abs","toneMapped":false,"fitRmse":0.0001}}"#;
    let ext: KhrMaterialExtensionsIr = serde_json::from_str(json).expect("deserialize sandbox payload");
    let rim = ext.view_dependent_rim.clone().expect("rim");
    assert_eq!(
        rim,
        ViewDependentRimIr {
            color: [0.1, 0.9, 1.0],
            strength: 1.35,
            power: 2.8,
            color_space: ViewRimColorSpace::Srgb,
            backface: ViewRimBackface::Abs,
            tone_mapped: false,
            fit_rmse: 0.0001,
        }
    );
    assert!(rim.is_renderable());
    let back: serde_json::Value = serde_json::to_value(&ext).expect("serialize");
    assert_eq!(back["viewDependentRim"]["colorSpace"], "srgb");
    assert_eq!(back["viewDependentRim"]["toneMapped"], false);
}

#[test]
fn materials_without_a_rim_serialize_without_the_field() {
    let ext: KhrMaterialExtensionsIr = serde_json::from_str(r#"{"unlit":true}"#).expect("legacy payload");
    assert!(ext.view_dependent_rim.is_none());
    let back = serde_json::to_string(&ext).expect("serialize");
    assert!(!back.contains("viewDependentRim"));
    assert!(!ViewDependentRimIr { strength: 0.0, ..rim() }.is_renderable());
    assert!(!ViewDependentRimIr { power: f32::NAN, ..rim() }.is_renderable());
}

fn rim() -> ViewDependentRimIr {
    ViewDependentRimIr {
        color: [1.0, 1.0, 1.0],
        strength: 1.0,
        power: 2.0,
        color_space: ViewRimColorSpace::Linear,
        backface: ViewRimBackface::Clamp,
        tone_mapped: true,
        fit_rmse: 0.0,
    }
}

#[test]
fn tone_mapping_flag_round_trips_and_is_absent_by_default() {
    let ext: KhrMaterialExtensionsIr = serde_json::from_str(r#"{"unlit":true,"toneMapped":false}"#).expect("payload");
    assert_eq!(ext.tone_mapped, Some(false));
    assert!(serde_json::to_string(&ext).unwrap().contains("\"toneMapped\":false"));
    let legacy: KhrMaterialExtensionsIr = serde_json::from_str(r#"{"unlit":true}"#).expect("legacy");
    assert_eq!(legacy.tone_mapped, None);
    assert!(!serde_json::to_string(&legacy).unwrap().contains("toneMapped"));
}

fn diagnostic(code: &str, severity: ShaderDiagnosticSeverity, message: &str) -> ShaderCapabilityDiagnostic {
    ShaderCapabilityDiagnostic {
        code: code.to_string(),
        severity,
        kind: UnbakeableTermKind::ViewDependent,
        message: message.to_string(),
        symbol: None,
        line: None,
        remediation: String::new(),
    }
}

fn material(name: &str, diagnostics: Vec<ShaderCapabilityDiagnostic>) -> BakedMaterialIr {
    BakedMaterialIr {
        id: name.to_string(),
        name: name.to_string(),
        source_material_type: "ShaderMaterial".to_string(),
        renderer_path: MaterialRendererPath::Unlit,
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
        diagnostics,
    }
}

#[test]
fn warning_and_error_diagnostics_become_user_warnings_and_info_does_not() {
    let unfit = diagnostic("T2A_UNBAKEABLE_VIEW_DEPENDENT_UNFIT", ShaderDiagnosticSeverity::Warning, "Unbakeable view-dependent shading: no fit");
    let materials = vec![
        material("glow", vec![unfit.clone(), unfit.clone(), diagnostic("T2A_VIEW_DEPENDENT_RIM_FITTED", ShaderDiagnosticSeverity::Info, "fitted")]),
        material("sdf", vec![diagnostic("T2A_UNBAKEABLE_RAYMARCH", ShaderDiagnosticSeverity::Error, "raymarch")]),
        material("clean", Vec::new()),
    ];
    let bake = MaterialBakeIr {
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
        diagnostics: materials.iter().flat_map(|m| m.diagnostics.clone()).collect(),
        materials,
        unbakeable_warnings_count: 3,
        bake_duration_ms: 0.0,
        ao_duration_ms: 0.0,
        jfa_duration_ms: 0.0,
    };
    assert_eq!(
        bake.user_warnings(),
        vec![
            "material 'glow': Unbakeable view-dependent shading: no fit [T2A_UNBAKEABLE_VIEW_DEPENDENT_UNFIT]".to_string(),
            "material 'sdf': raymarch [T2A_UNBAKEABLE_RAYMARCH]".to_string(),
        ]
    );
}
