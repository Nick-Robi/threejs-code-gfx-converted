import * as THREE from "three/webgpu";
import { float, mix, positionWorld, sin, smoothstep, vec3 } from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit } from "./detail/geom_kit";
import { makeTslMicroMaterial } from "./detail/tsl_kit";

const G = makeGeomKit(THREE, mergeGeometries);

function createAeroMaterials() {
  const crankcaseAlum = makeTslMicroMaterial(
    "cnc_billet_6061_crankcase_aluminum",
    { clearcoat: 0.25, clearcoatRoughness: 0.24 },
    {
      preset: "cnc_billet_metal", size: 2048, repeat: [8, 8], normalStrength: 3.6, normalScale: 1.25,
      primaryRgb: [0.72, 0.75, 0.79], secondaryRgb: [0.44, 0.47, 0.52], baseRoughness: 0.28, baseMetalness: 0.95, seed: 1401,
    },
  );

  const castIronCyl = makeTslMicroMaterial(
    "parkerized_finned_cylinder_alloy",
    {},
    {
      preset: "chiselled_limestone", size: 1536, repeat: [10, 10], normalStrength: 3.0, normalScale: 1.05,
      primaryRgb: [0.18, 0.20, 0.23], secondaryRgb: [0.08, 0.09, 0.11], baseRoughness: 0.54, baseMetalness: 0.84, seed: 1402,
    },
  );

  const chromePushrod = makeTslMicroMaterial(
    "hard_chromed_valve_pushrod_steel",
    { clearcoat: 0.45, clearcoatRoughness: 0.08 },
    {
      preset: "cnc_billet_metal", size: 1536, repeat: [6, 6], normalStrength: 1.6, normalScale: 0.55,
      primaryRgb: [0.91, 0.93, 0.96], secondaryRgb: [0.68, 0.72, 0.78], baseRoughness: 0.12, baseMetalness: 0.99, seed: 1403,
    },
  );

  const heatExhaust = makeTslMicroMaterial(
    "inconel_heat_tinted_collector_exhaust",
    { iridescence: 0.94, iridescenceIOR: 1.44 },
    {
      preset: "damascus_steel", size: 2048, repeat: [7, 4], normalStrength: 3.2, normalScale: 1.1,
      primaryRgb: [0.56, 0.40, 0.28], secondaryRgb: [0.22, 0.26, 0.48], accentRgb: [0.78, 0.62, 0.36],
      baseRoughness: 0.26, baseMetalness: 0.96, seed: 1404,
    },
  );
  const heatBand = smoothstep(-0.3, 0.5, sin(positionWorld.z.mul(10.0).add(positionWorld.y.mul(4.0))));
  heatExhaust.colorNode = mix(heatExhaust.colorNode, vec3(0.28, 0.42, 0.76), heatBand.mul(0.45));

  const knurledBrass = makeTslMicroMaterial(
    "knurled_an_aviation_brass_fittings",
    {},
    {
      preset: "walnut_checkering", size: 2048, repeat: [10, 10], normalStrength: 4.2, normalScale: 1.38,
      primaryRgb: [0.86, 0.66, 0.24], secondaryRgb: [0.45, 0.31, 0.09], baseRoughness: 0.28, baseMetalness: 0.94, seed: 1405,
    },
  );

  const braidedHose = makeTslMicroMaterial(
    "stainless_braided_aero_oil_line",
    {},
    {
      preset: "woven_odoshi_silk", size: 2048, repeat: [14, 4], normalStrength: 3.8, normalScale: 1.3,
      primaryRgb: [0.62, 0.66, 0.71], secondaryRgb: [0.24, 0.27, 0.31], accentRgb: [0.82, 0.22, 0.16],
      baseRoughness: 0.36, baseMetalness: 0.90, seed: 1406,
    },
  );

  const duraluminProp = makeTslMicroMaterial(
    "polished_duralumin_variable_pitch_blade",
    { clearcoat: 0.6, clearcoatRoughness: 0.10 },
    {
      preset: "guilloche_brass", size: 2048, repeat: [4, 8], normalStrength: 2.2, normalScale: 0.75,
      primaryRgb: [0.84, 0.87, 0.91], secondaryRgb: [0.52, 0.56, 0.62], accentRgb: [0.96, 0.76, 0.22],
      baseRoughness: 0.16, baseMetalness: 0.98, seed: 1407,
    },
  );

  const standFrame = makeTslMicroMaterial(
    "powdercoated_chromoly_test_stand",
    {},
    {
      preset: "pebbled_leather", size: 1536, repeat: [8, 8], normalStrength: 2.4, normalScale: 0.85,
      primaryRgb: [0.14, 0.18, 0.22], secondaryRgb: [0.06, 0.08, 0.10], baseRoughness: 0.48, baseMetalness: 0.35, seed: 1408,
    },
  );

  const ceramicPlug = new THREE.MeshPhysicalNodeMaterial({
    name: "alumina_spark_plug_insulator", clearcoat: 0.88, clearcoatRoughness: 0.08,
  });
  ceramicPlug.colorNode = vec3(0.95, 0.93, 0.89);
  ceramicPlug.roughnessNode = float(0.16);
  ceramicPlug.metalnessNode = float(0.02);

  return { crankcaseAlum, castIronCyl, chromePushrod, heatExhaust, knurledBrass, braidedHose, duraluminProp, standFrame, ceramicPlug };
}

