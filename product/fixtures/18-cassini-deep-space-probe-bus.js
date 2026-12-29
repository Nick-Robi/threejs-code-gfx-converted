import * as THREE from "three/webgpu";
import { float, vec3 } from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit, tileFbm2D } from "./detail/geom_kit";
import { makeTslMicroMaterial } from "./detail/tsl_kit";

const G = makeGeomKit(THREE, mergeGeometries);

function createProbeMaterials() {
  const goldKapton = makeTslMicroMaterial(
    "crinkled_gold_kapton_mli_blanket",
    { clearcoat: 0.48, clearcoatRoughness: 0.14 },
    {
      preset: "kapton_foil", size: 2048, repeat: [6, 6], normalStrength: 4.4, normalScale: 1.42,
      primaryRgb: [0.98, 0.72, 0.14], secondaryRgb: [0.64, 0.38, 0.04],
      baseRoughness: 0.18, baseMetalness: 0.99, seed: 1901,
    },
  );

  const silverMli = makeTslMicroMaterial(
    "aluminized_mylar_thermal_foil",
    { clearcoat: 0.42, clearcoatRoughness: 0.16 },
    {
      preset: "kapton_foil", size: 1536, repeat: [7, 7], normalStrength: 3.8, normalScale: 1.25,
      primaryRgb: [0.88, 0.91, 0.95], secondaryRgb: [0.58, 0.62, 0.68],
      baseRoughness: 0.20, baseMetalness: 0.98, seed: 1902,
    },
  );

  const dishWhite = makeTslMicroMaterial(
    "beta_cloth_honeycomb_parabolic_dish",
    {},
    {
      preset: "ballistic_ripstop", size: 2048, repeat: [10, 10], normalStrength: 3.0, normalScale: 1.0,
      primaryRgb: [0.92, 0.91, 0.88], secondaryRgb: [0.72, 0.71, 0.68],
      baseRoughness: 0.46, baseMetalness: 0.04, seed: 1903,
    },
  );

  const solarArray = makeTslMicroMaterial(
    "triple_junction_gaas_solar_cells",
    { clearcoat: 0.86, clearcoatRoughness: 0.06, iridescence: 0.35, iridescenceIOR: 1.42 },
    {
      preset: "solar_microgrid", size: 2048, repeat: [4, 6], normalStrength: 3.4, normalScale: 1.15,
      primaryRgb: [0.06, 0.13, 0.34], secondaryRgb: [0.03, 0.07, 0.18], accentRgb: [0.88, 0.78, 0.44],
      baseRoughness: 0.14, baseMetalness: 0.55, seed: 1904,
    },
  );

  const titaniumTruss = makeTslMicroMaterial(
    "ti6al4v_aerospace_structural_truss",
    {},
    {
      preset: "cnc_billet_metal", size: 1536, repeat: [8, 8], normalStrength: 2.6, normalScale: 0.9,
      primaryRgb: [0.56, 0.60, 0.66], secondaryRgb: [0.34, 0.37, 0.42],
      baseRoughness: 0.28, baseMetalness: 0.94, seed: 1905,
    },
  );

  const rtgGraphite = makeTslMicroMaterial(
    "poco_graphite_rtg_radiator_fins",
    {},
    {
      preset: "chiselled_limestone", size: 1536, repeat: [8, 8], normalStrength: 3.0, normalScale: 1.0,
      primaryRgb: [0.15, 0.16, 0.18], secondaryRgb: [0.07, 0.08, 0.09],
      baseRoughness: 0.64, baseMetalness: 0.26, seed: 1906,
    },
  );

  const niobiumBell = makeTslMicroMaterial(
    "columbium_silicide_main_engine_nozzle",
    { iridescence: 0.88, iridescenceIOR: 1.40 },
    {
      preset: "guilloche_brass", size: 1536, repeat: [5, 5], normalStrength: 2.8, normalScale: 0.95,
      primaryRgb: [0.36, 0.38, 0.46], secondaryRgb: [0.18, 0.20, 0.28], accentRgb: [0.58, 0.48, 0.36],
      baseRoughness: 0.26, baseMetalness: 0.96, seed: 1907,
    },
  );

  const sapphireLens = new THREE.MeshPhysicalNodeMaterial({
    name: "ar_coated_cassegrain_sapphire_optic", transmission: 0.82, ior: 1.76, thickness: 0.08,
    attenuationColor: new THREE.Color(0x4fc3ff), attenuationDistance: 0.28, clearcoat: 1.0, clearcoatRoughness: 0.02,
  });
  sapphireLens.colorNode = vec3(0.55, 0.85, 1.0);
  sapphireLens.roughnessNode = float(0.03);
  sapphireLens.metalnessNode = float(0.05);
  sapphireLens.emissiveNode = vec3(0.06, 0.22, 0.38);

  return { goldKapton, silverMli, dishWhite, solarArray, titaniumTruss, rtgGraphite, niobiumBell, sapphireLens };
}

