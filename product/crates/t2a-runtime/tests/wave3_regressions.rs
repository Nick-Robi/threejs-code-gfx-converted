use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use t2a_runtime::{run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{ConversionOptions, EngineTarget, SsaaFactor, TextureResolution};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn scratch_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-w3-reg-{label}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir scratch");
    dir
}

fn glb_header_json(bytes: &[u8]) -> Value {
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + len]).expect("glb json")
}

fn encode_base64(input: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[tokio::test]
async fn e2e_unnamed_multimaterial_r3f_usegltf_roundtrip_preserves_distinct_materials() {
    let out_dir = scratch_dir("r3f-unnamed-mats");
    let entry_tsx = r##"
export default function MultiColorBlocks() {
  return (
    <group name="multi_color_root">
      <mesh name="red_block" position={[-0.65, 0.35, 0]}>
        <boxGeometry args={[0.45, 0.7, 0.45]} />
        <meshStandardMaterial color="#e11d48" roughness={0.45} metalness={0.1} />
      </mesh>
      <mesh name="green_block" position={[0, 0.35, 0]}>
        <boxGeometry args={[0.45, 0.7, 0.45]} />
        <meshStandardMaterial color="#16a34a" roughness={0.55} metalness={0.05} />
      </mesh>
      <mesh name="blue_block" position={[0.65, 0.35, 0]}>
        <boxGeometry args={[0.45, 0.7, 0.45]} />
        <meshPhysicalMaterial color="#2563eb" roughness={0.22} metalness={0.65} clearcoat={0.85} />
      </mesh>
    </group>
  );
}
"##;
    let opts = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb, EngineTarget::R3f],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new("w3-r3f-mats", entry_tsx, "MultiColorBlocks.tsx", opts.clone(), out_dir.clone());
    req.enable_blender = false;
    let res = run_conversion_pipeline(req, None).await.expect("r3f multi-mat conversion");
    assert!(res.parity_report.as_ref().expect("parity").passed);

    let r3f_glb_bytes = fs::read(out_dir.join("presets/r3f/asset_r3f.glb")).expect("read asset_r3f.glb");
    let r3f_json = glb_header_json(&r3f_glb_bytes);
    let mat_names: Vec<&str> = r3f_json["materials"]
        .as_array()
        .expect("materials array")
        .iter()
        .filter_map(|m| m["name"].as_str())
        .collect();
    let unique: HashSet<&str> = mat_names.iter().copied().collect();
    assert_eq!(mat_names.len(), 3, "expected 3 distinct materials, got {mat_names:?}");
    assert_eq!(unique.len(), 3, "duplicate material names collapse R3F useGLTF map: {mat_names:?}");

    let tsx_src = fs::read_to_string(out_dir.join("presets/r3f/MultiColorBlocks.tsx")).expect("read tsx");
    for name in &mat_names {
        assert!(tsx_src.contains(name), "generated TSX missing material key `{name}`:\n{tsx_src}");
    }

    let rt_dir = scratch_dir("r3f-unnamed-mats-rt");
    let b64 = encode_base64(&r3f_glb_bytes);
    let comp_mod = tsx_src.replace("useGLTF.preload(DEFAULT_MODEL_URL);", "");
    let harness_tsx = format!(
        r##"
import {{ Canvas }} from "@react-three/fiber";
import MultiColorBlocks from "./MultiColorBlocks";
const raw = atob("{b64}");
const buf = new Uint8Array(raw.length);
for (let i = 0; i < raw.length; i += 1) buf[i] = raw.charCodeAt(i);
const url = URL.createObjectURL(new Blob([buf], {{ type: "model/gltf-binary" }}));
export default function Roundtrip() {{
  return (
    <Canvas camera={{{{ position: [2, 1.5, 2], fov: 40 }}}}>
      <ambientLight intensity={{0.6}} />
      <MultiColorBlocks modelUrl={{url}} />
    </Canvas>
  );
}}
"##
    );
    let rt_opts = ConversionOptions { targets: vec![EngineTarget::CanonicalGlb], ..opts };
    let mut rt_req = PipelineRunRequest::new("w3-r3f-mats-rt", &harness_tsx, "Roundtrip.tsx", rt_opts, rt_dir.clone());
    rt_req.enable_blender = false;
    rt_req.extra_files = BTreeMap::from([("MultiColorBlocks.tsx".to_string(), comp_mod)]);
    let rt_res = run_conversion_pipeline(rt_req, None).await.expect("live useGLTF multi-mat roundtrip");
    assert_eq!(rt_res.asset_ir.material_bake.materials.len(), 3, "live R3F mount collapsed distinct materials");
    assert!(rt_res.parity_report.as_ref().expect("rt parity").passed);

    let _ = fs::remove_dir_all(&out_dir);
    let _ = fs::remove_dir_all(&rt_dir);
}

#[tokio::test]
async fn e2e_line_segments_normal_proxy_and_sharp_canvas_texture_parity() {
    let out_dir = scratch_dir("lines-and-canvas");
    let scene_js = r##"
import * as THREE from "three";
export function createScene() {
  const scene = new THREE.Scene();
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 256;
  const ctx = c.getContext("2d");
  const grad = ctx.createLinearGradient(0, 0, 256, 256);
  grad.addColorStop(0, "#991b1b");
  grad.addColorStop(0.5, "#dc2626");
  grad.addColorStop(1, "#7f1d1d");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, 256, 256);
  ctx.fillStyle = "#f1f5f9";
  ctx.fillRect(0, 96, 256, 64);
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = tex.wrapT = THREE.RepeatWrapping;
  tex.needsUpdate = true;

  const cyl = new THREE.Mesh(
    new THREE.CylinderGeometry(0.32, 0.32, 0.92, 24),
    new THREE.MeshStandardMaterial({ name: "striped_hull", map: tex, roughness: 0.45, metalness: 0.15 }),
  );
  cyl.name = "striped_cylinder";
  cyl.position.set(-0.48, 0.48, 0);
  cyl.rotation.z = 0.55;
  scene.add(cyl);

  const core = new THREE.Mesh(
    new THREE.IcosahedronGeometry(0.36, 1),
    new THREE.MeshStandardMaterial({ name: "core_mat", color: "#334155", roughness: 0.5 }),
  );
  core.name = "wire_core";
  core.position.set(0.48, 0.48, 0);
  scene.add(core);

  const lines = new THREE.LineSegments(
    new THREE.EdgesGeometry(new THREE.IcosahedronGeometry(0.37, 0)),
    new THREE.LineBasicMaterial({ color: "#38bdf8" }),
  );
  lines.name = "wire_cage";
  lines.position.set(0.48, 0.48, 0);
  scene.add(lines);
  return scene;
}
export default createScene;
"##;
    let opts = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X2,
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new("w3-lines-canvas", scene_js, "lines_canvas.js", opts, out_dir.clone());
    req.enable_blender = false;
    let res = run_conversion_pipeline(req, None).await.expect("lines+canvas pipeline");
    let parity = res.parity_report.as_ref().expect("parity report");
    assert!(
        parity.passed,
        "lines proxy normal or striped CanvasTexture parity failed: {:?} (dE00={:.3}, norm={:.3})",
        parity.failed_reasons,
        parity.aggregate.albedo_delta_e00_mean,
        parity.aggregate.world_normal_error_mean_deg
    );
    let _ = fs::remove_dir_all(&out_dir);
}
