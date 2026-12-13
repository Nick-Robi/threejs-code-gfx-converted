import * as THREE from "three/webgpu";
import {
  clamp,
  float,
  mix,
  mx_fractal_noise_float,
  mx_noise_float,
  positionLocal,
  positionWorld,
  sin,
  smoothstep,
  vec3,
} from "three/tsl";
import { V3, addMuseumLights, addPart, boxGeo, cylGeo, extrudePoly, latheGeo, mergeSolid, rboxGeo } from "./rw_kit.js";

function createSwordMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(10.0), 4, 2.0, 0.5).mul(0.5).add(0.5);
  const grain = mx_noise_float(positionWorld.mul(24.0)).mul(0.5).add(0.5);
  const patina = smoothstep(0.52, 0.86, fbm);

  const bladeSteel = new THREE.MeshPhysicalNodeMaterial({ name: "forged_gothic_blade_steel", clearcoat: 0.65, clearcoatRoughness: 0.2 });
  bladeSteel.colorNode = mix(vec3(0.72, 0.73, 0.75), vec3(0.48, 0.47, 0.45), patina.mul(0.45));
  bladeSteel.roughnessNode = clamp(float(0.22).add(patina.mul(0.26)), 0.16, 0.56);
  bladeSteel.metalnessNode = clamp(float(0.95).sub(patina.mul(0.12)), 0.8, 0.97);

  const guardSteel = new THREE.MeshPhysicalNodeMaterial({ name: "brushed_iron_hilt_steel", clearcoat: 0.42, clearcoatRoughness: 0.3 });
  guardSteel.colorNode = mix(vec3(0.64, 0.65, 0.67), vec3(0.42, 0.42, 0.43), fbm.mul(0.5));
  guardSteel.roughnessNode = clamp(float(0.3).add(grain.mul(0.18)), 0.22, 0.54);
  guardSteel.metalnessNode = float(0.92);

  const leatherStitch = sin(positionLocal.y.mul(42.0)).mul(0.5).add(0.5);
  const gripLeather = new THREE.MeshPhysicalNodeMaterial({ name: "cord_wrapped_black_leather", sheen: 0.35, sheenRoughness: 0.75 });
  gripLeather.colorNode = mix(vec3(0.08, 0.075, 0.075), vec3(0.16, 0.145, 0.135), grain.mul(0.6).add(leatherStitch.mul(0.4)));
  gripLeather.roughnessNode = clamp(float(0.68).add(grain.mul(0.18)), 0.56, 0.9);
  gripLeather.metalnessNode = float(0.04);

  const standOak = new THREE.MeshStandardNodeMaterial({ name: "museum_display_oak" });
  standOak.colorNode = mix(vec3(0.26, 0.22, 0.19), vec3(0.36, 0.31, 0.26), fbm);
  standOak.roughnessNode = float(0.72);
  standOak.metalnessNode = float(0.04);

  return { bladeSteel, guardSteel, gripLeather, standOak };
}

function buildDiamondBladeGeo() {
  const segs = 28;
  const pos = [];
  const uvs = [];
  const len = 1.62;
  const ringPts = (t) => {
    const y = t * len;
    const hw = 0.046 * (1 - t * 0.78) + (t > 0.92 ? -0.01 * ((t - 0.92) / 0.08) : 0);
    const hz = 0.012 * (1 - t * 0.65);
    const w = Math.max(0.002, hw);
    const z = Math.max(0.0015, hz);
    return [V3(-w, y, 0), V3(0, y, z), V3(w, y, 0), V3(0, y, -z)];
  };
  const pushTri = (a, b, c, ua, va, ub, vb, uc, vc) => {
    pos.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
    uvs.push(ua, va, ub, vb, uc, vc);
  };
  for (let i = 0; i < segs; i += 1) {
    const t0 = i / segs;
    const t1 = (i + 1) / segs;
    const r0 = ringPts(t0);
    const r1 = ringPts(t1);
    for (let k = 0; k < 4; k += 1) {
      const kn = (k + 1) % 4;
      pushTri(r0[k], r0[kn], r1[kn], k * 0.25, t0, (k + 1) * 0.25, t0, (k + 1) * 0.25, t1);
      pushTri(r0[k], r1[kn], r1[k], k * 0.25, t0, (k + 1) * 0.25, t1, k * 0.25, t1);
    }
  }
  const tip = V3(0, len + 0.08, 0);
  const topR = ringPts(1);
  for (let k = 0; k < 4; k += 1) {
    const kn = (k + 1) % 4;
    pushTri(topR[k], topR[kn], tip, k * 0.25, 1, (k + 1) * 0.25, 1, 0.5, 1);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute("uv", new THREE.Float32BufferAttribute(uvs, 2));
  g.computeVertexNormals();
  return g;
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_gothic_longsword" });
  const root = Object.assign(new THREE.Group(), { name: "hand_and_a_half_sword_root" });
  const mats = createSwordMaterials();

  const stand = mergeSolid([
    rboxGeo(0.56, 0.06, 0.24, 2, 0.015, [0, 0.03, 0]),
    rboxGeo(0.14, 0.16, 0.1, 2, 0.012, [0, 0.11, 0]),
  ]);
  addPart(root, stand, mats.standOak, "museum_sword_stand");

  const sword = Object.assign(new THREE.Group(), { name: "gothic_longsword_assembly" });
  sword.position.set(0, 0.14, 0);

  addPart(sword, buildDiamondBladeGeo().translate(0, 0.46, 0), mats.bladeSteel, "diamond_section_blade");

  const guard = mergeSolid([
    extrudePoly(
      [[-0.27, -0.014], [-0.04, -0.016], [0, -0.065], [0.04, -0.016], [0.27, -0.014], [0.27, 0.014], [0.04, 0.016], [0, 0.065], [-0.04, 0.016], [-0.27, 0.014]],
      0.024,
      0.004,
      2,
    ).translate(0, 0.46, -0.012),
    cylGeo(0.022, 0.026, 0.14, 8, [0, 0.19, 0]),
    latheGeo([[0.01, -0.035], [0.046, -0.032], [0.068, -0.01], [0.068, 0.01], [0.046, 0.032], [0.01, 0.035]], 28).rotateX(Math.PI * 0.5).translate(0, 0.08, 0),
    cylGeo(0.014, 0.016, 0.03, 10, [0, 0.015, 0]),
  ]);
  addPart(sword, guard, mats.guardSteel, "crossguard_and_wheel_pommel");

  const grip = mergeSolid([
    latheGeo([[0.024, 0], [0.028, 0.06], [0.024, 0.12], [0.032, 0.21], [0.038, 0.24]], 18).scale(1.15, 1, 0.78).translate(0, 0.24, 0),
    rboxGeo(0.095, 0.042, 0.044, 2, 0.012, [0, 0.47, 0]),
  ]);
  addPart(sword, grip, mats.gripLeather, "waisted_leather_grip_and_chappe");

  root.add(sword);
  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
