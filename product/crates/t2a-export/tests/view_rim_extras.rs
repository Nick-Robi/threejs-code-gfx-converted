mod common {
    pub mod cube;
    pub mod skeleton;
    pub mod unlit_material;
}

use serde_json::{json, Value};
use t2a_export::r3f_view_rim::{gltf_has_view_rim, view_rim_glsl_const, view_rim_runtime_module_js};
use t2a_export::{render_r3f_component_tsx, write_canonical_glb, CanonicalGlbInput};
use t2a_types::{
    EncodedMaterialTextures, ShaderCapabilityDiagnostic, ShaderDiagnosticSeverity, UnbakeableTermKind,
    ViewDependentRimIr, ViewRimBackface, ViewRimColorSpace, UNBAKEABLE_VIEW_DEPENDENT_UNFIT_CODE,
};

use common::cube::make_watertight_cube_submesh;
use common::skeleton::make_test_skeleton;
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
