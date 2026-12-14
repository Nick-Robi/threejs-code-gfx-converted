import * as THREE from "three";
import {
  V3,
  addPart,
  addStudioLights,
  buildInstancedCopies,
  cylGeo,
  latheGeo,
  makeRng,
  mergeSolid,
  tubeGeo,
} from "./geom_kit.js";
import { makeLeafCutoutMaps } from "./webgl_materials.js";

function growEzBranches(rng, origin, dir, length, radius, depth, woodGeos, leafTips) {
  const mid = origin.clone().addScaledVector(dir, length * 0.52).add(V3((rng() - 0.5) * length * 0.26, 0, (rng() - 0.5) * length * 0.26));
  const tip = origin.clone().addScaledVector(dir, length).add(V3((rng() - 0.5) * length * 0.35, 0, (rng() - 0.5) * length * 0.35));
  woodGeos.push(tubeGeo([origin, mid, tip], Math.max(6, 10 - depth * 2), radius, Math.max(5, 8 - depth)));
  if (depth <= 0) {
    leafTips.push(tip);
    return;
  }
  const kids = depth === 2 ? 4 : 3;
  for (let i = 0; i < kids; i += 1) {
    const yaw = (i / kids) * Math.PI * 2 + rng() * 0.7;
    const spread = 0.42 + rng() * 0.36;
    const nextDir = V3(dir.x + Math.cos(yaw) * spread, Math.max(0.25, dir.y * 0.78 + 0.15), dir.z + Math.sin(yaw) * spread).normalize();
    const startPt = (i === 0 ? mid : tip).clone().addScaledVector(nextDir, -0.008 * i);
    growEzBranches(rng, startPt, nextDir, length * (0.64 + rng() * 0.14), radius * 0.62, depth - 1, woodGeos, leafTips);
  }
}

function buildRecursiveTree(root, mats, cfg) {
  const rng = makeRng(cfg.seed ?? 42);
  const woodGeos = [];
  const leafTips = [];
  growEzBranches(rng, V3(0, 0, 0), V3(0.04, 1, -0.03).normalize(), cfg.trunkLen ?? 1.05, cfg.trunkRad ?? 0.13, cfg.depth ?? 2, woodGeos, leafTips);
  addPart(root, mergeSolid(woodGeos), mats.secondary, "ez_tree_trunk_branches");
  const canopyTransforms = leafTips.map((p) => ({
    pos: [p.x, p.y, p.z],
    rot: [rng() * 0.8, rng() * 6.28, rng() * 0.8],
    scale: [0.85 + rng() * 0.45, 0.72 + rng() * 0.35, 0.85 + rng() * 0.45],
  }));
  const colors = leafTips.map((_, i) => new THREE.Color().setHSL(cfg.leafHue ?? 0.28, 0.52, 0.32 + (i % 5) * 0.04).getStyle());
  const clusterGeo = new THREE.IcosahedronGeometry(cfg.canopyRad ?? 0.3, 1);
  root.add(buildInstancedCopies(clusterGeo, mats.primary, canopyTransforms, cfg.useColors ? colors : null, "ez_tree_canopy"));
}

