use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use t2a_runtime::{run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{
    BakeChannelKind, ConversionOptions, EngineTarget, SsaaFactor, TextureResolution,
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn scratch_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-adv-reg-{label}-{}-{}",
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
async fn e2e_r3f_webgpu_tsl_transform_controls_and_usegltf_roundtrip() {
    let out_dir = scratch_dir("r3f-tsl-usegltf");
    let entry_tsx = r##"
import * as THREE from "three/webgpu";
import { color, positionWorld, sin } from "three/tsl";
import { TransformControls, OrbitControls } from "@react-three/drei";

export default function TslWrappedBox() {
  void THREE;
  const band = sin(positionWorld.y.mul(8.0)).mul(0.25).add(0.75);
  return (
    <group name="tsl_scene_root">
      <OrbitControls />
      <TransformControls>
        <mesh name="tsl_box" position={[0, 0.5, 0]}>
          <boxGeometry args={[0.8, 0.8, 0.8]} />
          <meshPhysicalNodeMaterial colorNode={color("#38bdf8").mul(band)} roughness={0.3} metalness={0.25} />
        </mesh>
      </TransformControls>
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
    let mut req = PipelineRunRequest::new("adv-r3f-tsl", entry_tsx, "TslWrappedBox.tsx", opts.clone(), out_dir.clone());
    req.enable_blender = false;

    let res = run_conversion_pipeline(req, None).await.expect("r3f+tsl+TransformControls pipeline");
    let parity = res.parity_report.as_ref().expect("parity report");
    assert!(parity.passed, "R3F+TSL+TransformControls parity failed: {:?}", parity.failed_reasons);

    let r3f_glb_path = out_dir.join("presets/r3f/asset_r3f.glb");
    let r3f_glb_bytes = fs::read(&r3f_glb_path).expect("read asset_r3f.glb");
    let r3f_json = glb_header_json(&r3f_glb_bytes);
    let ext_req = r3f_json["extensionsRequired"].as_array().cloned().unwrap_or_default();
    assert!(!ext_req.iter().any(|v| v == "KHR_texture_basisu"), "R3F GLB must not require KTX2: {ext_req:?}");

    let tsx_path = out_dir.join("presets/r3f/TslWrappedBox.tsx");
    let tsx_src = fs::read_to_string(&tsx_path).expect("read TslWrappedBox.tsx");
    assert!(tsx_src.contains("ThreeElements[\"group\"]"), "expected React 19 ThreeElements:\n{tsx_src}");
    assert!(!tsx_src.contains("JSX.IntrinsicElements"), "removed React 18 JSX namespace:\n{tsx_src}");
    assert!(tsx_src.contains("nodes.tsl_box_mesh.geometry"), "expected disambiguated mesh node:\n{tsx_src}");

    let rt_dir = scratch_dir("r3f-usegltf-rt");
    let b64 = encode_base64(&r3f_glb_bytes);
    let comp_mod = tsx_src.replace("useGLTF.preload(DEFAULT_MODEL_URL);", "");
    let harness_tsx = format!(
        r##"
import {{ Canvas }} from "@react-three/fiber";
import TslWrappedBox from "./TslWrappedBox";
const raw = atob("{b64}");
const buf = new Uint8Array(raw.length);
for (let i = 0; i < raw.length; i += 1) buf[i] = raw.charCodeAt(i);
const url = URL.createObjectURL(new Blob([buf], {{ type: "model/gltf-binary" }}));
export default function Roundtrip() {{
  return (
    <Canvas camera={{{{ position: [2, 1.5, 2], fov: 40 }}}}>
      <ambientLight intensity={{0.6}} />
      <TslWrappedBox modelUrl={{url}} />
    </Canvas>
  );
}}
"##
    );
    let rt_opts = ConversionOptions { targets: vec![EngineTarget::CanonicalGlb], ..opts };
    let mut rt_req = PipelineRunRequest::new("adv-r3f-rt", &harness_tsx, "Roundtrip.tsx", rt_opts, rt_dir.clone());
    rt_req.enable_blender = false;
    rt_req.extra_files = BTreeMap::from([("TslWrappedBox.tsx".to_string(), comp_mod)]);
    let rt_res = run_conversion_pipeline(rt_req, None).await.expect("live useGLTF TSX roundtrip");
    let rt_parity = rt_res.parity_report.as_ref().expect("rt parity");
    assert!(rt_parity.passed, "live useGLTF TSX roundtrip failed: {:?}", rt_parity.failed_reasons);

    let _ = fs::remove_dir_all(&out_dir);
    let _ = fs::remove_dir_all(&rt_dir);
}

#[tokio::test]
async fn e2e_webgpu_canvas_textures_all_physical_extensions_and_transmission() {
    let out_dir = scratch_dir("webgpu-exts");
    let scene_js = r##"
import * as THREE from "three/webgpu";
import { color, float, positionWorld, sin, vec3 } from "three/tsl";
function mkTex(c1, c2) {
  const c = document.createElement("canvas"); c.width = 64; c.height = 64;
  const ctx = c.getContext("2d");
  ctx.fillStyle = c1; ctx.fillRect(0, 0, 64, 64);
  ctx.fillStyle = c2; ctx.fillRect(10, 10, 44, 44);
  const t = new THREE.CanvasTexture(c); t.needsUpdate = true; return t;
}
export function createScene() {
  const scene = new THREE.Scene();
  const w = sin(positionWorld.x.mul(5.0)).mul(0.5).add(0.5);
  const m = new THREE.MeshPhysicalNodeMaterial({
    name: "all_ext_webgpu",
    color: "#3b82f6", roughness: 0.3, metalness: 0.1,
    clearcoat: 0.9, clearcoatRoughness: 0.25,
    clearcoatNormalMap: mkTex("#8080ff", "#9070ff"),
    transmission: 0.6, thickness: 0.5,
    sheen: 0.8, sheenColor: "#f59e0b", sheenRoughness: 0.4,
    iridescence: 0.7, iridescenceThicknessMinimum: 150, iridescenceThicknessMaximum: 750,
    anisotropy: 0.8, anisotropyRotation: 0.7, anisotropyMap: mkTex("#80ff80", "#ff80ff"),
    specularIntensity: 0.9, specularColor: "#f472b6",
  });
  m.clearcoatNode = w;
  m.clearcoatRoughnessNode = float(0.2);
  m.transmissionNode = w.mul(0.6);
  m.thicknessNode = float(0.4);
  m.sheenNode = color("#f59e0b");
  m.sheenRoughnessNode = float(0.35);
  m.iridescenceNode = w.mul(0.7);
  m.iridescenceThicknessNode = float(450);
  m.specularColorNode = vec3(1.0, 0.5, 0.8);
  m.specularIntensityNode = float(0.85);
  const mesh = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), m);
  mesh.name = "ext_wg_box";
  scene.add(mesh);
  return scene;
}
export default createScene;
"##;
    let opts = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new("adv-wg-ext", scene_js, "all_ext_wg.js", opts, out_dir.clone());
    req.enable_blender = false;
    let res = run_conversion_pipeline(req, None).await.expect("webgpu all-ext pipeline");

    let parity = res.parity_report.as_ref().expect("parity report");
    assert!(parity.passed, "WebGPU all-ext parity failed: {:?}", parity.failed_reasons);

    let mat = &res.asset_ir.material_bake.materials[0];
    for kind in [
        BakeChannelKind::Clearcoat,
        BakeChannelKind::ClearcoatNormal,
        BakeChannelKind::Transmission,
        BakeChannelKind::Sheen,
        BakeChannelKind::Iridescence,
        BakeChannelKind::Anisotropy,
        BakeChannelKind::Specular,
    ] {
        assert!(mat.channels.iter().any(|c| c.channel == kind), "missing channel {kind:?}");
    }

    let glb_bytes = fs::read(&res.canonical_glb_path).expect("read canonical glb");
    let glb_json = glb_header_json(&glb_bytes);
    let exts = &glb_json["materials"][0]["extensions"];
    assert_eq!(exts["KHR_materials_iridescence"]["iridescenceThicknessMinimum"], 150.0);
    assert_eq!(exts["KHR_materials_iridescence"]["iridescenceThicknessMaximum"], 750.0);
    assert!(
        exts["KHR_materials_anisotropy"].get("anisotropyRotation").is_none(),
        "anisotropyRotation must be omitted when anisotropyTexture already encodes rotation"
    );

    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn e2e_morph_sum_gt_one_csm_batched_and_curve_extras() {
    let out_dir = scratch_dir("morph-csm-curve");
    let scene_js = r##"
import * as THREE from "three";
import CustomShaderMaterial from "three-custom-shader-material/vanilla";
import { Curves } from "three/addons/curves/CurveExtras.js";

export function createScene() {
  const scene = new THREE.Scene();

  const csmMat = new CustomShaderMaterial({
    baseMaterial: THREE.MeshStandardMaterial,
    fragmentShader: "void main() { csm_DiffuseColor = vec4(0.25, 0.82, 0.58, 1.0); }",
    roughness: 0.4,
    metalness: 0.2,
  });
  const csmMesh = new THREE.Mesh(new THREE.BoxGeometry(0.4, 0.4, 0.4), csmMat);
  csmMesh.name = "csm_cube";
  csmMesh.position.set(-0.9, 0.2, 0);
  scene.add(csmMesh);

  const bm = new THREE.BatchedMesh(2, 64, 96, new THREE.MeshStandardMaterial({ color: "#ffffff", roughness: 0.45 }));
  bm.name = "batched_cubes";
  const gId = bm.addGeometry(new THREE.BoxGeometry(0.32, 0.32, 0.32));
  const i0 = bm.addInstance(gId);
  bm.setMatrixAt(i0, new THREE.Matrix4().makeTranslation(-0.3, 0.16, 0));
  bm.setColorAt(i0, new THREE.Color("#ef4444"));
  const i1 = bm.addInstance(gId);
  bm.setMatrixAt(i1, new THREE.Matrix4().makeTranslation(-0.3, 0.52, 0));
  bm.setColorAt(i1, new THREE.Color("#22c55e"));
  scene.add(bm);

  const mGeo = new THREE.BoxGeometry(0.36, 0.36, 0.36);
  const pos = mGeo.attributes.position;
  const t0 = new Float32Array(pos.count * 3);
  const t1 = new Float32Array(pos.count * 3);
  for (let i = 0; i < pos.count; i += 1) {
    t0[i * 3] = pos.getX(i) * 1.25; t0[i * 3 + 1] = pos.getY(i) + 0.1; t0[i * 3 + 2] = pos.getZ(i);
    t1[i * 3] = pos.getX(i); t1[i * 3 + 1] = pos.getY(i) * 1.2; t1[i * 3 + 2] = pos.getZ(i) * 1.2;
  }
  mGeo.morphAttributes.position = [new THREE.BufferAttribute(t0, 3), new THREE.BufferAttribute(t1, 3)];
  mGeo.morphTargetsRelative = false;
  const mMesh = new THREE.Mesh(mGeo, new THREE.MeshStandardMaterial({ color: "#f59e0b", roughness: 0.4 }));
  mMesh.name = "morph_sum_gt_one";
  mMesh.morphTargetInfluences = [0.7, 0.7];
  mMesh.position.set(0.35, 0.25, 0);
  scene.add(mMesh);

  const knot = new THREE.Mesh(
    new THREE.TubeGeometry(new Curves.TrefoilKnot(0.18), 32, 0.03, 8, true),
    new THREE.MeshStandardMaterial({ color: "#6366f1", roughness: 0.35 }),
  );
  knot.name = "curve_knot";
  knot.position.set(0.95, 0.35, 0);
  scene.add(knot);

  return scene;
}
export default createScene;
"##;
    let opts = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new("adv-morph-csm", scene_js, "morph_csm.js", opts, out_dir.clone());
    req.enable_blender = false;
    let res = run_conversion_pipeline(req, None).await.expect("morph+csm+batched+curve pipeline");

    let parity = res.parity_report.as_ref().expect("parity report");
    assert!(parity.passed, "morph+csm+batched+curve parity failed: {:?}", parity.failed_reasons);
    assert!(
        parity.aggregate.world_normal_error_p95_deg < 2.0,
        "morph normal regression: p95={}",
        parity.aggregate.world_normal_error_p95_deg
    );

    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn e2e_multifile_webgpu_instanced_position_node_and_toon_phong_parity() {
    let out_wg = scratch_dir("wg-inst-disp");
    let tsl_helper = r##"
import * as THREE from "three/webgpu";
import { cos, float, mix, normalLocal, positionLocal, positionWorld, sin, vec3 } from "three/tsl";
export function makeDisplacedNodeMat() {
  const mat = new THREE.MeshPhysicalNodeMaterial({ name: "inst_disp_mat", roughness: 0.35, metalness: 0.15 });
  const w = sin(positionWorld.x.mul(3.0).add(positionWorld.y.mul(2.5))).mul(0.5).add(0.5);
  mat.colorNode = mix(vec3(0.2, 0.45, 0.72), vec3(0.75, 0.42, 0.25), w);
  const d = sin(positionLocal.y.mul(8.0).add(positionLocal.x.mul(6.0))).mul(cos(positionLocal.z.mul(6.0))).mul(float(0.02));
  mat.positionNode = positionLocal.add(normalLocal.mul(d));
  return mat;
}
"##;
    let entry_js = r##"
import * as THREE from "three";
import { makeDisplacedNodeMat } from "./tsl_helper.js";
export function createScene() {
  const scene = new THREE.Scene();
  const mat = makeDisplacedNodeMat();
  const geo = new THREE.IcosahedronGeometry(0.26, 2);
  const inst = new THREE.InstancedMesh(geo, mat, 4);
  inst.name = "displaced_clusters";
  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  const e = new THREE.Euler();
  const s = new THREE.Vector3();
  for (let i = 0; i < 4; i += 1) {
    const a = (i / 4) * Math.PI * 2;
    e.set(i * 0.4, a, i * 0.25);
    q.setFromEuler(e);
    s.set(0.9 + (i % 2) * 0.25, 0.85 + (i % 3) * 0.15, 1.0);
    m.compose(new THREE.Vector3(Math.cos(a) * 0.45, 0.35 + (i % 2) * 0.25, Math.sin(a) * 0.45), q, s);
    inst.setMatrixAt(i, m);
  }
  inst.instanceMatrix.needsUpdate = true;
  scene.add(inst);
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
    let mut req = PipelineRunRequest::new("adv-wg-inst-disp", entry_js, "entry.js", opts.clone(), out_wg.clone());
    req.enable_blender = false;
    req.extra_files = BTreeMap::from([("tsl_helper.js".to_string(), tsl_helper.to_string())]);
    let res = run_conversion_pipeline(req, None).await.expect("multifile webgpu instanced positionNode");
    assert_eq!(res.asset_ir.renderer_mode, t2a_types::RendererMode::WebgpuTsl);
    let parity = res.parity_report.as_ref().expect("parity report");
    assert!(parity.passed, "instanced positionNode parity failed: {:?}", parity.failed_reasons);
    let _ = fs::remove_dir_all(&out_wg);

    let out_gl = scratch_dir("toon-phong");
    let gl_js = r##"
import * as THREE from "three";
export function createScene() {
  const scene = new THREE.Scene();
  const toon = new THREE.Mesh(
    new THREE.SphereGeometry(0.32, 24, 18),
    new THREE.MeshToonMaterial({ name: "cel_body", color: "#3b82f6" }),
  );
  toon.position.set(-0.42, 0.36, 0);
  const phong = new THREE.Mesh(
    new THREE.CylinderGeometry(0.24, 0.28, 0.64, 16),
    new THREE.MeshPhongMaterial({ name: "dark_basalt", color: "#262a2e", specular: "#555555", shininess: 48 }),
  );
  phong.position.set(0.42, 0.36, 0);
  scene.add(toon, phong);
  return scene;
}
export default createScene;
"##;
    let mut req2 = PipelineRunRequest::new("adv-toon-phong", gl_js, "toon_phong.js", opts, out_gl.clone());
    req2.enable_blender = false;
    let res2 = run_conversion_pipeline(req2, None).await.expect("toon+phong pipeline");
    let p2 = res2.parity_report.as_ref().expect("toon+phong parity");
    assert!(p2.passed, "toon+phong parity failed: {:?}", p2.failed_reasons);
    let glb_json = glb_header_json(&fs::read(out_gl.join("canonical/asset.glb")).expect("read glb"));
    let exts = glb_json["extensionsUsed"].as_array().expect("extensionsUsed");
    assert!(exts.iter().any(|v| v == "KHR_materials_unlit"), "missing KHR_materials_unlit: {exts:?}");
    assert!(exts.iter().any(|v| v == "KHR_materials_specular"), "missing KHR_materials_specular: {exts:?}");
    let _ = fs::remove_dir_all(&out_gl);
}
