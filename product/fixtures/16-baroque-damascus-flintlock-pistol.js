import * as THREE from "three/webgpu";
import { float, vec3 } from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit, tileFbm2D } from "./detail/geom_kit";
import { makeTslMicroMaterial } from "./detail/tsl_kit";

const G = makeGeomKit(THREE, mergeGeometries);

function createFlintlockMaterials() {
  const damascusBarrel = makeTslMicroMaterial(
    "twist_damascus_octagonal_barrel_steel",
    { clearcoat: 0.36, clearcoatRoughness: 0.14 },
    {
      preset: "damascus_steel", size: 2048, repeat: [12, 4], normalStrength: 4.0, normalScale: 1.32,
      primaryRgb: [0.68, 0.72, 0.78], secondaryRgb: [0.22, 0.25, 0.30], accentRgb: [0.90, 0.93, 0.97],
      baseRoughness: 0.20, baseMetalness: 0.97, seed: 1701,
    },
  );

  const engravedLock = makeTslMicroMaterial(
    "acid_etched_acanthus_lockplate_steel",
    { clearcoat: 0.28, clearcoatRoughness: 0.18 },
    {
      preset: "baroque_acanthus", size: 2048, repeat: [6, 6], normalStrength: 4.4, normalScale: 1.42,
      primaryRgb: [0.76, 0.79, 0.84], secondaryRgb: [0.18, 0.20, 0.24], accentRgb: [0.94, 0.96, 0.99],
      baseRoughness: 0.24, baseMetalness: 0.96, seed: 1702,
    },
  );

  const checkeredWalnut = makeTslMicroMaterial(
    "hand_checkered_caucasian_burl_walnut",
    { clearcoat: 0.58, clearcoatRoughness: 0.18 },
    {
      preset: "walnut_checkering", size: 2048, repeat: [9, 5], normalStrength: 4.2, normalScale: 1.38,
      primaryRgb: [0.42, 0.20, 0.09], secondaryRgb: [0.16, 0.07, 0.03],
      baseRoughness: 0.34, baseMetalness: 0.02, seed: 1703,
    },
  );

  const smoothWalnut = makeTslMicroMaterial(
    "french_polished_burl_walnut_foreend",
    { clearcoat: 0.76, clearcoatRoughness: 0.12 },
    {
      preset: "juniper_bark", size: 1536, repeat: [3, 6], normalStrength: 1.8, normalScale: 0.55,
      primaryRgb: [0.46, 0.22, 0.10], secondaryRgb: [0.19, 0.08, 0.03],
      baseRoughness: 0.24, baseMetalness: 0.02, seed: 1704,
    },
  );

  const chasedGold = makeTslMicroMaterial(
    "ormolu_repousse_baroque_gilded_mounts",
    { clearcoat: 0.35, clearcoatRoughness: 0.15 },
    {
      preset: "baroque_acanthus", size: 2048, repeat: [5, 5], normalStrength: 3.8, normalScale: 1.28,
      primaryRgb: [0.94, 0.74, 0.25], secondaryRgb: [0.52, 0.36, 0.09], accentRgb: [1.0, 0.90, 0.56],
      baseRoughness: 0.20, baseMetalness: 0.97, seed: 1705,
    },
  );

  const velvetCradle = makeTslMicroMaterial(
    "crimson_museum_velvet_cradle_lining",
    { sheen: 0.92, sheenRoughness: 0.45, sheenColor: new THREE.Color(0xff7888) },
    {
      preset: "woven_odoshi_silk", size: 1536, repeat: [12, 12], normalStrength: 3.0, normalScale: 1.0,
      primaryRgb: [0.48, 0.06, 0.10], secondaryRgb: [0.20, 0.02, 0.04], accentRgb: [0.64, 0.10, 0.16],
      baseRoughness: 0.72, baseMetalness: 0.02, seed: 1706,
    },
  );

  const honeyAgateFlint = new THREE.MeshPhysicalNodeMaterial({
    name: "knapped_honey_chalcedony_flint", transmission: 0.68, ior: 1.54, thickness: 0.07,
    attenuationColor: new THREE.Color(0xd9822b), attenuationDistance: 0.14, clearcoat: 0.5, clearcoatRoughness: 0.22,
  });
  honeyAgateFlint.colorNode = vec3(0.86, 0.56, 0.20);
  honeyAgateFlint.roughnessNode = float(0.22);
  honeyAgateFlint.metalnessNode = float(0.0);

  return { damascusBarrel, engravedLock, checkeredWalnut, smoothWalnut, chasedGold, velvetCradle, honeyAgateFlint };
}

