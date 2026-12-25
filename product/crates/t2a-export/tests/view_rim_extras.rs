mod common {
    pub mod cube;
    pub mod skeleton;
    pub mod temp;
    pub mod unlit_material;
}

use serde_json::{json, Value};
use t2a_export::r3f_view_rim::{
    gltf_has_tone_mapping_flag, gltf_has_view_rim, view_rim_glsl_const, view_rim_runtime_module_js,
    write_web_material_runtime, WEB_MATERIAL_RUNTIME_FILE,
};
use t2a_export::{render_r3f_component_tsx, write_canonical_glb, CanonicalGlbInput};
use t2a_types::{
    EncodedMaterialTextures, ShaderCapabilityDiagnostic, ShaderDiagnosticSeverity, UnbakeableTermKind,
    ViewDependentRimIr, ViewRimBackface, ViewRimColorSpace, UNBAKEABLE_VIEW_DEPENDENT_UNFIT_CODE,
};

use common::cube::make_watertight_cube_submesh;
use common::skeleton::make_test_skeleton;
use common::temp::fresh_temp_dir;
use common::unlit_material::make_unbaked_unlit_material;

fn rim(strength: f32, power: f32) -> ViewDependentRimIr {
    ViewDependentRimIr {
        color: [0.25, 0.5, 1.0],
        strength,
        power,
        color_space: ViewRimColorSpace::Srgb,
        backface: ViewRimBackface::Clamp,
        tone_mapped: false,
        fit_rmse: 0.001,
    }
}

fn shader_material(id: &str, rim: Option<ViewDependentRimIr>) -> EncodedMaterialTextures {
    let mut mat = make_unbaked_unlit_material(id, id);
    mat.material_ir.source_material_type = "ShaderMaterial".to_string();
    mat.material_ir.extensions.view_dependent_rim = rim;
    mat
}

fn write_glb(materials: &[EncodedMaterialTextures]) -> Vec<u8> {
    let submeshes: Vec<_> = materials
        .iter()
        .enumerate()
        .map(|(i, m)| make_watertight_cube_submesh(&format!("cube_{i}"), &m.material_ir.id, false))
        .collect();
    let skel = make_test_skeleton();
    write_canonical_glb(&CanonicalGlbInput {
        asset_name: "ViewRim",
        submeshes: &submeshes,
        materials,
        skeleton: &skel,
        generator: None,
        include_source_uv: false,
    })
    .expect("write canonical")
    .bytes
}

fn glb_json(glb: &[u8]) -> Value {
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&glb[20..20 + json_len]).expect("parse json")
}

