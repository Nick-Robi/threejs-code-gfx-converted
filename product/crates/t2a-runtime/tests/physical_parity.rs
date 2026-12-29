use std::fs;

use serde_json::Value;
use t2a_gpu::{encode_rgba8_png, srgb_to_linear};
use t2a_runtime::{run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{ConversionOptions, EngineTarget, SsaaFactor, TextureResolution};

const SCENE: &str = r##"
import * as THREE from "three/webgpu";
import { float, vec3 } from "three/tsl";

export function createScene() {
  const scene = new THREE.Scene();
  const data = new Uint8Array([64, 128, 0, 255]);
  const film = new THREE.DataTexture(data, 1, 1);
  film.needsUpdate = true;
  const material = new THREE.MeshPhysicalNodeMaterial({
    color: "#386ba9", roughness: 0.36, iridescence: 0.75, iridescenceIOR: 1.3,
    iridescenceMap: film, iridescenceThicknessMap: film,
    iridescenceThicknessMinimum: 150, iridescenceThicknessMaximum: 750,
    ior: 1.5, transmission: 0.3, thickness: 0.25,
  });
  material.specularColorNode = vec3(1, 0.5, 0.8);
  material.specularIntensityNode = float(0.85);
  scene.add(new THREE.Mesh(new THREE.BoxGeometry(), material));
  return scene;
}
"##;

fn assert_uniform_map(glb: &[u8], extension: &str, slots: [&str; 2], rgba: [u8; 4]) {
    let end = 20 + u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&glb[20..end]).unwrap();
    let ext = &json["materials"][0]["extensions"][extension];
    let index = ext[slots[0]]["index"].as_u64().unwrap();
    assert_eq!(ext[slots[1]]["index"], index);
    let source = json["textures"][index as usize]["source"].as_u64().unwrap();
    let view = json["images"][source as usize]["bufferView"]
        .as_u64()
        .unwrap();
    let range = &json["bufferViews"][view as usize];
    let start = end + 8 + range["byteOffset"].as_u64().unwrap_or(0) as usize;
    let len = range["byteLength"].as_u64().unwrap() as usize;
    let expected = encode_rgba8_png(&rgba.repeat(16), 4, 4).unwrap();
    assert_eq!(
        &glb[start..start + len],
        expected,
        "{extension} expected {rgba:?}"
    );
}

#[tokio::test]
async fn webgpu_keeps_film_channels_and_specular_phase_in_glb() {
    let out = std::env::temp_dir().join(format!("t2a-film-{}", uuid::Uuid::new_v4()));
    let options = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        run_parity_qa: true,
        bake_ao: false,
        ..Default::default()
    };
    let mut req = PipelineRunRequest::new("film", SCENE, "film.js", options, &out);
    req.enable_blender = false;
    let result = run_conversion_pipeline(req, None).await.unwrap();
    let glb = fs::read(result.canonical_glb_path).unwrap();
    assert_uniform_map(
        &glb,
        "KHR_materials_iridescence",
        ["iridescenceTexture", "iridescenceThicknessTexture"],
        [48, 128, 0, 255],
    );
    let film_f0 = (0.3_f32 / 2.3).powi(2);
    let quantized = |green: f32| 0.04 * srgb_to_linear(green / 255.) * (217. / 255.);
    assert!(0.04 * 0.5 * 0.85 < film_f0);
    assert!(quantized(187.) < film_f0 && quantized(188.) > film_f0);
    assert_uniform_map(
        &glb,
        "KHR_materials_specular",
        ["specularColorTexture", "specularTexture"],
        [255, 187, 231, 217],
    );
    let report = result.parity_report.unwrap();
    assert_eq!(report.views.len(), 14);
    assert!(report.passed, "{:?}", report.failed_reasons);
    for view in report.views {
        assert!(view.flip_mean < 0.05, "{view:?}");
    }
    fs::remove_dir_all(out).unwrap();
}
