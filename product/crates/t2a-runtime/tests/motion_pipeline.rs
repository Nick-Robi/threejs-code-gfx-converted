use std::fs;

use serde_json::Value;
use t2a_runtime::{run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{ConversionOptions, EngineTarget, SsaaFactor, TextureResolution};

const FACTORY: &str = r#"
import * as THREE from 'three';
export default function create() {
    const scene = new THREE.Group();
    scene.position.set(2, 3, 0);
    scene.rotation.z = Math.PI / 2;
    const geometry = new THREE.BoxGeometry();
    const material = new THREE.MeshBasicMaterial({ color: 0x86badd });
    const rigid = new THREE.Mesh(geometry, material);
    const soft = new THREE.Mesh(geometry.clone(), material);
    rigid.name = soft.name = 'Twin';
    rigid.position.x = -2;
    soft.position.x = 2;
    scene.add(rigid, soft);
    const p = soft.geometry.attributes.position;
    const x = p.getX(0);
    const update = t => {
        rigid.position.x = -2 + t;
        rigid.rotation.y = t;
        p.setX(0, x + 0.5*t);
        p.needsUpdate = true;
    };
    return {scene, update};
}
"#;

async fn convert(source: &str) -> (Value, Vec<u8>) {
    let out = std::env::temp_dir().join(format!("t2a-motion-{}", uuid::Uuid::new_v4()));
    let options = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        freeze_time_sec: 0.5,
        run_parity_qa: false,
        ..Default::default()
    };
    let mut req = PipelineRunRequest::new(
        "motion",
        source.to_owned(),
        "motion.js",
        options,
        out.clone(),
    );
    req.enable_blender = false;
    let result = run_conversion_pipeline(req, None)
        .await
        .expect("convert animated factory");
    let bytes = fs::read(result.canonical_glb_path).unwrap();
    let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc = serde_json::from_slice(&bytes[20..end]).unwrap();
    fs::remove_dir_all(out).unwrap();
    (doc, bytes[end + 8..].to_vec())
}

fn floats(doc: &Value, bin: &[u8], accessor: &Value) -> Vec<f32> {
    let a = &doc["accessors"][accessor.as_u64().unwrap() as usize];
    let view = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let len = view["byteLength"].as_u64().unwrap() as usize;
    bin[start..start + len]
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

#[tokio::test]
async fn native_motion_keeps_frozen_rest_and_independently_animated_twins() {
    let (doc, bin) = convert(FACTORY).await;
    let clip = &doc["animations"][0];
    let channels = clip["channels"]
        .as_array()
        .expect("motion lost during conversion");
    let channel = |path: &str| {
        channels
            .iter()
            .find(|c| c["target"]["path"] == path)
            .unwrap()
    };
    let node = |path| &doc["nodes"][channel(path)["target"]["node"].as_u64().unwrap() as usize];
    let moving = node("translation");
    let soft = node("weights");
    assert_ne!(moving["mesh"], soft["mesh"]);
    let sampler = &clip["samplers"][channel("translation")["sampler"].as_u64().unwrap() as usize];
    assert_eq!(sampler["interpolation"], "CUBICSPLINE");
    let times = floats(&doc, &bin, &sampler["input"]);
    assert_eq!(times.len(), 25);
    assert_eq!(times[24], 1.0);
    let values = floats(&doc, &bin, &sampler["output"]);
    let rest_y = moving["translation"][1].as_f64().unwrap() as f32;
    for k in [0, 12, 24] {
        assert!((values[9 * k + 4] - rest_y - (times[k] - 0.5)).abs() < 1e-5);
    }
    let mesh = &doc["meshes"][soft["mesh"].as_u64().unwrap() as usize];
    let targets = mesh["primitives"][0]["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 25);
    for k in [0, 12, 24] {
        let d = floats(&doc, &bin, &targets[k]["POSITION"]);
        let max = d
            .chunks_exact(3)
            .map(|p| p[1].abs())
            .fold(0.0_f32, f32::max);
        assert!((max - 0.5 * (times[k] - 0.5).abs()).abs() < 1e-5);
    }
    let (still, _) =
        convert(&FACTORY.replace("{scene, update}", "{scene, update, animation:false}")).await;
    assert!(still.get("animations").is_none());
}