fn listed(root: &Value, key: &str) -> Vec<String> {
    root[key]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

#[test]
fn fitted_rim_is_written_to_material_extras_only() {
    let glb = write_glb(&[shader_material("rimmed", Some(rim(1.35, 2.8))), shader_material("plain", None)]);
    let root = glb_json(&glb);
    assert_eq!(
        root["materials"][0]["extras"]["three2assetViewRim"],
        json!({
            "model": "fresnel-additive",
            "color": [0.25, 0.5, 1.0],
            "strength": 1.35f32,
            "power": 2.8f32,
            "colorSpace": "srgb",
            "backface": "clamp",
            "toneMapped": false,
            "fitRmse": 0.001f32,
        })
    );
    assert!(root["materials"][1].get("extras").is_none());
    assert!(root["materials"][0]["extensions"]["KHR_materials_unlit"].is_object());
    assert!(listed(&root, "extensionsRequired").is_empty());
    let with_rim = listed(&root, "extensionsUsed");
    let without_rim = listed(&glb_json(&write_glb(&[shader_material("plain", None)])), "extensionsUsed");
    assert_eq!(with_rim, without_rim);
    assert!(root["materials"][0]["extensions"].as_object().unwrap().keys().all(|k| k.starts_with("KHR_")));
}

#[test]
fn rim_that_cannot_render_is_not_written() {
    for bad in [rim(0.0, 2.8), rim(f32::NAN, 2.8), rim(1.0, 0.0), rim(1.0, f32::INFINITY)] {
        let root = glb_json(&write_glb(&[shader_material("m", Some(bad))]));
        assert!(root["materials"][0].get("extras").is_none());
    }
}

#[test]
fn unfit_view_dependence_is_flagged_on_the_material_and_carries_no_rim() {
    let mut mat = shader_material("spec", None);
    mat.material_ir.diagnostics.push(ShaderCapabilityDiagnostic {
        code: UNBAKEABLE_VIEW_DEPENDENT_UNFIT_CODE.to_string(),
        severity: ShaderDiagnosticSeverity::Warning,
        kind: UnbakeableTermKind::ViewDependent,
        message: "Unbakeable view-dependent shading: residual does not follow one Fresnel curve".to_string(),
        symbol: None,
        line: None,
        remediation: String::new(),
    });
    let root = glb_json(&write_glb(&[mat]));
    let extras = root["materials"][0]["extras"].as_object().expect("extras");
    assert!(extras["three2assetUnbakeableViewDependent"].as_str().unwrap().starts_with("Unbakeable view-dependent shading"));
    assert!(!extras.contains_key("three2assetViewRim"));
}

#[test]
fn r3f_component_rebuilds_the_rim_only_when_the_glb_carries_it() {
    let rimmed = write_glb(&[shader_material("rimmed", Some(rim(0.7, 4.5)))]);
    let plain = write_glb(&[shader_material("plain", None)]);
    assert!(gltf_has_view_rim(&gltf::Gltf::from_slice_without_validation(&rimmed).unwrap()));
    assert!(!gltf_has_view_rim(&gltf::Gltf::from_slice_without_validation(&plain).unwrap()));

    let (_, tsx) = render_r3f_component_tsx(&rimmed, "RimAsset", "./rim.glb").expect("tsx");
    assert!(tsx.contains("export function applyThree2AssetViewRim(material: THREE.Material): void {"));
    assert!(tsx.contains("Object.values(materials).forEach(applyThree2AssetViewRim)"));
    assert!(tsx.contains("material.userData.three2assetViewRim as Three2AssetViewRim"));
    for name in ["VIEW_RIM_VERTEX_PARS", "VIEW_RIM_VERTEX_MAIN", "VIEW_RIM_FRAGMENT_PARS", "VIEW_RIM_FRAGMENT_MAIN"] {
        let body = view_rim_glsl_const(name).expect("sandbox module exports the GLSL");
        assert!(body.contains("t2aRim") || body.contains("T2aRim"));
        assert!(tsx.contains(&format!("const {name} = `{body}`;")), "{name} must match the sandbox renderer");
    }

    let (_, plain_tsx) = render_r3f_component_tsx(&plain, "PlainAsset", "./plain.glb").expect("tsx");
    assert!(!plain_tsx.contains("applyThree2AssetViewRim") && !plain_tsx.contains("VIEW_RIM_"));
    assert!(view_rim_runtime_module_js().contains("export function applyViewRimToScene"));
}

fn untone_mapped_material(id: &str) -> EncodedMaterialTextures {
    let mut mat = shader_material(id, None);
    mat.material_ir.extensions.tone_mapped = Some(false);
    mat
}

#[test]
fn source_tone_mapping_is_carried_in_extras_only_when_the_source_skips_it() {
    let mut mapped = shader_material("mapped", None);
    mapped.material_ir.extensions.tone_mapped = Some(true);
    let root = glb_json(&write_glb(&[untone_mapped_material("raw"), mapped, shader_material("unset", None)]));
    assert_eq!(root["materials"][0]["extras"], json!({ "three2assetToneMapped": false }));
    assert!(root["materials"][1].get("extras").is_none());
    assert!(root["materials"][2].get("extras").is_none());
    assert!(listed(&root, "extensionsRequired").is_empty());
}

#[test]
fn r3f_component_turns_tone_mapping_off_only_for_flagged_glbs() {
    let flagged = write_glb(&[untone_mapped_material("raw")]);
    let plain = write_glb(&[shader_material("plain", None)]);
    assert!(gltf_has_tone_mapping_flag(&gltf::Gltf::from_slice_without_validation(&flagged).unwrap()));
    assert!(!gltf_has_tone_mapping_flag(&gltf::Gltf::from_slice_without_validation(&plain).unwrap()));

    let (_, tsx) = render_r3f_component_tsx(&flagged, "RawAsset", "./raw.glb").expect("tsx");
    assert!(tsx.contains("if (material.userData.three2assetToneMapped === false) material.toneMapped = false;"));
    assert!(tsx.contains("Object.values(materials).forEach(applyThree2AssetToneMapping)"));
    assert!(!tsx.contains("applyThree2AssetViewRim"));
    let (_, plain_tsx) = render_r3f_component_tsx(&plain, "PlainAsset", "./plain.glb").expect("tsx");
    assert!(!plain_tsx.contains("applyThree2AssetToneMapping"));
}

#[test]
fn web_runtime_module_is_written_next_to_glbs_that_carry_material_data() {
    let dir = fresh_temp_dir("web_runtime");
    let glb_path = dir.join("asset_web.glb");
    let module_path = dir.join(WEB_MATERIAL_RUNTIME_FILE);
    for glb in [write_glb(&[shader_material("rimmed", Some(rim(1.0, 2.0)))]), write_glb(&[untone_mapped_material("raw")])] {
        std::fs::write(&glb_path, glb).unwrap();
        assert_eq!(write_web_material_runtime(&glb_path).expect("write"), Some(module_path.clone()));
        let module = std::fs::read_to_string(&module_path).unwrap();
        assert_eq!(module, view_rim_runtime_module_js());
        assert!(module.contains("export function applyViewRimToScene") && module.contains("three2assetToneMapped"));
        assert!(!module.contains("import "));
    }
    std::fs::write(&glb_path, write_glb(&[shader_material("plain", None)])).unwrap();
    assert_eq!(write_web_material_runtime(&glb_path).expect("write"), None);
    assert!(!module_path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
