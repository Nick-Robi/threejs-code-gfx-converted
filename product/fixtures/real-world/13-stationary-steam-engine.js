import * as THREE from "three/webgpu";
import {
  abs,
  clamp,
  cos,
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
import { V3, addMuseumLights, addPart, boxGeo, cylGeo, latheGeo, mergeSolid, rboxGeo, tubeGeo } from "./rw_kit.js";

function createEngineMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(5.5), 3, 2.0, 0.5).mul(0.5).add(0.5);
  const grain = mx_noise_float(positionWorld.mul(16.0)).mul(0.5).add(0.5);

  const greenCast = new THREE.MeshPhysicalNodeMaterial({ name: "fitchburg_forest_green_enamel", clearcoat: 0.65, clearcoatRoughness: 0.24 });
  greenCast.colorNode = mix(vec3(0.08, 0.24, 0.12), vec3(0.16, 0.36, 0.19), fbm.mul(0.65));
  greenCast.roughnessNode = clamp(float(0.28).add(fbm.mul(0.18)), 0.2, 0.52);
  greenCast.metalnessNode = float(0.42);

  const ribPattern = smoothstep(0.26, 0.34, abs(sin(positionLocal.z.mul(11.0))).mul(abs(cos(positionLocal.x.mul(7.0)))));
  const laggingMat = new THREE.MeshPhysicalNodeMaterial({ name: "brushed_steel_cylinder_lagging", clearcoat: 0.58, clearcoatRoughness: 0.2 });
  laggingMat.colorNode = mix(vec3(0.1, 0.26, 0.13), mix(vec3(0.58, 0.6, 0.58), vec3(0.76, 0.78, 0.76), grain), ribPattern);
  laggingMat.roughnessNode = clamp(mix(float(0.32), float(0.22), ribPattern), 0.16, 0.44);
  laggingMat.metalnessNode = clamp(mix(float(0.45), float(0.92), ribPattern), 0.4, 0.95);

  const brassMat = new THREE.MeshPhysicalNodeMaterial({ name: "machined_steam_brass", clearcoat: 0.72, clearcoatRoughness: 0.16 });
  brassMat.colorNode = mix(vec3(0.66, 0.5, 0.18), vec3(0.86, 0.7, 0.28), grain);
  brassMat.roughnessNode = float(0.24);
  brassMat.metalnessNode = float(0.92);

  const redValveMat = new THREE.MeshPhysicalNodeMaterial({ name: "crimson_valve_handwheel", clearcoat: 0.68, clearcoatRoughness: 0.22 });
  redValveMat.colorNode = mix(vec3(0.58, 0.08, 0.07), vec3(0.78, 0.14, 0.12), grain.mul(0.5));
  redValveMat.roughnessNode = float(0.3);
  redValveMat.metalnessNode = float(0.38);

  const darkIronMat = new THREE.MeshStandardNodeMaterial({ name: "cast_iron_exhaust_manifold" });
  darkIronMat.colorNode = mix(vec3(0.13, 0.14, 0.15), vec3(0.24, 0.25, 0.26), fbm);
  darkIronMat.roughnessNode = float(0.52);
  darkIronMat.metalnessNode = float(0.84);

  return { greenCast, laggingMat, brassMat, redValveMat, darkIronMat };
}