function buildTestStand(centerY) {
  const stand = [
    G.box(1.76, 0.072, 1.48, [0, 0.056, -0.18]),
    G.box(1.52, 0.06, 0.14, [0, 0.105, 0.44]),
    G.box(1.52, 0.06, 0.14, [0, 0.105, -0.80]),
    G.ringBand(0.56, 0.075, 0.055, 64, [0, centerY, -0.46], [Math.PI * 0.5, 0, 0]),
  ];
  for (const s of [-1, 1]) {
    stand.push(
      G.tube([[s * 0.68, 0.09, 0.38], [s * 0.58, 0.82, -0.10], [s * 0.50, centerY - 0.16, -0.46]], 28, 0.042, 14, false),
      G.tube([[s * 0.68, 0.09, -0.76], [s * 0.56, 0.88, -0.62], [s * 0.46, centerY + 0.18, -0.46]], 28, 0.042, 14, false),
      G.tube([[s * 0.68, 0.09, 0.38], [s * 0.68, 0.09, -0.76]], 12, 0.044, 12, false),
      G.cyl(0.09, 0.11, 0.10, 24, [s * 0.68, 0.05, 0.38]),
      G.cyl(0.09, 0.11, 0.10, 24, [s * 0.68, 0.05, -0.76]),
    );
  }
  return G.weld(stand);
}