function buildMuseumStand() {
  const wood = G.weld([
    G.box(2.56, 0.082, 0.86, [0.08, 0.065, 0]),
    G.box(2.38, 0.048, 0.68, [0.08, 0.126, 0]),
    ...[-0.64, 0.74].map((sx) =>
      G.extrudePoly([[-0.09, 0], [0.09, 0], [0.065, 0.44], [0.11, 0.51], [0.045, 0.51], [0, 0.43], [-0.045, 0.51], [-0.11, 0.51], [-0.065, 0.44]], [], 0.16, 0.01, 5)
        .rotateY(Math.PI * 0.5)
        .translate(sx, 0.146, 0),
    ),
  ]);
  const velvet = G.weld([
    G.box(2.22, 0.024, 0.52, [0.08, 0.158, 0]),
    ...[-0.64, 0.74].map((sx) => G.ringBand(0.095, 0.145, 0.022, 32, [sx, 0.64, 0], [0, 0, Math.PI * 0.5])),
  ]);
  const plaques = G.weld([
    G.box(0.46, 0.056, 0.022, [0.08, 0.072, 0.438], [-0.22, 0, 0]),
    ...[-1.14, 1.30].flatMap((sx) => [-0.34, 0.34].map((sz) => G.cyl(0.045, 0.055, 0.032, 18, [sx, 0.016, sz]))),
  ]);
  return { wood, velvet, plaques };
}

function buildSculptedPistolStock() {
  const spinePts = [
    [-1.12, 0.32, 0],
    [-0.96, 0.52, 0],
    [-0.74, 0.74, 0],
    [-0.46, 0.80, 0],
    [-0.08, 0.80, 0],
    [0.42, 0.80, 0],
    [0.98, 0.81, 0],
  ];
  const curve = new THREE.CatmullRomCurve3(spinePts.map((p) => new THREE.Vector3(p[0], p[1], p[2])));
  const segs = 96, rSegs = 36;
  const frames = curve.computeFrenetFrames(segs, false);
  const posGrip = new Float32Array((segs + 1) * (rSegs + 1) * 3);
  const uvGrip = new Float32Array((segs + 1) * (rSegs + 1) * 2);
  const idxGrip = [], idxFore = [];
  let vi = 0, ui = 0;

  for (let i = 0; i <= segs; i += 1) {
    const t = i / segs;
    const c = curve.getPointAt(t);
    const N = frames.normals[i], B = frames.binormals[i];
    const rx = t < 0.32 ? 0.115 - t * 0.08 : t < 0.55 ? 0.092 : 0.072 * (1 - (t - 0.55) * 0.62);
    const rz = t < 0.32 ? 0.092 - t * 0.04 : t < 0.55 ? 0.080 : 0.062 * (1 - (t - 0.55) * 0.55);
    for (let j = 0; j <= rSegs; j += 1) {
      const u = j / rSegs, ang = u * Math.PI * 2;
      const ca = Math.cos(ang), sa = Math.sin(ang);
      let yOff = ca * rx, zOff = sa * rz;
      if (t > 0.42 && yOff > 0.01) yOff *= 0.35;
      const lockFlat = t > 0.28 && t < 0.56 && Math.abs(sa) > 0.72 ? 0.86 : 1.0;
      zOff *= lockFlat;
      const pommelSwell = t < 0.08 ? 1 + (0.08 - t) * 3.2 : 1.0;
      const micro = (tileFbm2D(u, t * 3, 10, 2, 33) - 0.5) * 0.0025;
      posGrip[vi] = c.x + (N.x * yOff + B.x * zOff) * pommelSwell;
      posGrip[vi + 1] = c.y + (N.y * yOff + B.y * zOff) * pommelSwell + micro;
      posGrip[vi + 2] = c.z + (N.z * yOff + B.z * zOff) * pommelSwell;
      vi += 3;
      uvGrip[ui] = t * 3.0; uvGrip[ui + 1] = u * 2.0;
      ui += 2;
    }
  }
  const stride = rSegs + 1;
  for (let i = 0; i < segs; i += 1) {
    const isGrip = i < 34;
    const target = isGrip ? idxGrip : idxFore;
    for (let j = 0; j < rSegs; j += 1) {
      const a = i * stride + j, b = (i + 1) * stride + j, c = (i + 1) * stride + j + 1, d = i * stride + j + 1;
      target.push(a, d, b, b, d, c);
    }
  }

  const mkPart = (indices) => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(posGrip.slice(), 3));
    g.setAttribute("uv", new THREE.BufferAttribute(uvGrip.slice(), 2));
    g.setIndex(indices);
    g.computeVertexNormals();
    return g;
  };
  return { gripGeo: mkPart(idxGrip), foreGeo: mkPart(idxFore) };
}

