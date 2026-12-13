import * as THREE from "three";
import { TeapotGeometry } from "three/examples/jsm/geometries/TeapotGeometry.js";
import { mergeVertices } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import {
  V3,
  addPart,
  addStudioLights,
  boxGeo,
  cylGeo,
  extrudePoly,
  latheGeo,
  mergeSolid,
  rboxGeo,
  tubeGeo,
} from "./geom_kit.js";

function buildRunicSword(root, mats) {
  const blade = extrudePoly([[-0.06, 0], [0.06, 0], [0.045, 1.15], [0, 1.45], [-0.045, 1.15]], 0.022, 0.008, 2).translate(0, 0.42, -0.011);
  addPart(root, blade, mats.primary, "runic_blade");
  addPart(root, boxGeo(0.016, 0.92, 0.036, [0, 0.96, 0]), mats.glow, "blade_rune_fuller");
  const guard = extrudePoly([[-0.34, -0.03], [0, 0.05], [0.34, -0.03], [0.28, -0.09], [0, -0.04], [-0.28, -0.09]], 0.048, 0.01, 2).translate(0, 0.42, -0.024);
  addPart(root, guard, mats.accent, "sword_crossguard");
  addPart(root, cylGeo(0.032, 0.038, 0.3, 14), mats.secondary, "leather_grip", [0, 0.24, 0]);
  addPart(root, latheGeo([[0.01, 0], [0.065, 0.03], [0.072, 0.07], [0.04, 0.11], [0.01, 0.12]], 18), mats.accent, "wheel_pommel", [0, 0.0, 0]);
}

function buildHeraldicShield(root, mats) {
  const raw = extrudePoly([[0, 0], [0.46, 0.34], [0.5, 0.98], [0, 1.12], [-0.5, 0.98], [-0.46, 0.34]], 0.045, 0.014, 2).translate(0, 0.04, -0.022);
  raw.deleteAttribute("normal");
  raw.deleteAttribute("uv");
  const plate = mergeVertices(raw, 1e-4);
  raw.dispose();
  plate.computeVertexNormals();
  const pos = plate.getAttribute("position");
  const uvs = new Float32Array(pos.count * 2);
  for (let i = 0; i < pos.count; i += 1) {
    uvs[i * 2] = (pos.getX(i) + 0.55) / 1.1;
    uvs[i * 2 + 1] = pos.getY(i) / 1.2;
  }
  plate.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  addPart(root, plate, mats.primary, "kite_shield_plate");
  addPart(root, new THREE.SphereGeometry(0.14, 18, 12).scale(1, 1, 0.52), mats.accent, "shield_boss", [0, 0.64, 0.04]);
  addPart(root, boxGeo(0.08, 0.88, 0.028, [0, 0.58, 0.04]), mats.accent, "shield_cross_v");
  addPart(root, boxGeo(0.76, 0.08, 0.028, [0, 0.64, 0.04]), mats.accent, "shield_cross_h");
}

function buildArcaneStaff(root, mats) {
  addPart(root, tubeGeo([V3(0, 0, 0), V3(0.04, 0.65, 0.02), V3(-0.04, 1.35, -0.02), V3(0, 1.82, 0)], 24, 0.034, 10), mats.secondary, "staff_shaft");
  addPart(root, cylGeo(0.052, 0.036, 0.14, 12), mats.accent, "staff_crystal_socket", [0, 1.85, 0]);
  const prongs = [];
  for (let i = 0; i < 4; i += 1) {
    const a = (i / 4) * Math.PI * 2;
    prongs.push(tubeGeo([
      V3(Math.cos(a) * 0.028, 1.78 + i * 0.004, Math.sin(a) * 0.028),
      V3(Math.cos(a) * 0.18, 1.98, Math.sin(a) * 0.18),
      V3(Math.cos(a) * 0.12, 2.24, Math.sin(a) * 0.12),
    ], 12, 0.018, 7));
  }
  addPart(root, mergeSolid(prongs), mats.accent, "staff_crown_prongs");
  addPart(root, new THREE.OctahedronGeometry(0.14, 0).scale(0.85, 1.35, 0.85), mats.glow, "arcane_focus_crystal", [0, 2.02, 0]);
}

function buildPotionVial(root, mats) {
  const bottle = latheGeo([[0.01, 0], [0.24, 0.02], [0.34, 0.16], [0.34, 0.36], [0.16, 0.54], [0.11, 0.66], [0.14, 0.74], [0.11, 0.76]], 28);
  addPart(root, bottle, mats.glass, "alchemy_flask_glass");
  addPart(root, new THREE.SphereGeometry(0.28, 22, 16).scale(1, 0.82, 1), mats.glow, "potion_liquid_core", [0, 0.26, 0]);
  addPart(root, cylGeo(0.125, 0.115, 0.16, 16), mats.secondary, "cork_stopper", [0, 0.76, 0]);
  addPart(root, new THREE.TorusGeometry(0.13, 0.018, 8, 22).rotateX(Math.PI * 0.5), mats.accent, "flask_collar", [0, 0.62, 0]);
}

