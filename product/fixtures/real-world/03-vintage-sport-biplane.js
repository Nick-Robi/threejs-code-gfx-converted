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
import { V3, addMuseumLights, addPart, boxGeo, cylGeo, extrudePoly, latheGeo, mergeSolid, rboxGeo, tubeGeo } from "./rw_kit.js";

function createBiplaneMaterials() {
  const rib = smoothstep(0.35, 0.85, sin(positionWorld.x.mul(18.0)).mul(0.5).add(0.5));
  const noise = mx_noise_float(positionWorld.mul(6.0)).mul(0.5).add(0.5);

  const yellowPaint = new THREE.MeshPhysicalNodeMaterial({ name: "chrome_yellow_dope", clearcoat: 0.72, clearcoatRoughness: 0.18 });
  yellowPaint.colorNode = mix(vec3(0.84, 0.66, 0.04), vec3(0.95, 0.78, 0.09), noise.mul(0.45));
  yellowPaint.roughnessNode = clamp(float(0.24).add(noise.mul(0.1)), 0.18, 0.42);
  yellowPaint.metalnessNode = float(0.08);

  const creamWing = new THREE.MeshPhysicalNodeMaterial({ name: "cream_linen_wing", clearcoat: 0.48, clearcoatRoughness: 0.28 });
  creamWing.colorNode = mix(vec3(0.86, 0.84, 0.75), vec3(0.94, 0.93, 0.86), rib.mul(0.55));
  creamWing.roughnessNode = clamp(float(0.36).add(rib.mul(0.14)), 0.28, 0.58);
  creamWing.metalnessNode = float(0.02);

  const grain = sin(positionLocal.x.mul(36.0).add(mx_fractal_noise_float(positionLocal.mul(14.0), 3, 2.0, 0.5).mul(4.0))).mul(0.5).add(0.5);
  const tipMask = smoothstep(0.46, 0.56, positionLocal.x.abs());
  const mahoganyProp = new THREE.MeshPhysicalNodeMaterial({ name: "varnished_mahogany_prop", clearcoat: 0.92, clearcoatRoughness: 0.1 });
  mahoganyProp.colorNode = mix(mix(vec3(0.32, 0.14, 0.05), vec3(0.54, 0.28, 0.1), grain), vec3(0.66, 0.1, 0.08), tipMask);
  mahoganyProp.roughnessNode = float(0.16);
  mahoganyProp.metalnessNode = float(0.04);

  const radialBlack = new THREE.MeshStandardNodeMaterial({ name: "cast_iron_radial_engine" });
  radialBlack.colorNode = mix(vec3(0.09, 0.1, 0.11), vec3(0.18, 0.19, 0.21), noise);
  radialBlack.roughnessNode = float(0.46);
  radialBlack.metalnessNode = float(0.84);

  const aluminum = new THREE.MeshPhysicalNodeMaterial({ name: "spun_aluminum_hub", clearcoat: 0.65, clearcoatRoughness: 0.14 });
  aluminum.colorNode = vec3(0.82, 0.85, 0.88);
  aluminum.roughnessNode = float(0.18);
  aluminum.metalnessNode = float(0.95);

  const rubber = new THREE.MeshStandardNodeMaterial({ name: "rubber_tires" });
  rubber.colorNode = vec3(0.11, 0.11, 0.12);
  rubber.roughnessNode = float(0.84);
  rubber.metalnessNode = float(0.02);

  return { yellowPaint, creamWing, mahoganyProp, radialBlack, aluminum, rubber };
}

