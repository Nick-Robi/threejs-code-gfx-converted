import * as THREE from "three/webgpu";
import {
  clamp,
  float,
  mix,
  mx_fractal_noise_float,
  mx_worley_noise_float,
  normalWorld,
  positionWorld,
  sin,
  smoothstep,
  vec3,
} from "three/tsl";
import { V3, addMuseumLights, addPart, cylGeo, mergeSolid, tubeGeo } from "./rw_kit.js";

function createTurtleMaterials() {
  const scute = clamp(mx_worley_noise_float(positionWorld.mul(5.2)), 0.0, 1.0);
  const fbm = mx_fractal_noise_float(positionWorld.mul(4.0), 3, 2.0, 0.5).mul(0.5).add(0.5);
  const scuteBorder = smoothstep(0.52, 0.85, scute);

  const shellMat = new THREE.MeshPhysicalNodeMaterial({ name: "turtle_scute_carapace", clearcoat: 0.68, clearcoatRoughness: 0.24 });
  shellMat.colorNode = mix(vec3(0.24, 0.29, 0.16), vec3(0.46, 0.38, 0.22), scuteBorder.mul(0.75).add(fbm.mul(0.25)));
  shellMat.roughnessNode = clamp(float(0.32).add(scuteBorder.mul(0.22)), 0.22, 0.64);
  shellMat.metalnessNode = float(0.03);

  const scaleCell = clamp(mx_worley_noise_float(positionWorld.mul(13.5)), 0.0, 1.0);
  const dorsal = smoothstep(-0.2, 0.38, normalWorld.y);
  const scaleFill = smoothstep(0.18, 0.68, scaleCell);
  const skinMat = new THREE.MeshPhysicalNodeMaterial({ name: "turtle_scaly_skin", clearcoat: 0.45, clearcoatRoughness: 0.32 });
  skinMat.colorNode = mix(
    mix(vec3(0.68, 0.66, 0.52), vec3(0.24, 0.28, 0.22), scaleFill.mul(0.55)),
    mix(vec3(0.18, 0.23, 0.17), vec3(0.46, 0.48, 0.34), scaleFill),
    dorsal,
  );
  skinMat.roughnessNode = clamp(float(0.44).add(scaleFill.mul(0.24)), 0.32, 0.78);
  skinMat.metalnessNode = float(0.02);

  const plastronMat = new THREE.MeshStandardNodeMaterial({ name: "turtle_ivory_plastron" });
  plastronMat.colorNode = mix(vec3(0.76, 0.72, 0.54), vec3(0.86, 0.82, 0.66), fbm);
  plastronMat.roughnessNode = float(0.52);
  plastronMat.metalnessNode = float(0.02);

  const sandRipple = sin(positionWorld.x.mul(9.0).add(fbm.mul(2.5))).mul(0.5).add(0.5);
  const sandMat = new THREE.MeshStandardNodeMaterial({ name: "rippled_reef_sand" });
  sandMat.colorNode = mix(vec3(0.62, 0.66, 0.58), vec3(0.78, 0.8, 0.72), sandRipple);
  sandMat.roughnessNode = float(0.88);
  sandMat.metalnessNode = float(0.01);

  return { shellMat, skinMat, plastronMat, sandMat };
}

function buildFlipperGeo(side) {
  const pts = [
    V3(side * 0.24, 0.49, 0.26),
    V3(side * 0.62, 0.36, 0.24),
    V3(side * 0.96, 0.24, 0.04),
    V3(side * 1.12, 0.18, -0.26),
  ];
  const g = tubeGeo(pts, 20, 0.115, 12);
  const p = g.getAttribute("position");
  for (let i = 0; i < p.count; i += 1) {
    const x = p.getX(i);
    const y = p.getY(i);
    const z = p.getZ(i);
    const dist = Math.min(1, Math.max(0, (Math.abs(x) - 0.22) / 0.92));
    const cy = 0.49 - dist * 0.31;
    const flatY = cy + (y - cy) * (0.48 - dist * 0.2);
    p.setXYZ(i, x, flatY, z);
  }
  g.computeVertexNormals();
  return g;
}

function buildRearFlipperGeo(side) {
  const g = tubeGeo([V3(side * 0.16, 0.35, -0.34), V3(side * 0.34, 0.3, -0.66), V3(side * 0.48, 0.26, -0.92)], 14, 0.088, 10);
  const p = g.getAttribute("position");
  for (let i = 0; i < p.count; i += 1) {
    const z = p.getZ(i);
    const t = Math.min(1, Math.max(0, (-0.34 - z) / 0.58));
    const cy = 0.35 - t * 0.09;
    p.setY(i, cy + (p.getY(i) - cy) * 0.44);
  }
  g.computeVertexNormals();
  return g;
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_green_sea_turtle" });
  const root = Object.assign(new THREE.Group(), { name: "green_sea_turtle_root" });
  const mats = createTurtleMaterials();

  const sandPad = cylGeo(1.38, 1.48, 0.1, 36, [0, 0.05, 0]);
  const sp = sandPad.getAttribute("position");
  for (let i = 0; i < sp.count; i += 1) {
    if (sp.getY(i) > 0.06) sp.setY(i, sp.getY(i) + Math.sin(sp.getX(i) * 5.2 + sp.getZ(i) * 1.5) * 0.025);
  }
  sandPad.computeVertexNormals();
  addPart(root, sandPad, mats.sandMat, "reef_sand_seabed");

  const carapace = new THREE.SphereGeometry(0.62, 32, 20, 0, Math.PI * 2, 0, Math.PI * 0.56).scale(0.92, 0.58, 1.24);
  const rim = new THREE.TorusGeometry(0.56, 0.048, 10, 32).rotateX(Math.PI * 0.5).scale(0.94, 0.55, 1.26);
  addPart(root, mergeSolid([carapace, rim]).rotateX(-0.18).translate(0, 0.44, -0.06), mats.shellMat, "turtle_carapace_shell");

  const plastron = cylGeo(0.52, 0.46, 0.09, 28).scale(0.88, 1, 1.18).rotateX(-0.18).translate(0, 0.42, -0.06);
  addPart(root, plastron, mats.plastronMat, "turtle_plastron");

  const headNeck = mergeSolid([
    tubeGeo([V3(0, 0.52, 0.46), V3(0, 0.68, 0.72), V3(0, 0.82, 0.88)], 16, 0.115, 14),
    new THREE.SphereGeometry(0.155, 22, 16).scale(0.84, 0.82, 1.26).rotateX(-0.22).translate(0, 0.86, 0.96),
    buildFlipperGeo(-1),
    buildFlipperGeo(1),
    buildRearFlipperGeo(-1),
    buildRearFlipperGeo(1),
  ]);
  addPart(root, headNeck, mats.skinMat, "turtle_head_and_flippers");

  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