function buildAdapterAndPropulsion() {
  const truss = [
    G.ringBand(0.76, 0.08, 0.06, 64, [0, 0.04, 0]),
    G.ringBand(0.56, 0.06, 0.05, 64, [0, 0.56, 0]),
  ];
  for (let i = 0; i < 12; i += 1) {
    const a0 = (i / 12) * Math.PI * 2, a1 = ((i + 0.5) / 12) * Math.PI * 2, a2 = ((i + 1) / 12) * Math.PI * 2;
    truss.push(
      G.tube([[Math.cos(a0) * 0.736, 0.036, Math.sin(a0) * 0.736], [Math.cos(a1) * 0.556, 0.564, Math.sin(a1) * 0.556]], 8, 0.018, 10, false),
      G.tube([[Math.cos(a2) * 0.744, 0.044, Math.sin(a2) * 0.744], [Math.cos(a1) * 0.564, 0.556, Math.sin(a1) * 0.564]], 8, 0.018, 10, false),
    );
  }
  const bells = [
    G.lathe([[0.09, 0.62], [0.13, 0.54], [0.22, 0.34], [0.28, 0.16], [0.265, 0.16], [0.20, 0.34], [0.11, 0.54], [0.08, 0.62]], 56),
    G.lathe([[0.05, 0.62], [0.08, 0.56], [0.14, 0.42], [0.17, 0.30], [0.158, 0.30], [0.125, 0.42], [0.045, 0.62]], 44, [0.26, 0, 0.12]),
  ];
  for (let q = 0; q < 4; q += 1) {
    const qa = (q / 4) * Math.PI * 2 + Math.PI * 0.25;
    const rx = Math.cos(qa) * 0.625, rz = Math.sin(qa) * 0.625;
    truss.push(G.box(0.14, 0.09, 0.11, [Math.cos(qa) * 0.610, 1.38, Math.sin(qa) * 0.610], [0, -qa, 0]));
    for (const dir of [[1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1]]) {
      bells.push(G.cyl(0.008, 0.024, 0.055, 14, [rx + dir[0] * 0.065, 1.38 + dir[1] * 0.06, rz + dir[2] * 0.065], [dir[2] * 1.57, 0, -dir[0] * 1.57]));
    }
  }
  return { truss: G.weld(truss), bells: G.weld(bells) };
}

