use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use t2a_export::native_unity::generate;

#[path = "common/temp.rs"]
mod temp;

const VERTEX: &str = r#"
struct Render { cameraProjectionMatrix: mat4x4<f32>, offset: f32, extra: vec4<f32> }
@group(0) @binding(1) var<uniform> scene: Render;
struct Output { @builtin(position) clip: vec4<f32>, @location(1) uv: vec2<f32> }
@vertex fn main(@location(1) p: vec3<f32>, @location(0) tex: vec2<f32>) -> Output {
    let v = scene.cameraProjectionMatrix * vec4<f32>(p, 1.);
    return Output(v + vec4<f32>(scene.offset) + scene.extra, tex);
}
"#;

const FRAGMENT: &str = r#"
@group(1) @binding(0) var bilinear: sampler;
@group(1) @binding(1) var image: texture_2d<f32>;
@fragment fn main(@location(1) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return textureSampleLevel(image, bilinear, uv, 0.0);
}
"#;

fn sample() -> (PathBuf, Value) {
    let dir = temp::fresh_temp_dir("native_unity");
    fs::create_dir(dir.join("data")).unwrap();
    fs::write(dir.join("data/v.wgsl"), VERTEX).unwrap();
    fs::write(dir.join("data/f.wgsl"), FRAGMENT).unwrap();
    let draw = json!({
        "vs":"data/v.wgsl","fs":"data/f.wgsl",
        "attributes":[
            {"name":"position","location":1,"width":3},
            {"name":"uv","location":0,"width":2}
        ],
        "bindings":[
            {"group":0,"binding":1,"kind":"uniform"},
            {"group":1,"binding":0,"kind":"sampler","texture":0},
            {"group":1,"binding":1,"kind":"texture","texture":0}
        ],
        "depthTest":true,"depthWrite":false,"transparent":true,"cull":"back","frontFace":"ccw"
    });
    (
        dir,
        json!({"draws":[draw,draw],"times":[0.,1.],"orders":[[0,1],[1,0]]}),
    )
}

fn mapping(dir: &Path) -> Value {
    serde_json::from_slice(&fs::read(dir.join("unity.json")).unwrap()).unwrap()
}

#[test]
fn binds_native_shader_and_preserves_depth_and_order() {
    let (dir, manifest) = sample();
    generate(&dir, &manifest).unwrap();
    let package = mapping(&dir);
    assert_eq!(package["orders"][1]["indices"], json!([1, 0]));
    let resources = dir
        .join("Unity/Resources")
        .join(package["resources"].as_str().unwrap());
    let shader = fs::read_to_string(resources.join("D0.shader")).unwrap();
    for entry in [
        "cbuffer T2ABlock0x1Data {",
        "row_major float4x4 T2AU0x1Data_cameraProjectionMatrix;",
        "SamplerState samplerT2ATex1x1Data;",
        "Texture2D<float4> T2ATex1x1Data;",
        ".SampleLevel(samplerT2ATex1x1Data",
        "float3 p : POSITION",
        "float2 tex : TEXCOORD0",
        "uv : TEXCOORD1",
        "t2aOut.clip_.y *= _ProjectionParams.x",
        "t2aOut.clip_.z = t2aOut.clip_.w - t2aOut.clip_.z",
        "Cull Front",
        "ZWrite Off",
        "ZTest LEqual",
        "Blend SrcAlpha OneMinusSrcAlpha",
    ] {
        assert!(shader.contains(entry), "{entry} not found in {shader}");
    }
    for forbidden in ["register(", "nagaSamplerHeap", " : LOC", "{ Render T2AU"] {
        assert!(!shader.contains(forbidden), "{forbidden}");
    }
    assert!(resources.join("D1.shader").exists());
    let player = fs::read_to_string(dir.join("Unity/T2ANativePlayer.cs")).unwrap();
    assert!(player.contains("AddCommandBuffer(CameraEvent.BeforeImageEffects, commands)"));
    assert!(player.contains("RemoveCommandBuffer(CameraEvent.BeforeImageEffects, commands)"));
    generate(&dir, &manifest).unwrap();
    assert_eq!(package, mapping(&dir));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_resources_layout_stages_and_paths_do_not_compile() {
    let (dir, manifest) = sample();
    for (pointer, value, reason) in [
        (
            "/draws/0/bindings/2/kind",
            json!("sampler"),
            "missing texture",
        ),
        (
            "/draws/0/attributes/1/location",
            json!(8),
            "eight UV channels",
        ),
        ("/draws/0/vs", json!("data/f.wgsl"), "expected Vertex"),
        (
            "/draws/0/fs",
            json!("../escape.wgsl"),
            "invalid shader path",
        ),
        (
            "/draws/0/fs",
            json!(r"C:\temp\shader.wgsl"),
            "invalid shader path",
        ),
        ("/orders/0/0", json!(1), "duplicate draw index"),
        ("/orders/1/0", json!(2), "bad draw index"),
    ] {
        let mut broken = manifest.clone();
        *broken.pointer_mut(pointer).unwrap() = value;
        let message = generate(&dir, &broken).unwrap_err().to_string();
        assert!(message.contains(reason), "{message}");
        assert!(!dir.join("unity.json").exists());
    }
    fs::write(dir.join("data/v.wgsl"), "@vertex fn (").unwrap();
    assert!(generate(&dir, &manifest).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn captures_compile() {
    let (dir, mut manifest) = sample();
    fs::write(
        dir.join("data/v.wgsl"),
        "@vertex fn simple(@location(1) p:vec3f)->@builtin(position) vec4f{return vec4f(p,1.);}",
    )
    .unwrap();
    fs::write(
        dir.join("data/f.wgsl"),
        "@fragment fn color()->@location(0) vec4f{return vec4f(1.,0.,1.,1.);}",
    )
    .unwrap();
    manifest["times"] = json!([0.0]);
    manifest.as_object_mut().unwrap().remove("orders");
    manifest["draws"].as_array_mut().unwrap().truncate(1);
    let draw = &mut manifest["draws"][0];
    draw["bindings"] = json!([]);
    draw["attributes"].as_array_mut().unwrap().truncate(1);
    draw["cull"] = json!("none");
    draw["transparent"] = json!(false);
    generate(&dir, &manifest).unwrap();
    let package = mapping(&dir);
    assert_eq!(package["orders"], json!([]));
    let path = dir
        .join("Unity/Resources")
        .join(package["resources"].as_str().unwrap());
    let code = fs::read_to_string(path.join("D0.shader")).unwrap();
    assert!(code.contains("Cull Off"));
    assert!(code.contains("Blend Off"));
    assert!(code.contains("t2aOut.z = t2aOut.w - t2aOut.z"));
    fs::remove_dir_all(dir).unwrap();
    if let Ok(path) = std::env::var("T2A_UNITY_CAPTURE") {
        let dir = Path::new(&path);
        let input: Value =
            serde_json::from_slice(&fs::read(dir.join("material.json")).unwrap()).unwrap();
        generate(dir, &input).unwrap();
    }
}
