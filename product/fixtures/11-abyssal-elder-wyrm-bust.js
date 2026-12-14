import * as THREE from "three/webgpu";
import {
  abs, clamp, cos, float, mix, mx_fractal_noise_float, mx_worley_noise_float,
  normalLocal, positionLocal, positionWorld, sin, smoothstep, vec3,
} from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit, tileFbm2D } from "./detail/geom_kit";
import { makeTslMicroMaterial } from "./detail/tsl_kit";

const G = makeGeomKit(THREE, mergeGeometries);

function createWyrmMaterials() {
  const scaleArmor = makeTslMicroMaterial(
    "abyssal_wyrm_keeled_dermal_scales",
    { clearcoat: 0.62, clearcoatRoughness: 0.22, iridescence: 0.46, iridescenceIOR: 1.38 },
    {
      preset: "reptile_scales", size: 1536, repeat: [2, 2], normalStrength: 1.4, normalScale: 0.50,
      primaryRgb: [0.10, 0.16, 0.20], secondaryRgb: [0.03, 0.05, 0.07], accentRgb: [0.24, 0.42, 0.38],
      baseRoughness: 0.30, baseMetalness: 0.24, seed: 1201,
    },
  );

  const scaleSpikes = makeTslMicroMaterial(
    "abyssal_wyrm_spine_scales",
    { clearcoat: 0.62, clearcoatRoughness: 0.22, iridescence: 0.46, iridescenceIOR: 1.38 },
    {
      preset: "reptile_scales", size: 1536, repeat: [2, 2], normalStrength: 1.2, normalScale: 0.45,
      primaryRgb: [0.10, 0.16, 0.20], secondaryRgb: [0.03, 0.05, 0.07], accentRgb: [0.24, 0.42, 0.38],
      baseRoughness: 0.30, baseMetalness: 0.24, seed: 1201,
    },
  );

  const gularSkin = makeTslMicroMaterial(
    "bioluminescent_gular_throat_hide",
    { clearcoat: 0.78, clearcoatRoughness: 0.16 },
    {
      preset: "pebbled_leather", size: 1536, repeat: [3, 3], normalStrength: 2.0, normalScale: 0.68,
      primaryRgb: [0.18, 0.12, 0.16], secondaryRgb: [0.06, 0.18, 0.22], baseRoughness: 0.28, baseMetalness: 0.08, seed: 1202,
    },
  );
  const pulse = smoothstep(0.68, 0.93, float(1.0).sub(abs(sin(positionWorld.y.mul(14.0).add(mx_fractal_noise_float(positionWorld.mul(4.5), 3, 2.0, 0.5).mul(3.4))))));
  gularSkin.emissiveNode = vec3(0.06, 0.85, 0.96).mul(pulse.mul(2.6));

  const keratinHorn = makeTslMicroMaterial(
    "annulated_ancient_keratin_horn",
    {},
    {
      preset: "juniper_bark", size: 1536, repeat: [2, 4], normalStrength: 2.4, normalScale: 0.78,
      primaryRgb: [0.28, 0.22, 0.16], secondaryRgb: [0.08, 0.06, 0.05], baseRoughness: 0.46, baseMetalness: 0.04, seed: 1203,
    },
  );

  const ivoryFang = makeTslMicroMaterial(
    "striated_dentin_wyrm_fang",
    { clearcoat: 0.84, clearcoatRoughness: 0.10 },
    {
      preset: "juniper_bark", size: 1536, repeat: [4, 2], normalStrength: 1.8, normalScale: 0.6,
      primaryRgb: [0.92, 0.87, 0.74], secondaryRgb: [0.54, 0.42, 0.26], baseRoughness: 0.18, baseMetalness: 0.02, seed: 1204,
    },
  );

  const wetGums = makeTslMicroMaterial(
    "mucosa_crimson_palate",
    { clearcoat: 0.96, clearcoatRoughness: 0.05 },
    {
      preset: "pebbled_leather", size: 1536, repeat: [6, 6], normalStrength: 2.2, normalScale: 0.75,
      primaryRgb: [0.42, 0.07, 0.11], secondaryRgb: [0.18, 0.02, 0.05], baseRoughness: 0.14, baseMetalness: 0.02, seed: 1205,
    },
  );

  const finMembrane = makeTslMicroMaterial(
    "translucent_abyssal_fin_webbing",
    { transmission: 0.46, ior: 1.44, thickness: 0.08, attenuationColor: new THREE.Color(0x16808a), attenuationDistance: 0.22 },
    {
      preset: "damascus_steel", size: 1536, repeat: [5, 5], normalStrength: 2.6, normalScale: 0.9,
      primaryRgb: [0.12, 0.36, 0.42], secondaryRgb: [0.05, 0.14, 0.20], accentRgb: [0.26, 0.82, 0.88],
      baseRoughness: 0.24, baseMetalness: 0.05, seed: 1206,
    },
  );

  const amberEye = new THREE.MeshPhysicalNodeMaterial({
    name: "molten_amber_slit_cornea", transmission: 0.64, ior: 1.54, thickness: 0.10,
    clearcoat: 1.0, clearcoatRoughness: 0.02,
  });
  const slit = smoothstep(0.022, 0.055, abs(positionLocal.x));
  amberEye.colorNode = mix(vec3(0.02, 0.01, 0.01), vec3(1.0, 0.56, 0.06), slit);
  amberEye.roughnessNode = float(0.03);
  amberEye.metalnessNode = float(0.0);
  amberEye.emissiveNode = vec3(1.0, 0.44, 0.04).mul(slit.mul(2.1));

  const basaltBase = makeTslMicroMaterial(
    "volcanic_obsidian_geode_plinth",
    { clearcoat: 0.36, clearcoatRoughness: 0.24 },
    {
      preset: "volcanic_basalt", size: 1536, repeat: [4, 4], normalStrength: 3.0, normalScale: 1.0,
      primaryRgb: [0.11, 0.12, 0.15], secondaryRgb: [0.04, 0.05, 0.07], baseRoughness: 0.62, baseMetalness: 0.12, seed: 1207,
    },
  );

  const crystalShard = new THREE.MeshPhysicalNodeMaterial({
    name: "abyssal_aquamarine_geode_crystal", transmission: 0.76, ior: 1.58, thickness: 0.22,
    attenuationColor: new THREE.Color(0x10b8d4), attenuationDistance: 0.32, clearcoat: 0.95, clearcoatRoughness: 0.05,
  });
  const facets = clamp(mx_worley_noise_float(positionLocal.mul(10.0)), 0.0, 1.0);
  crystalShard.colorNode = mix(vec3(0.14, 0.82, 0.94), vec3(0.05, 0.32, 0.56), facets);
  crystalShard.roughnessNode = float(0.08);
  crystalShard.metalnessNode = float(0.04);
  crystalShard.emissiveNode = vec3(0.04, 0.42, 0.54).mul(float(1.0).sub(facets).mul(1.4));
  crystalShard.positionNode = positionLocal.mul(float(1.0).add(sin(positionLocal.y.mul(18.0)).mul(0.014)));

  return { scaleArmor, scaleSpikes, gularSkin, keratinHorn, ivoryFang, wetGums, finMembrane, amberEye, basaltBase, crystalShard };
}

