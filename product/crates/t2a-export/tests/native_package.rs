use std::borrow::Cow;
use std::fs;

use gltf::binary::{Glb, Header};
use serde_json::{json, Value};
use t2a_export::native_package::write;
use t2a_ir::sha256_hex;

#[path = "common/temp.rs"]
mod temp;

#[test]
fn native_extension_is_optional_lossless_and_content_addressed() {
    let dir = temp::fresh_temp_dir("native");
    let source = dir.join("fallback.glb");
    let json = json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":4}],"bufferViews":[{"buffer":0,"byteLength":4}],
        "extensionsUsed":["KHR_materials_unlit"],"meshes":[{"primitives":[{"targets":[{"COLOR_0":17}]}]}]});
    let bin = [1, 2, 3, 4];
    Glb {
        header: Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: Cow::Owned(serde_json::to_vec(&json).unwrap()),
        bin: Some(Cow::Borrowed(&bin)),
    }
    .to_writer(fs::File::create(&source).unwrap())
    .unwrap();
    let payload = b"abc";
    let name = format!("data/{}.bin", sha256_hex(payload));
    let mut manifest = json!({"draws":[],"textures":[{"data":name},{"data":name}]});
    fs::create_dir(dir.join("data")).unwrap();
    fs::write(dir.join(&name), payload).unwrap();
    write(&dir, &manifest, &source).unwrap();
    let bytes = fs::read(dir.join("asset.glb")).unwrap();
    let glb = Glb::from_slice(&bytes).unwrap();
    let mut root: Value = serde_json::from_slice(&glb.json).unwrap();
    let ext = &root["extensions"]["T2A_native_materials"];
    assert_eq!(ext["files"][&name], 1);
    assert_eq!(ext["manifest"], manifest);
    assert_eq!(root["meshes"], json["meshes"]);
    assert_eq!(
        root["extensionsUsed"],
        json!(["KHR_materials_unlit", "T2A_native_materials"])
    );
    assert!(root.get("extensionsRequired").is_none());
    assert_eq!(root["bufferViews"].as_array().unwrap().len(), 2);
    assert_eq!(root["bufferViews"][1]["byteOffset"], 4);
    assert_eq!(root["bufferViews"][1]["byteLength"], 3);
    let split: Value = serde_json::from_slice(&fs::read(dir.join("asset.gltf")).unwrap()).unwrap();
    root["buffers"][0]["uri"] = json!("asset.bin");
    assert_eq!(split, root);
    let data = fs::read(dir.join("asset.bin")).unwrap();
    assert_eq!(data, [1, 2, 3, 4, 97, 98, 99]);
    assert_eq!(glb.bin.unwrap()[..7], data);
    assert!(write(&dir, &manifest, &dir.join("asset.glb")).is_err());
    fs::write(dir.join(&name), b"mutated").unwrap();
    assert!(write(&dir, &manifest, &source).is_err());
    manifest["textures"][0]["data"] = json!("../escape");
    assert!(write(&dir, &manifest, &source).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn raw_components_share_native_streams_without_duplicate_backfaces() {
    let dir = temp::fresh_temp_dir("native_raw");
    fs::create_dir(dir.join("data")).unwrap();
    let put = |data: &[u8]| {
        let path = format!("data/{}.bin", sha256_hex(data));
        fs::write(dir.join(&path), data).unwrap();
        path
    };
    let indices = put(&[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
    let positions = put(&[0f32, 0., 0., 1., 0., 0., 0., 1., 0.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect::<Vec<_>>());
    let extra = put(&[0; 12]);
    let draw = json!({"component":"m0","name":"plate","world":[[1,0,0,0,0,1,0,0,0,0,1,0,3,5,7,1]],"vs":extra,"fs":extra,
        "indices":indices,"attributes":[{"name":"position","location":0,"width":3,"data":[positions]},
        {"name":"custom","location":1,"width":1,"data":[extra]}],"bindings":[]});
    let mut manifest = json!({"draws":[draw,draw,draw],"textures":[]});
    manifest["draws"][1]["frontFace"] = json!("cw");
    manifest["draws"][2]["component"] = json!("m1");
    t2a_export::native_package::write_raw(&dir, &manifest).unwrap();
    let root: Value = serde_json::from_slice(&fs::read(dir.join("asset.gltf")).unwrap()).unwrap();
    assert_eq!(root["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(root["nodes"][0]["matrix"][13], 5);
    assert_eq!(root["meshes"][0]["primitives"].as_array().unwrap().len(), 1);
    let attrs = &root["meshes"][0]["primitives"][0]["attributes"];
    assert_eq!(attrs["_T2A_1"], 2);
    assert_eq!(attrs["POSITION"], 1);
    assert_eq!(root["accessors"][1]["max"], json!([1., 1., 0.]));
    assert_eq!(
        root["accessors"][1]["bufferView"],
        root["extensions"]["T2A_native_materials"]["files"][positions]
    );
    manifest["draws"][0]["attributes"][0]["name"] = json!("other");
    assert!(t2a_export::native_package::write_raw(&dir, &manifest).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn raw_geometry_checks_gltf_semantics_without_clamping_shader_data() {
    let dir = temp::fresh_temp_dir("native_semantics");
    fs::create_dir(dir.join("data")).unwrap();
    let put = |data: &[u8]| {
        let path = format!("data/{}.bin", sha256_hex(data));
        fs::write(dir.join(&path), data).unwrap();
        path
    };
    let indices = put(&[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
    let position = put(&[0f32, 0., 0., 1., 0., 0., 0., 1., 0.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect::<Vec<_>>());
    let normal = put(&[0; 36]);
    let color = put(&[1.5f32; 9]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect::<Vec<_>>());
    let draw = json!({"component":"m0","name":"plate","world":[[1,0,0,0,0,1,0,0,0,0,1,0,3,5,7,1]],"vs":position,"fs":position,
        "indices":indices,"attributes":[{"name":"position","location":0,"width":3,"data":[position]},
        {"name":"normal","location":1,"width":3,"data":[normal]},
        {"name":"color","location":2,"width":3,"data":[color]}],"bindings":[]});
    let mut manifest = json!({"draws":[draw],"textures":[]});
    let write = |manifest: &Value| t2a_export::native_package::write_raw(&dir, manifest);
    write(&manifest).unwrap();
    let root: Value = serde_json::from_slice(&fs::read(dir.join("asset.gltf")).unwrap()).unwrap();
    let attrs = &root["meshes"][0]["primitives"][0]["attributes"];
    assert_eq!(attrs, &json!({"POSITION":1,"_T2A_1":2,"_T2A_2":3}));
    manifest["draws"][0]["world"][0][4] = json!(0.3);
    assert!(write(&manifest).is_err());
    fs::remove_dir_all(dir).unwrap();
}