function buildCrinkledKaptonBusAndPayloads() {
  const goldBus = [
    G.sculptGeometry(new THREE.CylinderGeometry(0.58, 0.62, 0.86, 72, 36), (x, y, z) => {
      const ang = Math.atan2(z, x);
      const u3d = ang / (Math.PI * 2) + 0.5;
      const v3d = (y + 0.43) / 0.86;
      const deca = 1 + Math.cos(ang * 12) * 0.018;
      const crinkle = (tileFbm2D(u3d, v3d, 12, 4, 501) - 0.5) * 0.042;
      const radScale = deca + crinkle;
      return [x * radScale, y + 1.015, z * radScale];
    }),
    G.sculptGeometry(new THREE.CylinderGeometry(0.46, 0.56, 0.44, 60, 24), (x, y, z) => {
      const u3d = Math.atan2(z, x) / (Math.PI * 2) + 0.5;
      const v3d = (y + 0.22) / 0.44;
      const crinkle = 1 + (tileFbm2D(u3d, v3d, 10, 3, 502) - 0.5) * 0.038;
      return [x * crinkle, y + 1.64, z * crinkle];
    }),
    G.sculptGeometry(new THREE.SphereGeometry(0.24, 36, 28), (x, y, z) => {
      const u3d = Math.atan2(z, x) / (Math.PI * 2) + 0.5;
      const v3d = (y + 0.24) / 0.48;
      const crinkle = 1 + (tileFbm2D(u3d, v3d, 10, 3, 503) - 0.5) * 0.034;
      return [x * crinkle - 0.24, y * crinkle + 0.72, z * crinkle - 0.14];
    }),
  ];

  const silverParts = [
    G.box(0.44, 0.42, 0.34, [0.52, 1.48, 0.34], [0, -0.52, 0]),
    G.cyl(0.14, 0.15, 0.36, 36, [0.64, 1.54, 0.44], [Math.PI * 0.5, 0, -0.52]),
    G.cyl(0.085, 0.095, 0.28, 28, [0.46, 1.38, 0.52], [Math.PI * 0.5, 0, -0.52]),
  ];
  const optics = [
    G.cyl(0.125, 0.125, 0.028, 36, [0.732, 1.54, 0.598], [Math.PI * 0.5, 0, -0.52]),
    G.cyl(0.074, 0.074, 0.026, 28, [0.532, 1.38, 0.644], [Math.PI * 0.5, 0, -0.52]),
  ];

  const rtgs = [], trussExtra = [];
  for (const ang of [2.35, -1.85]) {
    const dirX = Math.cos(ang), dirZ = Math.sin(ang);
    trussExtra.push(
      G.tube([[dirX * 0.52, 0.94, dirZ * 0.52], [dirX * 1.12, 0.80, dirZ * 1.12]], 12, 0.022, 10, false),
      G.tube([[dirX * 0.52, 0.78, dirZ * 0.52], [dirX * 1.12, 0.80, dirZ * 1.12]], 12, 0.020, 10, false),
    );
    const rtgLocal = [G.cyl(0.095, 0.095, 0.58, 28)];
    for (let f = 0; f < 12; f += 1) {
      const fa = (f / 12) * Math.PI * 2;
      rtgLocal.push(G.box(0.009, 0.54, 0.075, [Math.cos(fa) * 0.125, 0, Math.sin(fa) * 0.125], [0, -fa, 0]));
    }
    const rtgWelded = G.weld(rtgLocal);
    const m = new THREE.Matrix4().compose(
      new THREE.Vector3(dirX * 1.12, 0.80, dirZ * 1.12),
      new THREE.Quaternion().setFromEuler(new THREE.Euler(0.45 * dirZ, -ang, -0.45 * dirX)),
      new THREE.Vector3(1, 1, 1),
    );
    rtgs.push(rtgWelded.applyMatrix4(m));
  }

  const boomLen = 1.62, bays = 14;
  const corners = [[0, 0.055], [-0.048, -0.032], [0.048, -0.032]];
  for (const [cy, cz] of corners) {
    trussExtra.push(G.tube([[-0.54, 1.58 + cy, cz], [-0.54 - boomLen, 1.72 + cy, cz]], 16, 0.010, 8, false));
  }
  for (let b = 0; b <= bays; b += 1) {
    const t0 = b / bays, t1 = Math.min(1, (b + 1) / bays);
    const x0 = -0.54 - t0 * boomLen, y0 = 1.58 + t0 * 0.14;
    const x1 = -0.54 - t1 * boomLen, y1 = 1.58 + t1 * 0.14;
    for (let e = 0; e < 3; e += 1) {
      const [ay, az] = corners[e], [by, bz] = corners[(e + 1) % 3];
      const lerp = (p, q, f) => p + (q - p) * f;
      trussExtra.push(G.tube([
        [x0, y0 + lerp(ay, by, 0.09), lerp(az, bz, 0.09)],
        [x0, y0 + lerp(ay, by, 0.91), lerp(az, bz, 0.91)],
      ], 4, 0.007, 6, false));
      if (b < bays) {
        trussExtra.push(G.tube([
          [lerp(x0, x1, 0.10), lerp(y0 + ay, y1 + by, 0.10), lerp(az, bz, 0.10)],
          [lerp(x0, x1, 0.90), lerp(y0 + ay, y1 + by, 0.90), lerp(az, bz, 0.90)],
        ], 4, 0.006, 6, false));
      }
    }
  }
  goldBus.push(G.box(0.14, 0.14, 0.14, [-0.54 - boomLen - 0.06, 1.72, 0]));

  const wingFrames = [], wingCells = [];
  for (let panel = 0; panel < 3; panel += 1) {
    const px = 0.88 + panel * 0.48;
    wingFrames.push(G.box(0.45, 0.018, 0.66, [px, 1.16, -0.24]));
    wingCells.push(G.box(0.42, 0.016, 0.62, [px, 1.174, -0.24]));
  }
  trussExtra.push(
    G.tube([[0.54, 1.16, -0.24], [2.10, 1.16, -0.24]], 16, 0.018, 10, false),
    ...wingFrames,
  );

  const dishY = 1.88;
  const dishProf = [];
  for (let i = 0; i <= 24; i += 1) {
    const r = 0.02 + (i / 24) * 1.12;
    dishProf.push([r, dishY + r * r * 0.28 - 0.024]);
  }
  for (let i = 24; i >= 0; i -= 1) {
    const r = 0.02 + (i / 24) * 1.12;
    dishProf.push([r, dishY + r * r * 0.28]);
  }
  dishProf.push([0.02, dishY + 0.02 * 0.02 * 0.28 - 0.024]);
  const dishParts = [
    G.lathe(dishProf, 96),
    G.ringBand(1.135, 0.038, 0.028, 96, [0, dishY + 1.135 * 1.135 * 0.28 - 0.01, 0]),
    G.lathe([[0.01, dishY - 0.028], [0.16, dishY - 0.028], [0.12, dishY + 0.24], [0.07, dishY + 0.34], [0.09, dishY + 0.36], [0.01, dishY + 0.36]], 40),
    G.cyl(0.16, 0.19, 0.045, 36, [0, dishY + 0.66, 0]),
    G.lathe([[0.004, dishY + 1.14], [0.024, dishY + 0.92], [0.06, dishY + 0.672], [0.01, dishY + 0.672]], 28),
  ];
  for (let r = 0; r < 18; r += 1) {
    const ra = (r / 18) * Math.PI * 2;
    const ribPts = [];
    for (let s = 1; s <= 8; s += 1) {
      const rr = (s / 8) * 1.10;
      ribPts.push([Math.cos(ra) * rr, dishY + rr * rr * 0.28 - 0.032, Math.sin(ra) * rr]);
    }
    trussExtra.push(G.tube(ribPts, 16, 0.011, 8, false));
  }
  for (let st = 0; st < 3; st += 1) {
    const sa = (st / 3) * Math.PI * 2 + 0.4;
    trussExtra.push(G.tube([
      [Math.cos(sa) * 0.88, dishY + 0.88 * 0.88 * 0.28, Math.sin(sa) * 0.88],
      [Math.cos(sa) * 0.14, dishY + 0.66, Math.sin(sa) * 0.14],
    ], 14, 0.016, 10, false));
  }

  return {
    goldBus: G.weld(goldBus),
    silver: G.weld(silverParts),
    optics: G.weld(optics),
    rtgs: G.weld(rtgs),
    trussExtra: G.weld(trussExtra),
    wingCells: G.weld(wingCells),
    dish: G.weld(dishParts),
  };
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "cassini_deep_space_probe_bus";
  const mats = createProbeMaterials();
  const root = new THREE.Group();
  root.name = "deep_space_probe_master_root";

  const base = buildAdapterAndPropulsion();
  const bus = buildCrinkledKaptonBusAndPayloads();

  root.add(
    new THREE.Mesh(G.weld([base.truss, bus.trussExtra]), mats.titaniumTruss),
    new THREE.Mesh(base.bells, mats.niobiumBell),
    new THREE.Mesh(bus.goldBus, mats.goldKapton),
    new THREE.Mesh(bus.silver, mats.silverMli),
    new THREE.Mesh(bus.optics, mats.sapphireLens),
    new THREE.Mesh(bus.rtgs, mats.rtgGraphite),
    new THREE.Mesh(bus.wingCells, mats.solarArray),
    new THREE.Mesh(bus.dish, mats.dishWhite),
  );
  scene.add(root);

  const key = new THREE.DirectionalLight(0xfff7ea, 3.5);
  key.position.set(5.2, 6.4, 5.0);
  const fill = new THREE.DirectionalLight(0x7fb4ff, 1.2);
  fill.position.set(-5.0, 2.6, 2.2);
  const rim = new THREE.DirectionalLight(0xffcb78, 1.8);
  rim.position.set(0.4, 4.0, -4.8);
  scene.add(new THREE.AmbientLight(0x232a3a, 0.85), key, fill, rim);
  return scene;
}

export default createScene;
