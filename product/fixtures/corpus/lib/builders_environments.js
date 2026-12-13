import * as THREE from "three";
import { createNoise2D } from "simplex-noise";
import {
  V3,
  addPart,
  addStudioLights,
  addVertexColorGradient,
  buildInstancedCopies,
  cylGeo,
  displacedRockGeo,
  heightfieldSlabGeo,
  makeRng,
  mergeSolid,
  tubeGeo,
} from "./geom_kit.js";

function buildTerrainOrCliff(root, mats, cfg) {
  const noise2 = createNoise2D(makeRng(cfg.seed ?? 11));
  const isCliff = cfg.archetype === "cliff";
  const isBeach = cfg.archetype === "beach";
  const hFn = (x, z) => {
    const n1 = noise2(x * 0.7, z * 0.7);
    const n2 = noise2(x * 1.8 + 4.1, z * 1.8 - 2.3) * 0.35;
    if (isBeach) {
      const shore = Math.max(0, (z + 0.4) * 0.45);
      return 0.1 + shore * shore * 0.8 + (n1 * 0.08 + n2 * 0.04);
    }
    if (isCliff) {
      const wall = z < -0.1 ? 1.15 + Math.tanh((-z - 0.1) * 3.0) * 0.45 : 0.12;
      return Math.max(0.05, wall + n1 * 0.24 + n2 * 0.12);
    }
    const r = Math.hypot(x, z);
    const peak = Math.max(0, 1.35 - r * 0.72);
    return Math.max(0.05, peak + n1 * 0.32 + n2 * 0.14);
  };
  const slab = heightfieldSlabGeo(2.8, 2.8, 28, 28, hFn, 0.26);
  if (cfg.vertexColors) addVertexColorGradient(slab, "#463d33", "#c8bba0");
  addPart(root, slab, mats.primary, `${cfg.archetype}_terrain`);

  if (isBeach) {
    addPart(root, new THREE.BoxGeometry(2.76, 0.16, 1.15), mats.glass, "shallow_surf_water", [0, 0.14, -0.78]);
    const rocks = [
      displacedRockGeo(0.32, 2, (cfg.seed ?? 11) + 1, 1.2, 0.75, 0.9).translate(-0.75, 0.32, -0.15),
      displacedRockGeo(0.24, 2, (cfg.seed ?? 11) + 2, 1.0, 0.8, 1.1).translate(0.68, 0.28, -0.35),
    ];
    addPart(root, mergeSolid(rocks), mats.secondary, "coastal_boulders");
  }
}

function buildBasaltSeaStack(root, mats, cfg) {
  const rng = makeRng(cfg.seed ?? 77);
  const cols = [cylGeo(0.74, 0.86, 0.16, 18, [0, 0.08, 0])];
  for (let i = 0; i < 24; i += 1) {
    const a = (i / 24) * Math.PI * 2 + rng() * 0.22;
    const rad = i < 6 ? 0.06 + rng() * 0.2 : 0.24 + rng() * 0.46;
    const h = i < 6 ? 1.48 + rng() * 0.48 : 0.45 + rng() * 0.78;
    cols.push(cylGeo(0.14 + rng() * 0.05, 0.16 + rng() * 0.05, h, 6, [Math.cos(a) * rad, h * 0.5 + 0.03 + i * 0.002, Math.sin(a) * rad], [0, a + i * 0.37, 0]));
  }
  addPart(root, mergeSolid(cols), mats.secondary, "basalt_hex_columns");
  addPart(root, displacedRockGeo(0.58, 3, (cfg.seed ?? 77) + 5, 1.05, 0.62, 0.95).translate(0, 1.42, 0), mats.primary, "mossy_stack_crown");
}

