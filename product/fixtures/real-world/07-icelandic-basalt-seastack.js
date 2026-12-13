import * as THREE from "three/webgpu";
import {
  clamp,
  float,
  mix,
  mx_fractal_noise_float,
  mx_worley_noise_float,
  normalWorld,
  positionWorld,
  smoothstep,
  vec3,
} from "three/tsl";
import { createNoise3D } from "simplex-noise";
import { addMuseumLights, addPart, cylGeo, mergeSolid } from "./rw_kit.js";

function makeRng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function createSeastackMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(3.6), 4, 2.1, 0.52).mul(0.5).add(0.5);
  const cracks = clamp(mx_worley_noise_float(positionWorld.mul(7.5)), 0.0, 1.0);
  const heightMask = smoothstep(0.68, 1.25, positionWorld.y);
  const slopeMask = smoothstep(0.18, 0.68, normalWorld.y.add(fbm.mul(0.32)));
  const mossMask = heightMask.mul(slopeMask);

  const basalt = mix(vec3(0.08, 0.09, 0.1), vec3(0.2, 0.21, 0.2), cracks.mul(0.65).add(fbm.mul(0.35)));
  const moss = mix(vec3(0.18, 0.3, 0.07), vec3(0.38, 0.48, 0.11), fbm);

  const cliffMat = new THREE.MeshStandardNodeMaterial({ name: "icelandic_basalt_and_moss" });
  cliffMat.colorNode = mix(basalt, moss, mossMask);
  cliffMat.roughnessNode = clamp(float(0.76).add(mossMask.mul(0.16)).sub(cracks.mul(0.14)), 0.56, 0.96);
  cliffMat.metalnessNode = float(0.04);

  const ripple = mx_fractal_noise_float(positionWorld.mul(5.2), 3, 2.0, 0.5).mul(0.5).add(0.5);
  const foam = smoothstep(0.62, 0.9, ripple);
  const oceanMat = new THREE.MeshPhysicalNodeMaterial({ name: "north_atlantic_surf", clearcoat: 0.82, clearcoatRoughness: 0.14 });
  oceanMat.colorNode = mix(vec3(0.14, 0.22, 0.29), vec3(0.78, 0.84, 0.89), foam.mul(0.55));
  oceanMat.roughnessNode = clamp(float(0.22).add(foam.mul(0.36)), 0.14, 0.65);
  oceanMat.metalnessNode = float(0.04);

  return { cliffMat, oceanMat };
}

function buildBasaltStackGeo() {
  const noise3 = createNoise3D(makeRng(707));
  const stack = new THREE.CylinderGeometry(0.18, 1.08, 2.15, 42, 30, false);
  stack.translate(0, 1.075, 0);
  const pos = stack.getAttribute("position");
  for (let i = 0; i < pos.count; i += 1) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    const z = pos.getZ(i);
    const t = Math.max(0, Math.min(1, y / 2.15));
    const ridgeX = x * (1.28 - t * 0.22) + (t > 0.45 ? -0.18 * (t - 0.45) : 0);
    const ridgeZ = z * (0.82 + 0.12 * Math.sin(t * Math.PI));
    const n1 = noise3(ridgeX * 1.4, y * 1.2, ridgeZ * 1.4);
    const n2 = noise3(ridgeX * 3.4 + 4.0, y * 3.0, ridgeZ * 3.4 - 2.0) * 0.35;
    const strata = Math.sin(y * 11.0 + n1 * 2.4) * 0.045;
    const scaleR = 1.0 + (n1 * 0.24 + n2 * 0.14 + strata) * (0.35 + 0.65 * Math.sin(t * Math.PI));
    const peakLift = (0.5 + 0.5 * Math.tanh(-ridgeX * 2.4)) * 0.24 * t * t;
    const yNew = t < 0.02 ? 0.02 : Math.max(0.04, y + peakLift + n2 * 0.035 * Math.sin(t * Math.PI));
    pos.setXYZ(i, ridgeX * scaleR, yNew, ridgeZ * scaleR);
  }
  stack.computeVertexNormals();

  const skerry = new THREE.IcosahedronGeometry(0.28, 2);
  const sp = skerry.getAttribute("position");
  for (let i = 0; i < sp.count; i += 1) {
    const x = sp.getX(i);
    const y = sp.getY(i);
    const z = sp.getZ(i);
    const f = 0.85 + 0.25 * noise3(x * 4, y * 4, z * 4);
    sp.setXYZ(i, x * 1.3 * f + 1.45, y * 0.52 * f + 0.18, z * 0.85 * f + 0.18);
  }
  skerry.computeVertexNormals();
  return mergeSolid([stack, skerry]);
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_icelandic_basalt_seastack" });
  const root = Object.assign(new THREE.Group(), { name: "valahnukamol_seastack_root" });
  const mats = createSeastackMaterials();

  addPart(root, cylGeo(1.95, 2.05, 0.12, 42), mats.oceanMat, "atlantic_sea_shelf", [0, 0.06, 0]);
  addPart(root, buildBasaltStackGeo(), mats.cliffMat, "valahnukamol_basalt_seastack");
  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
