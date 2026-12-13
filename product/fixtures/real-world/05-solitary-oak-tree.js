import * as THREE from "three/webgpu";
import {
  clamp,
  float,
  mix,
  mx_fractal_noise_float,
  mx_noise_float,
  normalWorld,
  positionWorld,
  sin,
  smoothstep,
  vec3,
} from "three/tsl";
import { V3, addMuseumLights, addPart, cylGeo, mergeSolid, tubeGeo } from "./rw_kit.js";

function createOakMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(4.0), 4, 2.0, 0.5);
  const furrow = smoothstep(0.18, 0.82, sin(positionWorld.x.mul(10.0).add(positionWorld.z.mul(10.0)).add(fbm.mul(3.5))).mul(0.5).add(0.5));
  const frost = smoothstep(0.58, 0.92, normalWorld.y.add(fbm.mul(0.24)));

  const barkMat = new THREE.MeshStandardNodeMaterial({ name: "furrowed_winter_oak_bark" });
  barkMat.colorNode = mix(mix(vec3(0.16, 0.13, 0.11), vec3(0.32, 0.27, 0.22), furrow), vec3(0.84, 0.87, 0.92), frost.mul(0.72));
  barkMat.roughnessNode = clamp(float(0.86).sub(frost.mul(0.18)), 0.58, 0.96);
  barkMat.metalnessNode = float(0.02);

  const groundNoise = mx_fractal_noise_float(positionWorld.mul(3.2), 3, 2.0, 0.5).mul(0.5).add(0.5);
  const snowPatch = smoothstep(0.34, 0.72, groundNoise.add(normalWorld.y.mul(0.2)));
  const meadowMat = new THREE.MeshStandardNodeMaterial({ name: "frosted_winter_meadow" });
  meadowMat.colorNode = mix(vec3(0.38, 0.31, 0.22), vec3(0.84, 0.86, 0.91), snowPatch.mul(0.78));
  meadowMat.roughnessNode = float(0.92);
  meadowMat.metalnessNode = float(0.01);

  return { barkMat, meadowMat };
}

function makeRng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function growOakLimb(rng, origin, dir, len, rad, depth, out) {
  const anchor = origin.clone().addScaledVector(dir, -Math.max(0.06, rad * 2.2));
  const bend = V3((rng() - 0.5) * len * 0.32, (rng() - 0.35) * len * 0.16, (rng() - 0.5) * len * 0.32);
  const mid = origin.clone().addScaledVector(dir, len * 0.52).add(bend);
  const tip = origin.clone().addScaledVector(dir, len).add(bend.clone().multiplyScalar(1.2));
  const pts = [anchor, origin, mid, tip];
  const curve = new THREE.CatmullRomCurve3(pts);
  out.push(tubeGeo(pts, Math.max(8, 12 - depth), rad, Math.max(6, 9 - depth)));
  if (depth <= 0) return;
  const splits = depth >= 2 ? 3 : 2;
  for (let i = 0; i < splits; i += 1) {
    const yaw = (i / splits) * Math.PI * 2 + rng() * 0.9;
    const spread = depth === 2 ? 0.68 : 0.72;
    const nextDir = V3(dir.x + Math.cos(yaw) * spread, Math.max(0.14, dir.y * 0.68 + 0.2), dir.z + Math.sin(yaw) * spread).normalize();
    const tJoin = splits === 3 ? 0.46 + i * 0.16 : 0.52 + i * 0.24;
    const joinPt = curve.getPoint(tJoin);
    growOakLimb(rng, joinPt, nextDir, len * (0.66 + rng() * 0.14), rad * 0.64, depth - 1, out);
  }
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_solitary_oak_tree" });
  const root = Object.assign(new THREE.Group(), { name: "solitary_oak_tree_root" });
  const mats = createOakMaterials();
  const rng = makeRng(2026);
  const wood = [];

  for (let r = 0; r < 6; r += 1) {
    const a = (r / 6) * Math.PI * 2 + 0.25;
    wood.push(tubeGeo([V3(0, 0.22, 0), V3(Math.cos(a) * 0.28, 0.1, Math.sin(a) * 0.28), V3(Math.cos(a) * 0.58, 0.04, Math.sin(a) * 0.58)], 10, 0.085, 8));
  }
  const mainTrunk = [V3(0, 0.06, 0), V3(-0.04, 0.48, 0.02), V3(-0.08, 0.95, 0.03), V3(-0.02, 1.42, 0)];
  const sideBole = [V3(0.06, 0.12, -0.02), V3(0.24, 0.52, -0.06), V3(0.26, 0.96, -0.08)];
  wood.push(tubeGeo(mainTrunk, 16, 0.17, 12), tubeGeo(sideBole, 14, 0.12, 10));

  const primarySpecs = [
    [V3(-0.06, 0.78, 0.02), V3(-0.92, 0.22, 0.16), 0.95, 0.088],
    [V3(-0.08, 0.96, 0.03), V3(-0.76, 0.58, -0.32), 0.92, 0.082],
    [V3(0.24, 0.72, -0.05), V3(0.9, 0.24, 0.22), 0.96, 0.084],
    [V3(0.26, 0.96, -0.08), V3(0.72, 0.62, -0.24), 0.9, 0.078],
    [V3(-0.02, 1.38, 0.0), V3(-0.34, 0.88, 0.36), 0.88, 0.076],
    [V3(-0.02, 1.42, 0.0), V3(0.32, 0.9, -0.34), 0.86, 0.074],
    [V3(-0.02, 1.44, 0.0), V3(0.06, 0.98, 0.14), 0.84, 0.07],
  ];
  for (const [orig, dir, len, rad] of primarySpecs) {
    growOakLimb(rng, orig, dir.normalize(), len, rad, 2, wood);
  }

  addPart(root, cylGeo(1.15, 1.28, 0.12, 32), mats.meadowMat, "frosted_meadow_mound", [0, 0.06, 0]);
  addPart(root, mergeSolid(wood), mats.barkMat, "gnarled_oak_skeleton");
  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