function buildBarrelLockAndMounts() {
  const by = 0.865;
  const barrelParts = [
    G.cyl(0.068, 0.076, 0.64, 8, [-0.14, by, 0], [0, 0, -Math.PI * 0.5]),
    G.lathe([
      [0.036, 0.175], [0.068, 0.175], [0.074, 0.21], [0.062, 0.25], [0.066, 0.28],
      [0.056, 0.34], [0.048, 0.92], [0.052, 1.32], [0.062, 1.39], [0.060, 1.42],
      [0.036, 1.42], [0.036, 0.175],
    ], 64, [0, by, 0], [0, 0, -Math.PI * 0.5]),
    G.box(0.09, 0.045, 0.055, [-0.50, by - 0.015, 0], [0, 0, -0.25]),
  ];

  const lockZ = 0.0845;
  const lockParts = [
    G.extrudePoly([
      [-0.50, -0.04], [-0.36, -0.055], [-0.08, -0.052], [0.05, -0.02],
      [-0.04, 0.045], [-0.36, 0.052], [-0.52, 0.01],
    ], [], 0.018, 0.004, 6).translate(0, 0.80, lockZ),
    G.tube([
      [-0.30, 0.80, lockZ + 0.018],
      [-0.35, 0.88, lockZ + 0.022],
      [-0.27, 0.95, lockZ + 0.022],
      [-0.23, 0.99, lockZ + 0.020],
    ], 32, 0.016, 12, false),
    G.box(0.075, 0.018, 0.036, [-0.21, 0.985, lockZ + 0.022], [0, 0, -0.18]),
    G.box(0.072, 0.016, 0.034, [-0.21, 1.031, lockZ + 0.022], [0, 0, -0.18]),
    G.cyl(0.011, 0.011, 0.088, 16, [-0.204, 1.008, lockZ + 0.022], [0, 0, -0.18]),
    G.box(0.085, 0.028, 0.048, [-0.11, 0.845, lockZ + 0.024]),
    G.extrudePoly([[0, 0], [0.024, 0.02], [0.034, 0.13], [0.005, 0.15], [-0.018, 0.09]], [], 0.034, 0.003, 5).translate(-0.08, 0.855, lockZ + 0.022),
    G.tube([
      [-0.08, 0.78, lockZ + 0.018],
      [0.03, 0.765, lockZ + 0.018],
      [-0.04, 0.81, lockZ + 0.018],
    ], 24, 0.0085, 8, false),
    G.tube([
      [-0.42, 0.74, 0],
      [-0.43, 0.68, 0],
      [-0.40, 0.64, 0],
    ], 18, 0.009, 10, false),
  ];

  const flint = G.xform(new THREE.BoxGeometry(0.058, 0.015, 0.028, 4, 2, 4), [-0.188, 1.008, lockZ + 0.022], [0, 0, -0.18]);

  const goldMounts = [
    G.lathe([[0.0, -0.01], [0.118, -0.01], [0.124, 0.035], [0.108, 0.075], [0.066, 0.11], [0.026, 0.135], [0.036, 0.152], [0.004, 0.175]], 40, [-1.09, 0.358, 0], [0, 0, 2.467]),
    G.tube([
      [-0.58, 0.73, 0],
      [-0.48, 0.61, 0],
      [-0.34, 0.61, 0],
      [-0.25, 0.74, 0],
    ], 32, 0.014, 12, false),
    G.extrudePoly([
      [-0.48, -0.028], [-0.22, -0.036], [-0.06, -0.012], [-0.22, 0.036], [-0.48, 0.028],
    ], [], 0.012, 0.003, 5).translate(0, 0.80, -0.075),
    ...[0.15, 0.52, 0.88].map((rx) => G.ringBand(0.038, 0.055, 0.012, 28, [rx, 0.758, 0], [0, 0, Math.PI * 0.5])),
    G.cyl(0.020, 0.016, 0.09, 20, [1.26, 0.723, 0], [0, 0, Math.PI * 0.5]),
    G.box(0.018, 0.024, 0.012, [1.34, by + 0.064, 0]),
    G.box(0.022, 0.020, 0.034, [-0.44, by + 0.076, 0]),
    ...[-0.14, 0.18, 0.56].map((bx) => G.ringBand(0.073, 0.022, 0.010, 32, [bx, by, 0], [0, 0, Math.PI * 0.5])),
    G.tube([[-0.96, 0.52, 0.068], [-0.82, 0.67, 0.070], [-0.66, 0.76, 0.056]], 24, 0.006, 8, false),
    G.tube([[-0.96, 0.52, -0.068], [-0.82, 0.67, -0.070], [-0.66, 0.76, -0.056]], 24, 0.006, 8, false),
  ];

  const ramrod = G.cyl(0.013, 0.011, 1.26, 18, [0.62, 0.723, 0], [0, 0, Math.PI * 0.5]);

  return {
    barrel: G.weld(barrelParts),
    lock: G.weld(lockParts),
    flint,
    gold: G.weld(goldMounts),
    ramrod,
  };
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "baroque_damascus_flintlock_duelling_pistol";
  const mats = createFlintlockMaterials();
  const root = new THREE.Group();
  root.name = "flintlock_pistol_master_root";

  const stand = buildMuseumStand();
  const stock = buildSculptedPistolStock();
  const parts = buildBarrelLockAndMounts();

  root.add(
    new THREE.Mesh(stand.wood, mats.smoothWalnut),
    new THREE.Mesh(stand.velvet, mats.velvetCradle),
    new THREE.Mesh(G.weld([stand.plaques, parts.gold]), mats.chasedGold),
    new THREE.Mesh(stock.gripGeo, mats.checkeredWalnut),
    new THREE.Mesh(stock.foreGeo, mats.smoothWalnut),
    new THREE.Mesh(parts.ramrod, mats.smoothWalnut),
    new THREE.Mesh(parts.barrel, mats.damascusBarrel),
    new THREE.Mesh(parts.lock, mats.engravedLock),
    new THREE.Mesh(parts.flint, mats.honeyAgateFlint),
  );
  scene.add(root);

  const key = new THREE.DirectionalLight(0xfff4e0, 3.3);
  key.position.set(3.8, 5.6, 4.8);
  const fill = new THREE.DirectionalLight(0xa6c8ff, 1.3);
  fill.position.set(-4.2, 2.8, 2.5);
  const rim = new THREE.DirectionalLight(0xffbe73, 1.9);
  rim.position.set(0.5, 3.4, -4.0);
  scene.add(new THREE.AmbientLight(0x2a3140, 0.95), key, fill, rim);
  return scene;
}

export default createScene;
