use super::validate_lod;

#[test]
fn audit_lod_rejects_non_finite_attributes() {
    let root = serde_json::json!({
        "asset": {"version":"2.0"}, "buffers":[{"byteLength":36}],
        "bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
            "min":[0,0,0],"max":[1,1,0]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]
    });
    let triangle = |x: f32| gltf::binary::Glb {
        header: gltf::binary::Header { magic: *b"glTF", version: 2, length: 0 },
        json: serde_json::to_vec(&root).unwrap().into(),
        bin: Some(bytemuck::cast_slice(&[0.0, 0.0, 0.0, x, 0.0, 0.0, 0.0, 1.0, 0.0]).to_vec().into()),
    }.to_vec().unwrap();
    validate_lod(&triangle(1.0), 1).unwrap();
    let err = validate_lod(&triangle(f32::NAN), 1).unwrap_err().to_string();
    assert!(err.contains("LOD1") && err.contains("non-finite"), "{err}");
}