function buildRadialEngineGeos() {
  const finParts = [];
  for (let i = 0; i < 5; i += 1) {
    const a = (i / 5) * Math.PI * 2 + Math.PI * 0.5;
    const dx = Math.cos(a);
    const dy = Math.sin(a);
    finParts.push(cylGeo(0.072, 0.068, 0.26, 14, [dx * 0.24, 0.72 + dy * 0.24, 1.26], [0, 0, a - Math.PI * 0.5]));
    for (let f = 0; f < 4; f += 1) {
      const r = 0.16 + f * 0.045;
      finParts.push(cylGeo(0.095, 0.095, 0.016, 14, [dx * r, 0.72 + dy * r, 1.26], [0, 0, a - Math.PI * 0.5]));
    }
  }
  const spinner = mergeSolid([
    latheGeo([[0.01, -0.14], [0.22, -0.1], [0.21, 0.04], [0.19, 0.12], [0.12, 0.18], [0.01, 0.24]], 24).rotateX(Math.PI * 0.5).translate(0, 0.72, 1.24),
  ]);
  return { cylindersGeo: mergeSolid(finParts), hubGeo: spinner };
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "real_world_vintage_sport_biplane" });
  const root = Object.assign(new THREE.Group(), { name: "arrow_sport_biplane_root" });
  const mats = createBiplaneMaterials();

  const fuse = latheGeo(
    [[0.01, -1.65], [0.07, -1.4], [0.17, -0.55], [0.27, 0.35], [0.26, 0.96], [0.22, 1.03], [0.01, 1.05]],
    28,
  ).scale(1.0, 1.12, 1.0).rotateX(Math.PI * 0.5).translate(0, 0.72, 0);
  const struts = [];
  for (const s of [-1, 1]) {
    struts.push(
      tubeGeo([V3(s * 0.92, 0.56, 0.18), V3(s * 1.16, 1.22, 0.42)], 8, 0.022, 8),
      tubeGeo([V3(s * 0.34, 0.86, 0.36), V3(s * 0.46, 1.22, 0.42)], 8, 0.018, 8),
      tubeGeo([V3(s * 0.22, 0.58, 0.72), V3(s * 0.52, 0.18, 0.64), V3(s * 0.18, 0.56, 0.22)], 12, 0.02, 8),
      tubeGeo([V3(0, 0.5, 0.66), V3(s * 0.52, 0.18, 0.64)], 8, 0.018, 8),
    );
  }
  const fin = extrudePoly([[0, 0], [0.46, 0], [0.3, 0.48], [0.04, 0.44]], 0.04, 0.01, 2)
    .rotateY(Math.PI * 0.5).translate(-0.02, 0.76, -1.16);
  addPart(root, mergeSolid([fuse, ...struts, fin]), mats.yellowPaint, "biplane_fuselage_and_struts");

  const upperWing = rboxGeo(3.2, 0.075, 0.56, 3, 0.026, [0, 1.24, 0.42]);
  const lowerWing = rboxGeo(2.85, 0.075, 0.52, 3, 0.026, [0, 0.56, 0.18]);
  const tailWing = rboxGeo(1.06, 0.042, 0.36, 2, 0.014, [0, 0.78, -1.34]);
  addPart(root, mergeSolid([upperWing, lowerWing, tailWing]), mats.creamWing, "biplane_linen_wings");

  const propBlade = extrudePoly(
    [[-0.68, -0.028], [-0.4, -0.056], [0, -0.042], [0.4, -0.056], [0.68, -0.028], [0.68, 0.028], [0.4, 0.056], [0, 0.042], [-0.4, 0.056], [-0.68, 0.028]],
    0.024,
    0.008,
    2,
  ).translate(0, 0, -0.012).rotateZ(-0.18);
  addPart(root, propBlade, mats.mahoganyProp, "mahogany_propeller", [0, 0.72, 1.36]);

  const { cylindersGeo, hubGeo } = buildRadialEngineGeos();
  addPart(root, cylindersGeo, mats.radialBlack, "five_cyl_radial_engine");
  addPart(root, hubGeo, mats.aluminum, "aluminum_spinner_and_crankcase");

  const tireParts = [];
  const rimParts = [];
  for (const s of [-1, 1]) {
    tireParts.push(new THREE.TorusGeometry(0.18, 0.042, 12, 28).rotateY(Math.PI * 0.5).translate(s * 0.52, 0.22, 0.64));
    rimParts.push(cylGeo(0.145, 0.145, 0.025, 18, [s * 0.52, 0.22, 0.64], [0, 0, Math.PI * 0.5]));
  }
  addPart(root, mergeSolid(tireParts), mats.rubber, "landing_gear_tires");
  addPart(root, mergeSolid(rimParts), mats.aluminum, "wire_wheel_rims");

  scene.add(root);
  return addMuseumLights(scene);
}

export default createScene;