function buildStoneArch(root, mats, cfg) {
  const curve = new THREE.CatmullRomCurve3([
    V3(-1.2, 0, 0),
    V3(-1.05, 0.95, 0.08),
    V3(0, 1.48, 0),
    V3(1.05, 0.95, -0.08),
    V3(1.2, 0, 0),
  ]);
  const span = new THREE.TubeGeometry(curve, 32, 0.28, 12, false);
  const pos = span.getAttribute("position");
  for (let i = 0; i < pos.count; i += 1) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    const z = pos.getZ(i);
    const jag = 1.0 + 0.14 * Math.sin(x * 4.5 + y * 5.0) * Math.cos(z * 6.0);
    pos.setXYZ(i, x, Math.max(0, y * jag), z * 1.15);
  }
  span.computeVertexNormals();
  const baseRocks = [
    span,
    displacedRockGeo(0.54, 2, (cfg.seed ?? 23) + 1, 1.3, 0.72, 1.1).translate(-1.22, 0.26, 0),
    displacedRockGeo(0.56, 2, (cfg.seed ?? 23) + 2, 1.25, 0.76, 1.05).translate(1.22, 0.28, 0),
  ];
  addPart(root, mergeSolid(baseRocks), mats.primary, "natural_stone_arch");
}

function buildBoulderCluster(root, mats, cfg) {
  const s = cfg.seed ?? 31;
  const plinth = cylGeo(1.18, 1.28, 0.12, 22, [0, 0.06, 0]);
  const main = displacedRockGeo(0.75, 3, s, 1.28, 0.85, 1.05, cfg.terrace ?? 0).translate(0, 0.56, 0);
  const sub1 = displacedRockGeo(0.46, 2, s + 3, 1.15, 0.78, 0.95).translate(-0.76, 0.34, 0.32);
  const sub2 = displacedRockGeo(0.4, 2, s + 7, 1.1, 0.92, 1.2).translate(0.72, 0.32, -0.26);
  addPart(root, mergeSolid([plinth, main, sub1, sub2]), mats.primary, "granite_boulder_cluster");
  const pebbles = Array.from({ length: 10 }, (_, i) => {
    const a = (i / 10) * Math.PI * 2;
    return { pos: [Math.cos(a) * 0.96, 0.12, Math.sin(a) * 0.88], rot: [i * 0.5, i * 1.1, 0], scale: [0.12 + (i % 3) * 0.04, 0.08, 0.1] };
  });
  root.add(buildInstancedCopies(new THREE.DodecahedronGeometry(1, 0), mats.secondary, pebbles, null, "scattered_pebbles"));
}

function buildIslandOrVolcano(root, mats, cfg) {
  const isVolcano = cfg.archetype === "volcano";
  const ring = [];
  for (let i = 0; i <= 10; i += 1) {
    const t = i / 10;
    const r = isVolcano ? 1.45 * (1 - t * 0.72) : 1.45 * Math.cos(t * Math.PI * 0.45);
    const y = isVolcano ? (t < 0.86 ? t * 1.45 : 1.24 - (t - 0.86) * 1.4) : Math.sin(t * Math.PI * 0.5) * 0.92;
    ring.push([Math.max(0.02, r), Math.max(0, y)]);
  }
  const body = new THREE.LatheGeometry(ring.map(([r, y]) => new THREE.Vector2(r, y)), 32);
  const pos = body.getAttribute("position");
  for (let i = 0; i < pos.count; i += 1) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    const z = pos.getZ(i);
    const n = 1 + 0.11 * Math.sin(x * 3.8 + z * 3.1) * Math.cos(y * 4.2);
    pos.setXYZ(i, x * n, y, z * n);
  }
  body.computeVertexNormals();
  addPart(root, body, mats.primary, isVolcano ? "volcanic_cone" : "coastal_island_mass");
  if (isVolcano) {
    addPart(root, cylGeo(0.48, 0.44, 0.14, 18), mats.glow, "caldera_lava_pool", [0, 1.06, 0]);
  } else {
    addPart(root, cylGeo(1.65, 1.65, 0.08, 32), mats.glass, "island_lagoon_ring", [0, 0.04, 0]);
  }
}

export function buildEnvironmentScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "environment_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "rock"}_root`;
  const arch = cfg.archetype || "rock";
  if (arch === "terrain" || arch === "cliff" || arch === "beach") buildTerrainOrCliff(root, mats, cfg);
  else if (arch === "seastack") buildBasaltSeaStack(root, mats, cfg);
  else if (arch === "arch") buildStoneArch(root, mats, cfg);
  else if (arch === "volcano" || arch === "island") buildIslandOrVolcano(root, mats, cfg);
  else buildBoulderCluster(root, mats, cfg);
  scene.add(root);
  return addStudioLights(scene);
}
