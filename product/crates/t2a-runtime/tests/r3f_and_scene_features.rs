use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use t2a_export::validate_canonical_glb;
use t2a_runtime::{run_conversion_pipeline, PipelineRunRequest};
use t2a_types::{
    BakeChannelKind, ConversionOptions, EngineTarget, SsaaFactor, TextureResolution,
};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-r3f-features-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn parse_glb_json(glb: &[u8]) -> Value {
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&glb[20..20 + json_len]).expect("parse glb json")
}

#[tokio::test]
async fn e2e_multifile_r3f_drei_and_tsx_export() {
    let out_dir = temp_dir("drei-multifile");
    let frame_module = r##"
import { RoundedBox } from "@react-three/drei";

export function FramePod() {
  return (
    <group name="frame_pod" position={[0, 0.45, 0]}>
      <RoundedBox name="chassis_shell" args={[0.9, 0.55, 0.7]} radius={0.08} smoothness={4}>
        <meshPhysicalMaterial color="#385478" metalness={0.65} roughness={0.28} clearcoat={0.8} />
      </RoundedBox>
      <mesh name="core_visor" position={[0, 0.04, 0.34]}>
        <boxGeometry args={[0.52, 0.18, 0.06]} />
        <meshStandardMaterial color="#102030" emissive="#22d3ee" emissiveIntensity={1.6} roughness={0.18} metalness={0.3} />
      </mesh>
    </group>
  );
}
"##;
    let entry_tsx = r##"
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Grid, Lightformer } from "@react-three/drei";
import { FramePod } from "./parts/frame";