function buildTreasureChest(root, mats) {
  addPart(root, rboxGeo(1.06, 0.52, 0.66, 2, 0.025), mats.primary, "chest_body", [0, 0.26, 0]);
  addPart(root, cylGeo(0.33, 0.33, 1.04, 20, [0, 0.525, 0], [0, 0, Math.PI * 0.5]), mats.primary, "chest_arched_lid");
  const bands = [];
  for (const x of [-0.46, 0, 0.46]) {
    bands.push(boxGeo(0.06, 0.51, 0.7, [x, 0.275, 0]));
    bands.push(new THREE.TorusGeometry(0.345, 0.022, 8, 20, Math.PI).rotateY(Math.PI * 0.5).translate(x, 0.525, 0));
  }
  addPart(root, mergeSolid(bands), mats.accent, "chest_iron_bands");
  addPart(root, rboxGeo(0.16, 0.2, 0.06, 2, 0.01), mats.accent, "chest_lockplate", [0, 0.46, 0.35]);
}

function buildCrystalPortalOrCrown(root, mats, cfg) {
  if (cfg.archetype === "portal") {
    addPart(root, boxGeo(1.75, 0.22, 0.75, [0, 0.11, 0]), mats.secondary, "portal_dais");
    addPart(root, new THREE.TorusGeometry(0.76, 0.14, 12, 28, Math.PI * 1.15).rotateZ(-0.24), mats.primary, "runic_portal_arch", [0, 0.88, 0]);
    addPart(root, cylGeo(0.66, 0.66, 0.04, 24, [0, 0.88, 0], [Math.PI * 0.5, 0, 0]), mats.glow, "portal_vortex_disc");
    return;
  }
  if (cfg.archetype === "crown") {
    addPart(root, cylGeo(0.34, 0.3, 0.22, 24), mats.accent, "royal_crown_band", [0, 0.11, 0]);
    for (let i = 0; i < 8; i += 1) {
      const a = (i / 8) * Math.PI * 2;
      addPart(root, new THREE.ConeGeometry(0.065, 0.22, 6), mats.accent, `crown_spike_${i}`, [Math.cos(a) * 0.33, 0.3, Math.sin(a) * 0.33]);
      addPart(root, new THREE.OctahedronGeometry(0.042, 0), mats.glow, `crown_gem_${i}`, [Math.cos(a) * 0.35, 0.12, Math.sin(a) * 0.35]);
    }
    return;
  }
  if (cfg.archetype === "teapot") {
    addPart(root, new TeapotGeometry(0.42, 12, true, true, true, false, true).translate(0, 0.44, 0), mats.accent, "arcane_ritual_teapot");
    addPart(root, cylGeo(0.46, 0.52, 0.1, 20), mats.secondary, "ritual_coaster", [0, 0.05, 0]);
    return;
  }
  addPart(root, cylGeo(0.48, 0.6, 0.18, 8), mats.secondary, "crystal_pedestal", [0, 0.09, 0]);
  const shards = [
    [0, 0.14, 0, 0.18, 0.96, 0, 0],
    [-0.24, 0.12, 0.1, 0.12, 0.66, 0.2, 0.32],
    [0.24, 0.12, -0.08, 0.11, 0.62, -0.22, -0.28],
    [0.06, 0.12, -0.24, 0.1, 0.54, -0.34, 0.12],
  ];
  shards.forEach(([x, y, z, r, h, rx, rz], idx) => {
    const g = latheGeo([[0.002, 0], [r, 0], [r * 0.72, h], [0.002, h * 1.34]], 6);
    addPart(root, g, mats.glow, `mana_shard_${idx}`, [x, y, z], [rx, idx * 0.6, rz]);
  });
}

export function buildFantasyScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "fantasy_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "sword"}_root`;
  const arch = cfg.archetype || "sword";
  if (arch === "sword") buildRunicSword(root, mats);
  else if (arch === "shield") buildHeraldicShield(root, mats);
  else if (arch === "staff") buildArcaneStaff(root, mats);
  else if (arch === "potion") buildPotionVial(root, mats);
  else if (arch === "chest") buildTreasureChest(root, mats);
  else buildCrystalPortalOrCrown(root, mats, cfg);
  scene.add(root);
  return addStudioLights(scene);
}
