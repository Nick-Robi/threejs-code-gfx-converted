use serde_json::Value;
use std::fs;
use t2a_runtime::{run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{ConversionOptions, EngineTarget, SsaaFactor, TextureResolution};

const FACTORY: &str = r#"
import * as THREE from 'three/webgpu';
import {uniform,vec3} from 'three/tsl';
export default function create() {
    const scene=new THREE.Scene();
    const mat=new THREE.MeshBasicNodeMaterial();
    const brightness=uniform(0.25);
    mat.colorNode=vec3(brightness,0.25,0.5);
    scene.add(new THREE.Mesh(new THREE.BoxGeometry(1,1,1),mat));
    const update=t=>{brightness.value=0.25+0.5*t;};
    return {scene,update,animation:{duration:1,keys:2}};
}
"#;

fn channel(doc: &Value, bytes: &[u8], id: &Value) -> Vec<f32> {
    let a = &doc["accessors"][id.as_u64().expect("missing accessor") as usize];
    let view = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let length = view["byteLength"].as_u64().unwrap() as usize;
    bytes[start..start + length]
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

#[tokio::test]
async fn unlit_shader_only_animation_survives_a_nonzero_freeze() {
    let out = std::env::temp_dir().join(format!("t2a-surface-{}", uuid::Uuid::new_v4()));
    let options = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        freeze_time_sec: 0.5,
        bake_ao: false,
        surface_motion: true,
        run_parity_qa: false,
        ..Default::default()
    };
    let mut req = PipelineRunRequest::new("surface", FACTORY, "surface.js", options, out.clone());
    req.enable_blender = false;
    let result = run_conversion_pipeline(req, None)
        .await
        .expect("surface conversion");
    let bytes = fs::read(&result.canonical_glb_path).unwrap();
    assert!(result
        .asset_ir
        .recipe
        .cli_command
        .contains("--surface-motion"));
    for script in ["reproduce.ps1", "reproduce.sh"] {
        assert!(fs::read_to_string(out.join(script))
            .unwrap()
            .contains("--surface-motion"));
    }
    let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
    let bin = &bytes[end + 8..];
    let prim = &doc["meshes"][0]["primitives"][0];
    assert_eq!(
        doc["animations"][0]["channels"][0]["target"]["path"],
        "weights"
    );
    let base = channel(&doc, bin, &prim["attributes"]["COLOR_0"]);
    for k in 0..3 {
        let delta = channel(&doc, bin, &prim["targets"][k]["COLOR_0"]);
        assert_eq!(base.len(), delta.len());
        for (a, b) in base.chunks_exact(3).zip(delta.chunks_exact(3)) {
            assert!((a[0] - 2. / 3.).abs() < 1e-4);
            assert!((a[0] + b[0] - (k + 1) as f32 / 3.).abs() < 1e-4);
            assert_eq!(&b[1..], &[0., 0.]);
        }
    }
    let desc = &result.asset_ir.material_bake.materials[0].channels[0];
    let png = fs::read(out.join(&desc.uri)).unwrap();
    assert_eq!(t2a_ir::sha256_hex(&png), desc.sha256);
    let view = doc["images"][0]["bufferView"].as_u64().unwrap() as usize;
    let start = doc["bufferViews"][view]["byteOffset"].as_u64().unwrap_or(0) as usize;
    assert_eq!(&bin[start..start + png.len()], png);
    fs::remove_dir_all(out).unwrap();
}
