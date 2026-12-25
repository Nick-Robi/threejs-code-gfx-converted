use std::fs;

use t2a_runtime::{run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{ConversionOptions, EngineTarget, SsaaFactor, TextureResolution};

const SOURCE: &str = r#"
import * as THREE from "three/webgpu";
import { attribute, varying } from "three/tsl";

export default async function createScene() {
  const palette = await (await fetch("/local/palette.json")).json();
  const geo = new THREE.BoxGeometry(1, 1, 1, 2, 2, 2).toNonIndexed();
  const count = geo.getAttribute("position").count;
  const tint = new Float32Array(count * 3);
  for (let i = 0; i < count; i += 1) tint.set(palette[Math.floor(i / 6) % palette.length], i * 3);
  geo.setAttribute("tint", new THREE.BufferAttribute(tint, 3));
  const material = new THREE.MeshStandardNodeMaterial({ roughness: 0.6 });
  material.colorNode = varying(attribute("tint", "vec3"));
  const scene = new THREE.Scene();
  scene.add(new THREE.Mesh(geo, material), new THREE.DirectionalLight(0xffffff, 3));
  return scene;
}
"#;

#[tokio::test]
async fn node_colors_read_from_custom_attributes_and_local_assets_reach_the_glb() {
    let root = std::env::temp_dir().join(format!("t2a-custom-attributes-{}", std::process::id()));
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    fs::write(assets.join("palette.json"), "[[0.9,0.1,0.1],[0.1,0.8,0.2],[0.1,0.2,0.9]]").unwrap();
    let options = ConversionOptions {
        resolution: TextureResolution::Res1024,
        ssaa_factor: SsaaFactor::X2,
        targets: vec![EngineTarget::CanonicalGlb],
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new("custom-attributes", SOURCE.to_string(), "tinted.js".to_string(), options, root.join("out"));
    req.enable_blender = false;
    req.local_assets = Some(assets);
    let result = run_conversion_pipeline(req, None).await.expect("convert");
    let report = result.parity_report.expect("parity report");
    fs::remove_dir_all(&root).unwrap();
    assert!(report.passed, "{:?}", report.failed_reasons);
    assert!(report.aggregate.albedo_delta_e00_mean < 1.0, "{:?}", report.aggregate);
}