function buildSculptedNeckAndSkull() {
  const neck = G.sculptGeometry(new THREE.CylinderGeometry(0.38, 0.64, 1.48, 64, 48, false), (x, y, z, u, v) => {
    const t = (y + 0.74) / 1.48;
    const topPinch = t > 0.88 ? 1 - ((t - 0.88) / 0.12) * 0.32 : 1;
    const bendZ = Math.sin(t * Math.PI * 0.85) * 0.26 - t * 0.12;
    const muscles = Math.sin(u * Math.PI * 12) * 0.022 * (1 - t * 0.35);
    const spine = Math.exp(-Math.pow(x * 4.5, 2)) * (z < 0 ? 0.08 : -0.02) * topPinch;
    const disp = (tileFbm2D(u * 2, v * 2, 10, 3, 77) - 0.5) * 0.032 * topPinch;
    const scaleX = (0.88 + (1 - t) * 0.18) * topPinch;
    const xBlend = Math.max(-1, Math.min(1, x * 8));
    return [x * scaleX + xBlend * muscles * topPinch, y + 0.94, z * (1.06 - t * 0.12) * topPinch + bendZ + spine + disp];
  });

  const throat = G.sculptGeometry(new THREE.CylinderGeometry(0.26, 0.46, 1.38, 56, 56, false, -0.85, 1.7), (x, y, z, u, v) => {
    const t = (y + 0.69) / 1.38;
    const pleats = Math.sin(u * Math.PI * 26) * 0.016 + Math.sin(t * 36) * 0.011;
    const bendZ = Math.sin(t * Math.PI * 0.85) * 0.28 - t * 0.10 + 0.13;
    return [x * 0.76, y + 0.92, z + bendZ + pleats + (v - 0.5) * 0.01];
  });

  const cranium = G.sculptGeometry(new THREE.SphereGeometry(0.52, 72, 54), (x, y, z, u, v) => {
    const fwd = Math.max(0, z);
    const poleFade = Math.min(1, Math.hypot(x, z) / 0.22);
    const snoutTaper = 1 - Math.min(0.62, fwd * 0.74);
    const brow = Math.exp(-Math.pow((y - 0.18) * 5.2, 2)) * Math.exp(-Math.pow((Math.abs(x) - 0.24) * 5.0, 2)) * 0.12;
    const nasalBridge = Math.exp(-Math.pow(x * 7.0, 2)) * (y > 0 ? 0.075 : 0) * (0.5 + fwd);
    const rugosity = (tileFbm2D(u * 3, v * 3, 12, 4, 91) - 0.5) * 0.034 * poleFade;
    const sx = x * snoutTaper * (y < -0.05 ? 0.82 : 1.04) + Math.max(-1, Math.min(1, x * 10)) * brow;
    const sy = y * (z > 0.1 ? 0.64 : 0.84) + nasalBridge + brow * 0.65 + (z > 0 ? -z * 0.10 : 0);
    const sz = (z > 0 ? z * 1.78 : z * 1.12) + rugosity;
    return [sx, sy + 1.82, sz + 0.22];
  });

  const mandible = G.sculptGeometry(new THREE.SphereGeometry(0.42, 32, 24), (x, y, z, u, v) => {
    const fwd = Math.max(0, z);
    const poleFade = Math.min(1, Math.hypot(x, z) / 0.14);
    const taper = 1 - Math.min(0.64, fwd * 0.82);
    const chinKeel = Math.exp(-Math.pow(x * 6.5, 2)) * (y < 0 ? -0.07 : 0) * poleFade;
    const rug = (tileFbm2D(u * 3, v * 3, 10, 3, 113) - 0.5) * 0.025 * poleFade;
    const px = x * taper * 0.82;
    const py = (y > 0 ? y * 0.16 : y * 0.44) + chinKeel;
    const pz = (z > 0 ? z * 1.82 : z * 0.85) + rug;
    const openAng = 0.34;
    const ry = py * Math.cos(openAng) - pz * Math.sin(openAng);
    const rz = py * Math.sin(openAng) + pz * Math.cos(openAng);
    return [px, ry + 1.56, rz + 0.20];
  });

  return { dorsalHide: G.weld([neck, cranium, mandible]), throat };
}