export default function DreiPodScene() {
  return (
    <Canvas camera={{ position: [2.2, 1.6, 2.4], fov: 40 }}>
      <ambientLight intensity={0.4} />
      <directionalLight position={[3, 5, 4]} intensity={2.0} />
      <Environment resolution={64}>
        <Lightformer intensity={2} position={[0, 5, 2]} scale={[4, 4, 1]} />
      </Environment>
      <ContactShadows position={[0, 0, 0]} opacity={0.4} scale={6} blur={1.5} />
      <Grid args={[10, 10]} />
      <FramePod />
    </Canvas>
  );
}
"##;

    let options = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb, EngineTarget::R3f],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };

    let mut req = PipelineRunRequest::new(
        "test-r3f-drei",
        entry_tsx,
        "DreiPodScene.tsx",
        options,
        out_dir.clone(),
    );
    req.enable_blender = false;
    req.extra_files = BTreeMap::from([("parts/frame.tsx".to_string(), frame_module.to_string())]);

    let result = run_conversion_pipeline(req, None)
        .await
        .expect("multi-file R3F + Drei pipeline");

    assert!(result.asset_ir.material_bake.bake_duration_ms > 0.0);
    assert!(result.asset_ir.clay_mesh.submeshes.len() >= 2);
    for sub in &result.asset_ir.clay_mesh.submeshes {
        assert!(
            !sub.name.to_ascii_lowercase().contains("grid"),
            "Drei Grid leaked into asset submeshes: {}",
            sub.name
        );
    }

    let r3f_dir = out_dir.join("presets/r3f");
    assert!(r3f_dir.is_dir(), "missing presets/r3f directory");
    let tsx_file = fs::read_dir(&r3f_dir)
        .expect("read presets/r3f")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("tsx"))
        .expect("expected generated .tsx file in presets/r3f");
    let tsx_src = fs::read_to_string(&tsx_file).expect("read generated tsx");
    assert!(tsx_src.contains("useGLTF"));
    assert!(tsx_src.contains("useGLTF.preload"));

    let parity = result.parity_report.as_ref().expect("parity report");
    assert!(parity.passed, "R3F + Drei parity failed: {:?}", parity.failed_reasons);

    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn e2e_multimat_skinned_morph_line_points_and_extra_aovs() {
    let out_dir = temp_dir("scene-features");
    let scene_js = r##"
import * as THREE from "three";

function makePatternTex(c1, c2) {
  const c = document.createElement("canvas");
  c.width = 64; c.height = 64;
  const ctx = c.getContext("2d");
  ctx.fillStyle = c1; ctx.fillRect(0, 0, 64, 64);
  ctx.fillStyle = c2; ctx.fillRect(8, 8, 48, 48);
  const t = new THREE.CanvasTexture(c);
  t.needsUpdate = true;
  return t;
}

export function createScene() {
  const scene = new THREE.Scene();
  const root = new THREE.Group();
  root.name = "feature_rig_root";

  const matA = new THREE.MeshPhysicalMaterial({
    name: "coat_sheen_mat",
    color: "#3b5a7a",
    roughness: 0.35,
    metalness: 0.2,
    clearcoat: 1.0,
    clearcoatMap: makePatternTex("#404040", "#ffffff"),
    sheen: 1.0,
    sheenColor: "#f59e0b",
    sheenColorMap: makePatternTex("#804010", "#ffd080"),
    sheenRoughness: 0.45,
  });
  const matB = new THREE.MeshStandardMaterial({ name: "side_crimson", color: "#b91c1c", roughness: 0.5 });
  const matC = new THREE.MeshStandardMaterial({ name: "side_emerald", color: "#15803d", roughness: 0.5 });
  const multiBox = new THREE.Mesh(
    new THREE.BoxGeometry(0.5, 0.5, 0.5),
    [matA, matB, matC, matA, matB, matC],
  );
  multiBox.name = "multi_mat_cube";
  multiBox.position.set(-0.6, 0.25, 0);
  root.add(multiBox);

  const morphGeo = new THREE.BoxGeometry(0.35, 0.35, 0.35);
  const posAttr = morphGeo.attributes.position;
  const targetArr = new Float32Array(posAttr.count * 3);
  for (let i = 0; i < posAttr.count; i += 1) {
    targetArr[i * 3] = posAttr.getX(i) * 1.4;
    targetArr[i * 3 + 1] = posAttr.getY(i) + 0.35;
    targetArr[i * 3 + 2] = posAttr.getZ(i) * 1.4;
  }
  morphGeo.morphAttributes.position = [new THREE.BufferAttribute(targetArr, 3)];
  const morphMesh = new THREE.Mesh(morphGeo, matB);
  morphMesh.name = "morphed_pedestal";
  morphMesh.morphTargetInfluences = [1.0];
  morphMesh.position.set(0.0, 0.2, 0.0);
  root.add(morphMesh);

  const skinGeo = new THREE.CylinderGeometry(0.14, 0.14, 0.8, 12, 4);
  const sPos = skinGeo.attributes.position;
  const skinIndices = [];
  const skinWeights = [];
  for (let i = 0; i < sPos.count; i += 1) {
    const y = sPos.getY(i) + 0.4;
    const w1 = Math.min(1, Math.max(0, y / 0.8));
    skinIndices.push(0, 1, 0, 0);
    skinWeights.push(1 - w1, w1, 0, 0);
  }
  skinGeo.setAttribute("skinIndex", new THREE.Uint16BufferAttribute(skinIndices, 4));
  skinGeo.setAttribute("skinWeight", new THREE.Float32BufferAttribute(skinWeights, 4));
  const bone0 = new THREE.Bone(); bone0.name = "arm_base"; bone0.position.set(0.6, 0.0, 0.0);
  const bone1 = new THREE.Bone(); bone1.name = "arm_tip"; bone1.position.set(0.0, 0.8, 0.0);
  bone0.add(bone1);
  const skeleton = new THREE.Skeleton([bone0, bone1]);
  const skinned = new THREE.SkinnedMesh(skinGeo, matC);
  skinned.name = "skinned_limb";
  skinned.add(bone0);
  skinned.bind(skeleton);
  root.add(skinned);

  const lineGeo = new THREE.BufferGeometry().setFromPoints([
    new THREE.Vector3(-0.6, 0.65, 0),
    new THREE.Vector3(0.0, 0.9, 0),
    new THREE.Vector3(0.6, 0.8, 0),
  ]);
  const cable = new THREE.Line(lineGeo, new THREE.LineBasicMaterial({ color: "#38bdf8" }));
  cable.name = "power_cable";
  root.add(cable);

  const ptsGeo = new THREE.BufferGeometry().setFromPoints([
    new THREE.Vector3(-0.3, 0.95, 0.1),
    new THREE.Vector3(0.3, 0.95, -0.1),
  ]);
  const sparks = new THREE.Points(ptsGeo, new THREE.PointsMaterial({ color: "#fde047", size: 0.06 }));
  sparks.name = "marker_sparks";
  root.add(sparks);

  scene.add(root);
  return scene;
}
export default createScene;
"##;

    let options = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: false,
        ..ConversionOptions::default()
    };

    let mut req = PipelineRunRequest::new(
        "test-scene-features",
        scene_js,
        "features.js",
        options,
        out_dir.clone(),
    );
    req.enable_blender = false;

    let result = run_conversion_pipeline(req, None)
        .await
        .expect("scene features pipeline");

    assert!(result.asset_ir.material_bake.bake_duration_ms > 0.0);

    let names: Vec<&str> = result
        .asset_ir
        .clay_mesh
        .submeshes
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    let multi_subs: Vec<_> = result
        .asset_ir
        .clay_mesh
        .submeshes
        .iter()
        .filter(|s| s.name.starts_with("multi_mat_cube"))
        .collect();
    assert_eq!(multi_subs.len(), 6, "expected 6 material group splits on multi_mat_cube, got {names:?}");
    let unique_multi_mats: std::collections::BTreeSet<&str> = multi_subs
        .iter()
        .map(|s| s.material_id.as_str())
        .collect();
    assert_eq!(
        unique_multi_mats.len(),
        3,
        "expected 3 distinct material IDs across multi_mat_cube faces, got {unique_multi_mats:?}"
    );
    assert!(names.contains(&"power_cable"), "missing Line proxy in {names:?}");
    assert!(names.contains(&"marker_sparks"), "missing Points proxy in {names:?}");

    let morph_sub = result
        .asset_ir
        .clay_mesh
        .submeshes
        .iter()
        .find(|s| s.name == "morphed_pedestal")
        .expect("morphed_pedestal submesh");
    assert!(
        morph_sub.bounds.max[1] > 0.65,
        "morphTargetInfluences did not displace morphed_pedestal: {:?}",
        morph_sub.bounds
    );

    let coat_mat = result
        .asset_ir
        .material_bake
        .materials
        .iter()
        .find(|m| m.name == "coat_sheen_mat")
        .expect("coat_sheen_mat");
    assert!(coat_mat.channels.iter().any(|c| c.channel == BakeChannelKind::Clearcoat));
    assert!(coat_mat.channels.iter().any(|c| c.channel == BakeChannelKind::Sheen));

    let glb_bytes = fs::read(&result.canonical_glb_path).expect("read canonical glb");
    let glb_val = validate_canonical_glb(&glb_bytes).expect("validate canonical glb");
    assert!(glb_val.valid, "invalid glb: {:?}", glb_val.issues);
    let glb_json = parse_glb_json(&glb_bytes);
    let skins = glb_json["skins"].as_array().expect("canonical glb must emit glTF skins");
    assert_eq!(skins.len(), 1);
    assert_eq!(skins[0]["joints"].as_array().unwrap().len(), 2);

    let _ = fs::remove_dir_all(&out_dir);
}
