import * as THREE from "three/webgpu";
import {
  abs,
  clamp,
  cos,
  float,
  mix,
  mx_fractal_noise_float,
  mx_noise_float,
  positionWorld,
  sin,
  smoothstep,
  vec3,
} from "three/tsl";
import { V3, addMuseumLights, addPart, boxGeo, cylGeo, extrudePoly, latheGeo, mergeSolid, rboxGeo, tubeGeo } from "./rw_kit.js";

function createArmorMaterials() {
  const etchBand = smoothstep(0.58, 0.88, abs(sin(positionWorld.x.mul(18.0).add(positionWorld.y.mul(5.0)))));
  const filigree = mx_fractal_noise_float(positionWorld.mul(22.0), 3, 2.2, 0.5).mul(0.5).add(0.5);
  const etchMask = etchBand.mul(smoothstep(0.42, 0.72, filigree));
  const steelMat = new THREE.MeshPhysicalNodeMaterial({
    name: "etched_gothic_steel",
    clearcoat: 0.78,
    clearcoatRoughness: 0.16,
    ior: 1.6,
  });
  steelMat.colorNode = mix(vec3(0.76, 0.78, 0.82), vec3(0.32, 0.34, 0.37), etchMask.mul(0.68));
  steelMat.roughnessNode = clamp(float(0.18).add(etchMask.mul(0.38)), 0.14, 0.64);
  steelMat.metalnessNode = clamp(float(0.94).sub(etchMask.mul(0.22)), 0.68, 0.96);

  const strapNoise = mx_noise_float(positionWorld.mul(14.0)).mul(0.5).add(0.5);
  const leatherMat = new THREE.MeshPhysicalNodeMaterial({ name: "crimson_leather_straps", sheen: 0.35, sheenRoughness: 0.75 });
  leatherMat.colorNode = mix(vec3(0.52, 0.11, 0.08), vec3(0.74, 0.22, 0.15), strapNoise);
  leatherMat.roughnessNode = clamp(float(0.62).add(strapNoise.mul(0.18)), 0.5, 0.88);
  leatherMat.metalnessNode = float(0.04);

  const woolNoise = mx_fractal_noise_float(positionWorld.mul(18.0), 3, 2.0, 0.5).mul(0.5).add(0.5);
  const mailMat = new THREE.MeshStandardNodeMaterial({ name: "charcoal_arming_doublet" });
  mailMat.colorNode = mix(vec3(0.14, 0.15, 0.16), vec3(0.24, 0.25, 0.26), woolNoise);
  mailMat.roughnessNode = float(0.88);
  mailMat.metalnessNode = float(0.12);

  const plinthMat = new THREE.MeshStandardNodeMaterial({ name: "cream_museum_plinth" });
  plinthMat.colorNode = mix(vec3(0.78, 0.73, 0.63), vec3(0.84, 0.79, 0.7), strapNoise.mul(0.35));
  plinthMat.roughnessNode = float(0.76);
  plinthMat.metalnessNode = float(0.02);

  const brassMat = new THREE.MeshPhysicalNodeMaterial({ name: "gilt_rivet_brass", clearcoat: 0.55, clearcoatRoughness: 0.22 });
  brassMat.colorNode = vec3(0.8, 0.63, 0.28);
  brassMat.roughnessNode = float(0.26);
  brassMat.metalnessNode = float(0.92);

  return { steelMat, leatherMat, mailMat, plinthMat, brassMat };
}

function buildHelmetGeo() {
  const skull = latheGeo([[0.005, 0], [0.11, 0.02], [0.145, 0.12], [0.15, 0.22], [0.11, 0.31], [0.005, 0.35]], 28).scale(0.92, 1.0, 1.08);
  const comb = extrudePoly([[-0.09, 0.0], [0.09, 0.0], [0.11, 0.09], [0.0, 0.13], [-0.11, 0.08]], 0.028, 0.005, 2)
    .translate(0, 0, -0.014).rotateY(Math.PI * 0.5).translate(0, 0.26, 0.0);
  const visor = extrudePoly([[-0.11, 0], [0.11, 0], [0.09, 0.1], [0, 0.14], [-0.09, 0.1]], 0.14, 0.008, 2)
    .rotateX(-0.18).translate(0, 0.07, 0.04);
  const gorget = latheGeo([[0.11, -0.06], [0.16, -0.04], [0.12, 0.03], [0.105, 0.08]], 26);
  return mergeSolid([skull, comb, visor, gorget]);
}