function buildDermalScaleInstancedMesh(mat) {
  const scaleGeo = G.sculptGeometry(new THREE.ConeGeometry(0.068, 0.15, 10, 4), (x, y, z) => [
    x * 1.18,
    y,
    z * 0.42 + (z > 0 ? Math.exp(-Math.pow(x * 18, 2)) * 0.022 : 0),
  ]);
  scaleGeo.rotateX(Math.PI * 0.62);

  const matrices = [];
  const m4 = new THREE.Matrix4(), q = new THREE.Quaternion(), eul = new THREE.Euler(), pos = new THREE.Vector3(), scl = new THREE.Vector3();

  for (let row = 0; row < 24; row += 1) {
    const t = row / 23;
    const y = 0.26 + t * 1.38;
    const bendZ = Math.sin(t * Math.PI * 0.85) * 0.26 - t * 0.12;
    const rx = (0.618 - t * 0.22) * (0.88 + (1 - t) * 0.16);
    const rz = (0.638 - t * 0.22) * (1.05 - t * 0.10);
    const cols = 18;
    for (let c = 0; c < cols; c += 1) {
      const a = Math.PI * 0.24 + (c / (cols - 1)) * Math.PI * 1.52 + (row & 1) * 0.08;
      if (row >= 18 && Math.sin(a) > 0.15) continue;
      pos.set(Math.cos(a) * rx, y, Math.sin(a) * rz + bendZ);
      eul.set(0.32 + (row % 3) * 0.04, -a + Math.PI * 0.5, 0.08 * Math.sin(c));
      const s = 0.78 + (1 - t) * 0.42;
      m4.compose(pos, q.setFromEuler(eul), scl.set(s, s, s));
      matrices.push(m4.clone());
    }
  }
  for (let crest = 0; crest < 16; crest += 1) {
    const t = crest / 15;
    const y = 0.34 + t * 1.72;
    const z = (t < 0.75 ? -0.58 + Math.sin(t * Math.PI) * 0.22 : -0.34 + (t - 0.75) * 1.2);
    pos.set(crest % 2 === 0 ? 0.006 : -0.006, y, z + (crest % 2 === 0 ? 0.008 : -0.008));
    eul.set(-0.65 - t * 0.4, Math.PI + (crest % 2 === 0 ? 0.03 : -0.03), 0);
    const s = 1.24 + Math.sin(t * Math.PI) * 0.52;
    m4.compose(pos, q.setFromEuler(eul), scl.set(s * 0.65, s * 1.45, s));
    matrices.push(m4.clone());
  }

  const inst = new THREE.InstancedMesh(scaleGeo, mat, matrices.length);
  inst.name = "wyrm_overlapping_dermal_scales";
  for (let i = 0; i < matrices.length; i += 1) inst.setMatrixAt(i, matrices[i]);
  inst.instanceMatrix.needsUpdate = true;
  return inst;
}