function buildPalmTree(root, mats, cfg) {
  const curve = new THREE.CatmullRomCurve3([V3(0, 0, 0), V3(0.18, 0.75, 0.08), V3(0.28, 1.55, 0.14), V3(0.16, 2.25, 0.06)]);
  addPart(root, new THREE.TubeGeometry(curve, 22, 0.1, 10, false), mats.secondary, "palm_trunk");
  const crown = curve.getPointAt(1.0);
  const frondGeos = [];
  const frondCount = cfg.fronds ?? 9;
  for (let i = 0; i < frondCount; i += 1) {
    const a = (i / frondCount) * Math.PI * 2;
    const rootPt = crown.clone().add(V3(Math.cos(a) * 0.05, (i % 3) * 0.028 - 0.03, Math.sin(a) * 0.05));
    const pts = [
      rootPt,
      crown.clone().add(V3(Math.cos(a) * 0.45, 0.24 + (i % 2) * 0.03, Math.sin(a) * 0.45)),
      crown.clone().add(V3(Math.cos(a) * 0.92, 0.04, Math.sin(a) * 0.92)),
      crown.clone().add(V3(Math.cos(a) * 1.24, -0.34, Math.sin(a) * 1.24)),
    ];
    frondGeos.push(tubeGeo(pts, 14, 0.022, 6));
    const rib = new THREE.CatmullRomCurve3(pts);
    for (let k = 1; k <= 7; k += 1) {
      const p = rib.getPointAt(k / 8);
      for (const side of [-1, 1]) {
        const px = -Math.sin(a) * side;
        const pz = Math.cos(a) * side;
        frondGeos.push(tubeGeo([p, p.clone().add(V3(px * 0.22, -0.05, pz * 0.22))], 4, 0.016, 5));
      }
    }
  }
  addPart(root, mergeSolid(frondGeos), mats.primary, "palm_fronds");
  for (let c = 0; c < 3; c += 1) {
    const a = (c / 3) * Math.PI * 2;
    addPart(root, new THREE.SphereGeometry(0.075, 10, 8), mats.accent, `coconut_${c}`, [crown.x + Math.cos(a) * 0.12, crown.y - 0.1, crown.z + Math.sin(a) * 0.12]);
  }
}

function buildFernOrGrass(root, mats, cfg) {
  addPart(root, cylGeo(0.42, 0.52, 0.14, 18), mats.secondary, "soil_mound", [0, 0.07, 0]);
  if (cfg.alphaCutout) {
    const { map, alphaMap } = makeLeafCutoutMaps(cfg.baseHex || "#24592a", cfg.tipHex || "#84cc4a");
    const leafMat = new THREE.MeshStandardMaterial({
      name: "fern_cutout_mat",
      map,
      alphaMap,
      alphaTest: 0.5,
      side: THREE.DoubleSide,
      roughness: 0.56,
    });
    const blade = new THREE.PlaneGeometry(0.24, 0.58, 2, 5).translate(0, 0.29, 0);
    const rng = makeRng(cfg.seed ?? 99);
    const trs = Array.from({ length: 24 }, (_, i) => {
      const a = (i / 24) * Math.PI * 2 + rng() * 0.2;
      const r = 0.06 + rng() * 0.28;
      return { pos: [Math.cos(a) * r, 0.12, Math.sin(a) * r], rot: [0.35 + rng() * 0.45, a, 0], scale: [0.8 + rng() * 0.4, 0.8 + rng() * 0.5, 1] };
    });
    root.add(buildInstancedCopies(blade, leafMat, trs, null, "fern_cutout_blades"));
    return;
  }
  const blades = [];
  for (let i = 0; i < 14; i += 1) {
    const a = (i / 14) * Math.PI * 2;
    const h = 0.62 + (i % 3) * 0.16;
    blades.push(tubeGeo([V3(Math.cos(a) * 0.08, 0.12, Math.sin(a) * 0.08), V3(Math.cos(a) * 0.28, h * 0.65, Math.sin(a) * 0.28), V3(Math.cos(a) * 0.52, h * 0.85, Math.sin(a) * 0.52)], 12, 0.022, 6));
  }
  addPart(root, mergeSolid(blades), mats.primary, "grass_blades");
}

function buildFlowerOrLotus(root, mats) {
  addPart(root, tubeGeo([V3(0, 0, 0), V3(0.06, 0.42, 0.03), V3(0, 0.85, 0)], 14, 0.032, 8), mats.secondary, "flower_stem");
  addPart(root, new THREE.SphereGeometry(0.11, 14, 12).scale(1, 0.55, 1), mats.accent, "flower_pistil", [0, 0.88, 0]);
  const petals = [];
  for (let ring = 0; ring < 2; ring += 1) {
    const count = ring === 0 ? 8 : 10;
    for (let i = 0; i < count; i += 1) {
      const a = (i / count) * Math.PI * 2 + ring * 0.3;
      const g = new THREE.SphereGeometry(0.14, 10, 8).scale(0.55, 0.18, 1.45).rotateX(ring === 0 ? -0.35 : -0.1).translate(0, 0, 0.18).rotateY(a).translate(0, 0.88 - ring * 0.04, 0);
      petals.push(g);
    }
  }
  addPart(root, mergeSolid(petals), mats.primary, "flower_petals");
}