function buildArmoredLimbGeos() {
  const steel = [];
  const leather = [];
  const brass = [];
  const pauldron = latheGeo([[0.09, 0], [0.175, 0.04], [0.16, 0.12], [0.11, 0.19], [0.005, 0.22]], 22);
  for (const s of [-1, 1]) {
    steel.push(
      pauldron.clone().scale(1.0, 1.0, 1.15).rotateZ(-s * 0.42).translate(s * 0.26, 1.37, 0),
      cylGeo(0.072, 0.06, 0.32, 18, [s * 0.31, 1.24, 0.01], [0.08, 0, -s * 0.14]),
      new THREE.SphereGeometry(0.074, 16, 12).scale(1.15, 0.9, 1.0).translate(s * 0.35, 1.08, 0.02),
      cylGeo(0.06, 0.048, 0.3, 18, [s * 0.33, 0.94, 0.06], [-0.26, 0, s * 0.08]),
      rboxGeo(0.088, 0.12, 0.1, 2, 0.02, [s * 0.31, 0.79, 0.11], [-0.2, 0, s * 0.06]),
      cylGeo(0.108, 0.084, 0.44, 20, [s * 0.14, 0.68, 0.01], [0.04, 0, s * 0.04]),
      new THREE.SphereGeometry(0.086, 16, 12).scale(1.05, 0.95, 1.12).translate(s * 0.15, 0.46, 0.03),
      latheGeo([[0.056, 0], [0.068, 0.14], [0.08, 0.28], [0.074, 0.4]], 20).translate(s * 0.15, 0.07, 0.01),
      rboxGeo(0.11, 0.076, 0.25, 3, 0.024, [s * 0.15, 0.06, 0.07]),
      tubeGeo([V3(s * 0.15, 0.09, -0.02), V3(s * 0.15, 0.09, -0.14)], 6, 0.014, 6),
    );
    leather.push(
      boxGeo(0.04, 0.022, 0.16, [s * 0.2, 1.52, 0.01], [0.16, s * 0.25, -s * 0.22]),
      boxGeo(0.032, 0.12, 0.036, [s * 0.15, 0.94, 0.135], [0.08, 0, s * 0.08]),
      boxGeo(0.032, 0.12, 0.036, [s * 0.08, 0.94, 0.145], [0.08, 0, s * 0.04]),
      boxGeo(0.032, 0.024, 0.16, [s * 0.15, 0.45, -0.01]),
      boxGeo(0.032, 0.024, 0.15, [s * 0.15, 0.25, -0.01]),
    );
    for (let r = 0; r < 5; r += 1) {
      brass.push(new THREE.SphereGeometry(0.012, 8, 6).translate(s * (0.21 + r * 0.018), 1.48 - r * 0.028, 0.085));
    }
  }
  return { limbSteel: mergeSolid(steel), strapGeo: mergeSolid(leather), rivetGeo: mergeSolid(brass) };
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_medieval_plate_knight" });
  const root = Object.assign(new THREE.Group(), { name: "medieval_plate_knight_root" });
  const mats = createArmorMaterials();

  addPart(root, cylGeo(0.46, 0.48, 0.06, 36), mats.plinthMat, "museum_plinth", [0, 0.03, 0]);
  const cuirass = latheGeo(
    [[0.01, 0], [0.17, 0.04], [0.155, 0.12], [0.235, 0.3], [0.255, 0.48], [0.17, 0.6], [0.11, 0.65]],
    32,
  ).scale(1.06, 1.0, 0.82);
  const tassets = [];
  for (const s of [-1, 1]) {
    for (let k = 0; k < 4; k += 1) {
      tassets.push(rboxGeo(0.17, 0.075, 0.16, 2, 0.015, [s * 0.13, 0.86 - k * 0.068, 0.05], [0.12, 0, s * 0.08]));
    }
  }
  const { limbSteel, strapGeo, rivetGeo } = buildArmoredLimbGeos();
  addPart(root, mergeSolid([cuirass.translate(0, 0.94, 0), ...tassets, limbSteel]), mats.steelMat, "knight_plate_armor");
  addPart(root, buildHelmetGeo(), mats.steelMat, "knight_armet_helmet", [0, 1.58, 0.01], [0.06, 0.12, 0]);
  addPart(root, rboxGeo(0.28, 0.24, 0.22, 2, 0.04), mats.mailMat, "arming_doublet_pelvis", [0, 0.86, -0.01]);
  addPart(root, strapGeo, mats.leatherMat, "crimson_buckled_straps");
  addPart(root, rivetGeo, mats.brassMat, "armor_brass_rivets");

  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