function buildFlywheelGeo() {
  const innerParts = [
    cylGeo(0.16, 0.16, 0.26, 20, [0, 0, 0], [0, 0, Math.PI * 0.5]),
    new THREE.TorusGeometry(0.64, 0.06, 14, 36).rotateY(Math.PI * 0.5),
  ];
  for (let i = 0; i < 6; i += 1) {
    const a = (i / 6) * Math.PI * 2;
    innerParts.push(cylGeo(0.036, 0.048, 0.62, 10, [0, Math.cos(a) * 0.33, Math.sin(a) * 0.33], [a, 0, 0]));
  }
  const rimProfile = [
    [0.68, -0.095], [0.76, -0.095], [0.76, 0.095], [0.68, 0.095], [0.68, -0.095],
  ];
  const smallRim = [
    [0.34, -0.06], [0.42, -0.06], [0.42, 0.06], [0.34, 0.06], [0.34, -0.06],
  ];
  return {
    wheelGreen: mergeSolid(innerParts),
    bigSteelRim: latheGeo(rimProfile, 36).rotateZ(Math.PI * 0.5),
    smallSteelRim: latheGeo(smallRim, 28).rotateZ(Math.PI * 0.5),
  };
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_fitchburg_steam_engine" });
  const root = Object.assign(new THREE.Group(), { name: "fitchburg_150hp_engine_root" });
  const mats = createEngineMaterials();

  const bedParts = [
    rboxGeo(1.05, 0.22, 2.55, 2, 0.03, [0, 0.11, 0]),
    rboxGeo(0.64, 0.54, 0.96, 2, 0.03, [0, 0.42, -0.58]),
    rboxGeo(0.56, 0.44, 0.58, 2, 0.03, [0, 0.42, 0.72]),
    cylGeo(0.46, 0.46, 0.1, 28, [0, 0.72, 1.16], [Math.PI * 0.5, 0, 0]),
    cylGeo(0.46, 0.46, 0.1, 28, [0, 0.72, 0.12], [Math.PI * 0.5, 0, 0]),
    cylGeo(0.35, 0.35, 0.08, 24, [-0.52, 0.88, -0.82], [0, 0, Math.PI * 0.5]),
  ];
  const { wheelGreen, bigSteelRim, smallSteelRim } = buildFlywheelGeo();
  addPart(root, mergeSolid([...bedParts, wheelGreen.translate(0.52, 0.88, -0.82)]), mats.greenCast, "cast_iron_bed_and_flywheel");

  const cylParts = [
    cylGeo(0.44, 0.44, 1.0, 32, [0, 0.72, 0.64], [Math.PI * 0.5, 0, 0]),
    cylGeo(0.048, 0.048, 0.98, 16, [0, 0.72, -0.34], [Math.PI * 0.5, 0, 0]),
    bigSteelRim.translate(0.52, 0.88, -0.82),
    smallSteelRim.translate(-0.52, 0.88, -0.82),
  ];
  for (let b = 0; b < 12; b += 1) {
    const a = (b / 12) * Math.PI * 2;
    cylParts.push(cylGeo(0.022, 0.022, 0.06, 6, [Math.cos(a) * 0.37, 0.72 + Math.sin(a) * 0.37, 1.22], [Math.PI * 0.5, 0, 0]));
  }
  addPart(root, mergeSolid(cylParts), mats.laggingMat, "steam_cylinder_and_piston_rod");

  const darkParts = [
    cylGeo(0.18, 0.2, 0.46, 20, [0, 1.26, 0.64]),
    tubeGeo([V3(0, 1.44, 0.64), V3(0, 1.66, 0.56), V3(-0.14, 1.72, 0.36)], 16, 0.13, 12),
    cylGeo(0.09, 0.09, 1.25, 16, [0, 0.88, -0.82], [0, 0, Math.PI * 0.5]),
  ];
  addPart(root, mergeSolid(darkParts), mats.darkIronMat, "steam_chest_and_crankshaft");

  const brassParts = [
    tubeGeo([V3(0.32, 1.24, 1.06), V3(0.32, 1.24, 0.22)], 12, 0.024, 8),
    cylGeo(0.065, 0.065, 0.16, 16, [0.22, 0.84, -0.28]),
    cylGeo(0.024, 0.028, 0.24, 12, [0.22, 0.72, -0.28]),
    cylGeo(0.055, 0.055, 0.14, 16, [0.22, 0.82, -0.58]),
    cylGeo(0.022, 0.026, 0.22, 12, [0.22, 0.71, -0.58]),
    cylGeo(0.032, 0.036, 0.36, 12, [0.32, 1.08, 1.04]),
    cylGeo(0.032, 0.036, 0.36, 12, [0.32, 1.08, 0.24]),
    boxGeo(0.04, 0.22, 0.34, [0.34, 1.32, 0.64]),
  ];
  addPart(root, mergeSolid(brassParts), mats.brassMat, "brass_lubricators_and_piping");

  const makeWheel = (cx, cy, cz, r, tubeR, axis) => {
    const w = [];
    if (axis === "x") {
      w.push(
        new THREE.TorusGeometry(r, tubeR, 10, 24).rotateY(Math.PI * 0.5).translate(cx, cy, cz),
        cylGeo(tubeR * 1.4, tubeR * 1.4, 0.28, 10, [cx + 0.12, cy, cz], [0, 0, Math.PI * 0.5]),
        cylGeo(tubeR * 0.7, tubeR * 0.7, r * 2, 8, [cx, cy, cz]),
        cylGeo(tubeR * 0.7, tubeR * 0.7, r * 2, 8, [cx, cy, cz], [Math.PI * 0.5, 0, 0]),
      );
    } else {
      w.push(
        new THREE.TorusGeometry(r, tubeR, 8, 18).rotateX(Math.PI * 0.5).translate(cx, cy, cz),
        cylGeo(tubeR * 1.3, tubeR * 1.3, 0.14, 10, [cx, cy - 0.06, cz]),
        cylGeo(tubeR * 0.7, tubeR * 0.7, r * 2, 8, [cx, cy, cz], [0, 0, Math.PI * 0.5]),
        cylGeo(tubeR * 0.7, tubeR * 0.7, r * 2, 8, [cx, cy, cz], [Math.PI * 0.5, 0, 0]),
      );
    }
    return w;
  };
  const redParts = [
    ...makeWheel(-0.22, 1.42, 0.64, 0.15, 0.018, "x"),
    ...makeWheel(0.32, 1.31, 1.04, 0.075, 0.012, "y"),
    ...makeWheel(0.32, 1.31, 0.24, 0.075, 0.012, "y"),
  ];
  addPart(root, mergeSolid(redParts), mats.redValveMat, "crimson_valve_wheels");

  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