function buildRadialEngineParts(centerY, mats) {
  const alum = [
    G.cyl(0.42, 0.44, 0.42, 18, [0, centerY, 0], [Math.PI * 0.5, 0, 0]),
    G.lathe([[0.01, 0.204], [0.40, 0.204], [0.34, 0.36], [0.24, 0.52], [0.18, 0.64], [0.01, 0.64]], 64, [0, centerY, 0], [Math.PI * 0.5, 0, 0]),
    G.cyl(0.46, 0.46, 0.045, 36, [0, centerY, -0.22], [Math.PI * 0.5, 0, 0]),
    G.ringBand(0.28, 0.045, 0.036, 48, [0, centerY, 0.39], [Math.PI * 0.5, 0, 0]),
    G.involuteGear(32, 0.24, 0.042, 0.08, 6).translate(0, centerY, 0.25),
  ];
  const iron = [], chrome = [G.cyl(0.072, 0.072, 1.05, 32, [0, centerY, 0.35], [Math.PI * 0.5, 0, 0])], exhaust = [], brass = [], hoses = [], plugs = [];

  exhaust.push(G.xform(new THREE.TorusGeometry(0.68, 0.062, 24, 96), [0, centerY, -0.38]));
  for (let w = 0; w < 18; w += 1) {
    const wa = (w / 18) * Math.PI * 2;
    exhaust.push(G.ringBand(0.072, 0.016, 0.016, 22, [Math.cos(wa) * 0.68, centerY + Math.sin(wa) * 0.68, -0.38], [0, 0, wa]));
  }
  for (const s of [-1, 1]) {
    exhaust.push(G.tube([[s * 0.56, centerY - 0.38, -0.38], [s * 0.68, centerY - 0.68, -0.52], [s * 0.74, centerY - 0.88, -0.74]], 24, 0.056, 16, false));
  }

  const singleCylinderBase = [];
  singleCylinderBase.push(
    G.cyl(0.125, 0.140, 0.44, 32, [0, 0.64, 0]),
    G.box(0.25, 0.13, 0.24, [0, 0.88, 0]),
    G.box(0.095, 0.10, 0.13, [-0.075, 0.97, 0.02], [0, 0, 0.18]),
    G.box(0.095, 0.10, 0.13, [0.075, 0.97, 0.02], [0, 0, -0.18]),
  );
  for (let f = 0; f < 22; f += 1) {
    const fy = 0.45 + f * 0.0195;
    const fr = 0.175 + (f > 14 ? 0.024 : Math.sin((f / 22) * Math.PI) * 0.015);
    singleCylinderBase.push(G.cyl(fr, fr, 0.0065, 36, [0, fy, 0]));
  }
  const cylTemplate = G.weld(singleCylinderBase);

  for (let c = 0; c < 9; c += 1) {
    const ang = (c / 9) * Math.PI * 2;
    const rotM = new THREE.Matrix4().makeRotationZ(ang);
    const transM = new THREE.Matrix4().makeTranslation(0, centerY, 0);
    const m = new THREE.Matrix4().multiplyMatrices(transM, rotM);

    const cylInst = cylTemplate.clone().applyMatrix4(m);
    iron.push(cylInst);

    const rockerCap = G.weld([
      G.box(0.088, 0.036, 0.12, [-0.08, 1.025, 0.02], [0, 0, 0.18]),
      G.box(0.088, 0.036, 0.12, [0.08, 1.025, 0.02], [0, 0, -0.18]),
      G.cyl(0.145, 0.155, 0.035, 24, [0, 0.425, 0]),
    ]).applyMatrix4(m);
    alum.push(rockerCap);

    const rods = G.weld([
      G.tube([[-0.065, 0.34, 0.18], [-0.078, 0.66, 0.13], [-0.082, 0.95, 0.06]], 16, 0.012, 10, false),
      G.tube([[0.065, 0.34, 0.18], [0.078, 0.66, 0.13], [0.082, 0.95, 0.06]], 16, 0.012, 10, false),
    ]).applyMatrix4(m);
    chrome.push(rods);

    const run = G.tube([[0.06, 0.88, -0.10], [0.12, 0.82, -0.28], [0.04, 0.68, -0.38]], 22, 0.034, 14, false).applyMatrix4(m);
    const intake = G.tube([[-0.06, 0.86, -0.09], [-0.08, 0.62, -0.16], [-0.04, 0.40, -0.14]], 20, 0.028, 12, false).applyMatrix4(m);
    exhaust.push(run);
    alum.push(intake);

    const fittings = G.weld([
      G.cyl(0.022, 0.022, 0.045, 6, [-0.065, 0.37, 0.18]),
      G.cyl(0.022, 0.022, 0.045, 6, [0.065, 0.37, 0.18]),
      G.cyl(0.018, 0.018, 0.042, 6, [0, 0.90, 0.13], [Math.PI * 0.5, 0, 0]),
      G.cyl(0.026, 0.026, 0.14, 18, [0, centerY * 0 + 0.32, 0.42], [Math.PI * 0.5, 0, 0]),
    ]).applyMatrix4(m);
    brass.push(fittings);

    const plugIns = G.cyl(0.013, 0.015, 0.055, 14, [0, 0.90, 0.16], [Math.PI * 0.5, 0, 0]).applyMatrix4(m);
    plugs.push(plugIns);

    const wire = G.tube([[0, 0.30, 0.35], [0.04, 0.58, 0.25], [0, 0.90, 0.18]], 20, 0.0085, 8, false).applyMatrix4(m);
    hoses.push(wire);
  }
  cylTemplate.dispose();

  const propParts = [
    G.lathe([[0.005, 0.96], [0.085, 0.84], [0.165, 0.66], [0.185, 0.52], [0.01, 0.52]], 56, [0, centerY, 0], [Math.PI * 0.5, 0, 0]),
  ];
  for (let b = 0; b < 3; b += 1) {
    const ba = (b / 3) * Math.PI * 2 + 0.34;
    const blade = G.sculptGeometry(new THREE.BoxGeometry(0.18, 1.08, 0.026, 12, 36, 3), (x, y, z) => {
      const t = Math.max(0, Math.min(1, (y + 0.54) / 1.08));
      const chord = Math.sin(Math.pow(t, 0.62) * Math.PI * 0.94) * 1.15 + 0.24;
      const twist = (1 - t) * 0.56 + 0.16;
      const sx = x * chord;
      const sz = z * (1.4 - t * 0.72) + Math.exp(-Math.pow(x * 9, 2)) * 0.008;
      const rx = sx * Math.cos(twist) - sz * Math.sin(twist);
      const rz = sx * Math.sin(twist) + sz * Math.cos(twist);
      return [rx, y + 0.70, rz];
    });
    const bm = new THREE.Matrix4().multiplyMatrices(new THREE.Matrix4().makeTranslation(0, centerY, 0.60), new THREE.Matrix4().makeRotationZ(ba));
    propParts.push(blade.applyMatrix4(bm));
    brass.push(G.cyl(0.068, 0.076, 0.11, 24, [0, 0.18, 0]).applyMatrix4(bm));
  }

  const boltGeo = new THREE.CylinderGeometry(0.014, 0.014, 0.026, 6);
  boltGeo.rotateX(Math.PI * 0.5);
  const bolts = new THREE.InstancedMesh(boltGeo, mats.knurledBrass, 54);
  bolts.name = "crankcase_perimeter_hex_bolts";
  const m4 = new THREE.Matrix4(), q = new THREE.Quaternion(), pos = new THREE.Vector3(), sc = new THREE.Vector3(1, 1, 1);
  for (let i = 0; i < 54; i += 1) {
    const ring = i < 27 ? 0 : 1;
    const a = ((i % 27) / 27) * Math.PI * 2;
    const r = ring === 0 ? 0.39 : 0.26;
    const z = ring === 0 ? 0.21 : 0.39;
    pos.set(Math.cos(a) * r, centerY + Math.sin(a) * r, z);
    q.setFromEuler(new THREE.Euler(0, 0, a));
    m4.compose(pos, q, sc);
    bolts.setMatrixAt(i, m4);
  }
  bolts.instanceMatrix.needsUpdate = true;

  return {
    alum: G.weld(alum), iron: G.weld(iron), chrome: G.weld(chrome),
    exhaust: G.weld(exhaust), brass: G.weld(brass), hoses: G.weld(hoses),
    plugs: G.weld(plugs), prop: G.weld(propParts), bolts,
  };
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "radial_9_aviation_engine_cutaway";
  const mats = createAeroMaterials();
  const centerY = 1.48;
  const root = new THREE.Group();
  root.name = "radial_engine_master_root";

  const standGeo = buildTestStand(centerY);
  const eng = buildRadialEngineParts(centerY, mats);

  root.add(
    new THREE.Mesh(standGeo, mats.standFrame),
    new THREE.Mesh(eng.alum, mats.crankcaseAlum),
    new THREE.Mesh(eng.iron, mats.castIronCyl),
    new THREE.Mesh(eng.chrome, mats.chromePushrod),
    new THREE.Mesh(eng.exhaust, mats.heatExhaust),
    new THREE.Mesh(eng.brass, mats.knurledBrass),
    new THREE.Mesh(eng.hoses, mats.braidedHose),
    new THREE.Mesh(eng.plugs, mats.ceramicPlug),
    new THREE.Mesh(eng.prop, mats.duraluminProp),
    eng.bolts,
  );
  scene.add(root);

  const key = new THREE.DirectionalLight(0xfff4e4, 3.3);
  key.position.set(4.6, 6.2, 5.4);
  const fill = new THREE.DirectionalLight(0x9ac0ff, 1.35);
  fill.position.set(-4.8, 3.0, 2.2);
  const rim = new THREE.DirectionalLight(0xffb26b, 1.8);
  rim.position.set(0.5, 3.5, -4.5);
  scene.add(new THREE.AmbientLight(0x2b3342, 0.95), key, fill, rim);
  return scene;
}

export default createScene;