function buildHornsJawsFinsAndPlinth(mats) {
  const horns = [], fangs = [], gums = [], fins = [], eyes = [], crystals = [];

  for (const s of [-1, 1]) {
    const mainPts = [], subPts = [], cheekPts = [];
    for (let i = 0; i <= 28; i += 1) {
      const t = i / 28;
      mainPts.push([
        s * (0.24 + t * 0.52 + Math.sin(t * Math.PI) * 0.14),
        2.02 + t * 0.74 + Math.cos(t * 2.6) * 0.08,
        0.04 - t * 0.96,
      ]);
      subPts.push([s * (0.28 + t * 0.38), 1.84 + t * 0.30, 0.08 - t * 0.64]);
      cheekPts.push([s * (0.31 + t * 0.24), 1.66 - t * 0.08, 0.22 - t * 0.36]);
    }
    const hornCurve = new THREE.CatmullRomCurve3(mainPts.map((p) => new THREE.Vector3(p[0], p[1], p[2])));
    horns.push(G.sculptGeometry(new THREE.TubeGeometry(hornCurve, 56, 0.115, 22, false), (x, y, z, u) => {
      const taper = Math.max(0.08, 1 - u * 0.90) * (1 + Math.sin(u * Math.PI * 30) * 0.06);
      const cp = hornCurve.getPointAt(Math.max(0, Math.min(1, u)));
      return [cp.x + (x - cp.x) * taper, cp.y + (y - cp.y) * taper, cp.z + (z - cp.z) * taper];
    }));
    horns.push(G.tube(subPts, 32, 0.052, 16, false), G.tube(cheekPts, 24, 0.036, 14, false));

    eyes.push(G.xform(new THREE.SphereGeometry(0.078, 36, 28), [s * 0.245, 1.88, 0.48], [0, s * 0.42, 0]));

    const finSpines = [];
    for (let ray = 0; ray < 5; ray += 1) {
      const rt = ray / 4;
      const tip = [s * (0.58 + rt * 0.18), 1.98 - rt * 0.52, -0.18 - rt * 0.22];
      const root = [s * 0.28, 1.84 - rt * 0.34, 0.06 - rt * 0.08];
      horns.push(G.tube([root, [(root[0] + tip[0]) * 0.5, (root[1] + tip[1]) * 0.5 + 0.04, (root[2] + tip[2]) * 0.5], tip], 18, 0.014, 10, false));
      finSpines.push([root, tip]);
    }
    for (let w = 0; w < 4; w += 1) {
      const [rA, tA] = finSpines[w], [rB, tB] = finSpines[w + 1];
      const web = new THREE.BufferGeometry();
      const verts = new Float32Array([
        rA[0], rA[1], rA[2], tA[0], tA[1], tA[2], tB[0], tB[1], tB[2],
        rA[0], rA[1], rA[2], tB[0], tB[1], tB[2], rB[0], rB[1], rB[2],
      ]);
      const uvs = new Float32Array([0, 0, 1, 0, 1, 1, 0, 0, 1, 1, 0, 1]);
      web.setAttribute("position", new THREE.BufferAttribute(verts, 3));
      web.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
      web.computeVertexNormals();
      fins.push(web);
    }

    for (let f = 0; f < 9; f += 1) {
      const ft = f / 8;
      const zPos = 0.36 + ft * 0.52;
      const xUp = s * (0.21 - ft * 0.13);
      const lenUp = (f === 2 || f === 6 ? 0.12 : 0.074) * (1 - ft * 0.25);
      fangs.push(
        G.xform(new THREE.ConeGeometry(0.019, lenUp, 14), [xUp * 0.86, 1.72 - ft * 0.05 - lenUp * 0.35, zPos], [Math.PI - 0.18, 0, s * 0.08]),
        G.xform(new THREE.ConeGeometry(0.016, lenUp * 0.84, 14), [xUp * 0.64, 1.56 - ft * 0.15 + lenUp * 0.30, zPos - 0.04], [0.22, 0, s * -0.05]),
      );
      gums.push(
        G.xform(new THREE.SphereGeometry(0.024, 14, 12), [xUp * 0.85, 1.74 - ft * 0.05, zPos]),
        G.xform(new THREE.SphereGeometry(0.021, 14, 12), [xUp * 0.64, 1.54 - ft * 0.15, zPos - 0.04]),
      );
    }
  }
  horns.push(G.xform(new THREE.ConeGeometry(0.052, 0.22, 18), [0, 1.84, 1.00], [0.42, 0, 0]));
  gums.push(G.tube([[0, 1.56, 0.26], [0, 1.54, 0.50], [0, 1.51, 0.70], [0.015, 1.49, 0.84]], 28, 0.040, 14, false));

  const plinthParts = [
    G.cyl(0.96, 1.12, 0.24, 16, [0, 0.12, 0]),
    G.sculptGeometry(new THREE.CylinderGeometry(0.76, 0.94, 0.26, 48, 8), (x, y, z, u, v) => {
      const jag = (tileFbm2D(u * 2, v * 2, 10, 3, 55) - 0.5) * 0.12;
      return [x + jag * 0.5, y + 0.32, z + jag * 0.5];
    }),
  ];
  for (let c = 0; c < 14; c += 1) {
    const a = (c / 14) * Math.PI * 2;
    const rad = 0.52 + (c % 3) * 0.07;
    const h = 0.30 + (c % 4) * 0.11;
    crystals.push(G.cyl(0.012, 0.072 + (c % 2) * 0.02, h, 6, [Math.cos(a) * rad, 0.24 + h * 0.30, Math.sin(a) * rad], [Math.sin(a) * 0.30, a, -Math.cos(a) * 0.30]));
  }

  return {
    horns: G.weld(horns), fangs: G.weld(fangs), gums: G.weld(gums),
    fins: G.weld(fins), eyes: G.weld(eyes), plinth: G.weld(plinthParts), crystals: G.weld(crystals),
  };
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "abyssal_elder_wyrm_bust";
  const mats = createWyrmMaterials();
  const root = new THREE.Group();
  root.name = "elder_wyrm_master_root";

  const { dorsalHide, throat } = buildSculptedNeckAndSkull();
  const scales = buildDermalScaleInstancedMesh(mats.scaleSpikes);
  const parts = buildHornsJawsFinsAndPlinth(mats);
  const finMat = mats.finMembrane;
  finMat.side = THREE.DoubleSide;

  root.add(
    new THREE.Mesh(parts.plinth, mats.basaltBase),
    new THREE.Mesh(parts.crystals, mats.crystalShard),
    new THREE.Mesh(dorsalHide, mats.scaleArmor),
    new THREE.Mesh(throat, mats.gularSkin),
    scales,
    new THREE.Mesh(parts.horns, mats.keratinHorn),
    new THREE.Mesh(parts.gums, mats.wetGums),
    new THREE.Mesh(parts.fangs, mats.ivoryFang),
    new THREE.Mesh(parts.fins, finMat),
    new THREE.Mesh(parts.eyes, mats.amberEye),
  );
  scene.add(root);

  const key = new THREE.DirectionalLight(0xffe9cf, 3.1);
  key.position.set(4.2, 5.8, 4.6);
  const fill = new THREE.DirectionalLight(0x56c8e8, 1.4);
  fill.position.set(-4.5, 2.5, 2.0);
  const rim = new THREE.PointLight(0x20e0ff, 5.0, 12);
  rim.position.set(0, 2.2, -2.8);
  scene.add(new THREE.AmbientLight(0x212c38, 0.9), key, fill, rim);
  return scene;
}

export default createScene;
