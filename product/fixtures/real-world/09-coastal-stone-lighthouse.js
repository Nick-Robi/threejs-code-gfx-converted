import * as THREE from "three/webgpu";
import {
  abs,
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
import { V3, addMuseumLights, addPart, boxGeo, cylGeo, latheGeo, mergeSolid, rboxGeo } from "./rw_kit.js";

function createLighthouseMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(4.5), 4, 2.0, 0.5).mul(0.5).add(0.5);
  const blockH = smoothstep(0.06, 0.22, abs(sin(positionWorld.y.mul(24.0))));
  const blockV = smoothstep(0.05, 0.2, abs(sin(positionWorld.x.mul(14.0).add(positionWorld.z.mul(14.0)))));
  const mortar = blockH.mul(blockV);
  const damp = smoothstep(0.45, 0.08, positionWorld.y);
  const algae = damp.mul(smoothstep(0.42, 0.78, fbm));

  const stoneBase = mix(vec3(0.42, 0.41, 0.37), vec3(0.64, 0.62, 0.56), fbm.mul(mortar));
  const stoneMat = new THREE.MeshStandardNodeMaterial({ name: "weathered_limestone_seawall" });
  stoneMat.colorNode = mix(stoneBase, vec3(0.22, 0.32, 0.16), algae.mul(0.75));
  stoneMat.roughnessNode = clamp(float(0.84).sub(damp.mul(0.22)), 0.52, 0.96);
  stoneMat.metalnessNode = float(0.02);

  const stuccoNoise = mx_noise_float(positionWorld.mul(10.0)).mul(0.5).add(0.5);
  const whiteMat = new THREE.MeshPhysicalNodeMaterial({ name: "whitewash_tower_plaster", clearcoat: 0.16, clearcoatRoughness: 0.65 });
  whiteMat.colorNode = mix(vec3(0.86, 0.87, 0.89), vec3(0.95, 0.95, 0.96), stuccoNoise);
  whiteMat.roughnessNode = clamp(float(0.62).add(stuccoNoise.mul(0.18)), 0.5, 0.85);
  whiteMat.metalnessNode = float(0.02);

  const redMat = new THREE.MeshPhysicalNodeMaterial({ name: "signal_red_lantern_iron", clearcoat: 0.72, clearcoatRoughness: 0.22 });
  redMat.colorNode = mix(vec3(0.68, 0.08, 0.08), vec3(0.86, 0.14, 0.12), stuccoNoise.mul(0.55));
  redMat.roughnessNode = float(0.28);
  redMat.metalnessNode = float(0.48);

  const glassMat = new THREE.MeshPhysicalNodeMaterial({
    name: "lantern_room_glass",
    transmission: 0.86,
    ior: 1.5,
    thickness: 0.08,
    clearcoat: 0.92,
    clearcoatRoughness: 0.06,
  });
  glassMat.colorNode = vec3(0.86, 0.95, 1.0);
  glassMat.roughnessNode = float(0.06);
  glassMat.metalnessNode = float(0.0);

  const beaconMat = new THREE.MeshPhysicalNodeMaterial({ name: "fresnel_beacon_lens", clearcoat: 0.95, clearcoatRoughness: 0.06 });
  beaconMat.colorNode = vec3(1.0, 0.94, 0.72);
  beaconMat.roughnessNode = float(0.08);
  beaconMat.metalnessNode = float(0.05);
  beaconMat.emissiveNode = vec3(1.0, 0.86, 0.45).mul(2.8);

  const ironMat = new THREE.MeshStandardNodeMaterial({ name: "cast_iron_bollards" });
  ironMat.colorNode = mix(vec3(0.18, 0.15, 0.14), vec3(0.32, 0.22, 0.16), fbm);
  ironMat.roughnessNode = float(0.62);
  ironMat.metalnessNode = float(0.76);

  return { stoneMat, whiteMat, redMat, glassMat, beaconMat, ironMat };
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_coastal_stone_lighthouse" });
  const root = Object.assign(new THREE.Group(), { name: "saint_martin_lighthouse_root" });
  const mats = createLighthouseMaterials();

  const seawall = mergeSolid([
    rboxGeo(1.75, 0.62, 1.75, 2, 0.03, [0, 0.31, 0]),
    rboxGeo(1.82, 0.08, 1.82, 2, 0.02, [0, 0.64, 0]),
    rboxGeo(1.66, 0.22, 1.66, 2, 0.02, [0, 0.78, 0]),
    boxGeo(1.72, 0.18, 0.12, [0, 0.96, 0.78]),
    boxGeo(1.72, 0.18, 0.12, [0, 0.96, -0.78]),
    boxGeo(0.12, 0.18, 1.5, [-0.78, 0.96, 0]),
  ]);
  addPart(root, seawall, mats.stoneMat, "limestone_harbor_bastion");

  const tower = mergeSolid([
    cylGeo(0.24, 0.28, 1.88, 32, [0, 1.77, 0]),
    latheGeo([[0.24, 0], [0.33, 0.04], [0.35, 0.1], [0.24, 0.14]], 32).translate(0, 2.66, 0),
  ]);
  addPart(root, tower, mats.whiteMat, "white_masonry_tower");

  const redParts = [
    cylGeo(0.35, 0.35, 0.045, 32, [0, 2.78, 0]),
    cylGeo(0.22, 0.24, 0.24, 24, [0, 2.91, 0]),
    cylGeo(0.045, 0.06, 0.14, 14, [0, 3.04, 0]),
    new THREE.TorusGeometry(0.335, 0.015, 8, 32).rotateX(Math.PI * 0.5).translate(0, 3.06, 0),
    new THREE.TorusGeometry(0.335, 0.012, 8, 32).rotateX(Math.PI * 0.5).translate(0, 2.93, 0),
    latheGeo([[0.01, -0.01], [0.24, -0.01], [0.24, 0.05], [0.18, 0.16], [0.06, 0.24], [0.03, 0.3], [0.008, 0.4]], 24).translate(0, 3.3, 0),
  ];
  for (let i = 0; i < 12; i += 1) {
    const a = (i / 12) * Math.PI * 2;
    redParts.push(cylGeo(0.011, 0.011, 0.29, 6, [Math.cos(a) * 0.335, 2.925, Math.sin(a) * 0.335]));
  }
  for (let i = 0; i < 6; i += 1) {
    const a = (i / 6) * Math.PI * 2;
    redParts.push(cylGeo(0.013, 0.013, 0.36, 6, [Math.cos(a) * 0.21, 3.16, Math.sin(a) * 0.21]));
  }
  addPart(root, mergeSolid(redParts), mats.redMat, "red_lantern_gallery_and_cupola");
  addPart(root, cylGeo(0.2, 0.2, 0.32, 24), mats.glassMat, "lantern_glass_drum", [0, 3.16, 0]);
  addPart(root, new THREE.OctahedronGeometry(0.11, 1), mats.beaconMat, "fresnel_beacon_core", [0, 3.16, 0]);

  const bollards = [];
  for (const [x, z] of [[-0.64, 0.62], [0.64, 0.62], [0.64, -0.62]]) {
    bollards.push(cylGeo(0.052, 0.062, 0.24, 14, [x, 1.0, z]), new THREE.SphereGeometry(0.058, 12, 8).translate(x, 1.12, z));
  }
  addPart(root, mergeSolid(bollards), mats.ironMat, "harbor_mooring_bollards");

  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
