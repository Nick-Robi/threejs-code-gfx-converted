use gltf::binary::Glb;
use serde_json::Value;

pub fn glb_json(bytes: &[u8]) -> Value {
    let glb = Glb::from_slice(bytes).expect("glb parse");
    serde_json::from_slice(&glb.json).expect("glb json")
}

pub fn material_named<'a>(root: &'a Value, name: &str) -> &'a Value {
    root["materials"]
        .as_array()
        .expect("materials")
        .iter()
        .find(|m| m["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("material '{name}' missing"))
}