function buildCoralOrSucculent(root, mats, cfg) {
  if (cfg.archetype === "succulent") {
    addPart(root, latheGeo([[0.01, 0], [0.22, 0.02], [0.28, 0.28], [0.24, 0.3], [0.01, 0.26]], 20), mats.accent, "terracotta_pot");
    const arms = [
      cylGeo(0.1, 0.11, 0.92, 14, [0, 0.72, 0]),
      tubeGeo([V3(0.08, 0.58, 0), V3(0.28, 0.62, 0), V3(0.28, 0.98, 0)], 12, 0.072, 10),
      tubeGeo([V3(-0.08, 0.46, 0), V3(-0.26, 0.5, 0), V3(-0.26, 0.84, 0)], 12, 0.068, 10),
    ];
    addPart(root, mergeSolid(arms), mats.primary, "saguaro_body");
    return;
  }
  const parts = [];
  for (let i = 0; i < 8; i += 1) {
    const a = (i / 8) * Math.PI * 2;
    const h = 0.55 + (i % 3) * 0.18;
    parts.push(tubeGeo([V3(0, 0.06, 0), V3(Math.cos(a) * 0.18, h * 0.5, Math.sin(a) * 0.18), V3(Math.cos(a + 0.25) * 0.34, h, Math.sin(a + 0.25) * 0.34)], 12, 0.042, 8));
  }
  addPart(root, mergeSolid(parts), mats.primary, "staghorn_coral");
  addPart(root, cylGeo(0.32, 0.4, 0.14, 14), mats.secondary, "reef_rock_base", [0, 0.07, 0]);
}

function buildBambooOrMushroom(root, mats, cfg) {
  if (cfg.archetype === "bamboo") {
    const stalks = [];
    for (let s = 0; s < 5; s += 1) {
      const a = (s / 5) * Math.PI * 2;
      const r = s === 0 ? 0 : 0.18;
      const h = 1.45 + (s % 3) * 0.28;
      stalks.push(cylGeo(0.036, 0.044, h, 10, [Math.cos(a) * r, h * 0.5, Math.sin(a) * r]));
      for (let k = 1; k <= 4; k += 1) {
        stalks.push(new THREE.TorusGeometry(0.046, 0.01, 6, 12).rotateX(Math.PI * 0.5).translate(Math.cos(a) * r, (h * k) / 5, Math.sin(a) * r));
      }
    }
    addPart(root, mergeSolid(stalks), mats.primary, "bamboo_culms");
    return;
  }
  const caps = [];
  const stems = [];
  for (const [x, z, sc] of [[0, 0, 1.0], [0.34, 0.18, 0.65], [-0.28, 0.22, 0.52]]) {
    stems.push(latheGeo([[0.01, 0], [0.09, 0.02], [0.065, 0.32], [0.08, 0.52]], 14).scale(sc, sc, sc).translate(x, 0, z));
    caps.push(latheGeo([[0.01, 0.48], [0.3, 0.48], [0.28, 0.58], [0.16, 0.72], [0.01, 0.76]], 18).scale(sc, sc, sc).translate(x, 0, z));
  }
  addPart(root, mergeSolid(stems), mats.secondary, "mushroom_stems");
  addPart(root, mergeSolid(caps), mats.primary, "mushroom_caps");
}

export function buildPlantScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "plant_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "tree"}_root`;
  const arch = cfg.archetype || "tree";
  if (arch === "tree") buildRecursiveTree(root, mats, cfg);
  else if (arch === "palm") buildPalmTree(root, mats, cfg);
  else if (arch === "fern" || arch === "grass") buildFernOrGrass(root, mats, cfg);
  else if (arch === "flower") buildFlowerOrLotus(root, mats);
  else if (arch === "coral" || arch === "succulent") buildCoralOrSucculent(root, mats, cfg);
  else buildBambooOrMushroom(root, mats, cfg);
  scene.add(root);
  return addStudioLights(scene);
}
