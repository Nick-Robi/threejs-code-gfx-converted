use t2a_types::{KhrMaterialExtensionsIr, ViewDependentRimIr, ViewRimBackface, ViewRimColorSpace};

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
