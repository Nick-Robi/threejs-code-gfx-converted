import * as THREE from "three";
import {
  V3,
  addPart,
  addStudioLights,
  boxGeo,
  buildInstancedCopies,
  cylGeo,
  extrudePoly,
  latheGeo,
  mergeSolid,
  rboxGeo,
  tubeGeo,
} from "./geom_kit.js";

function buildModularTower(root, mats, cfg) {
  const floors = cfg.floors ?? 5;
  const w = cfg.width ?? 1.15;
  const d = cfg.depth ?? 1.05;
  addPart(root, rboxGeo(w + 0.14, 0.24, d + 0.14, 2, 0.02), mats.secondary, "building_plinth", [0, 0.12, 0]);
  const wallGeos = [];
  const trimGeos = [];
  const winTransforms = [];
  for (let f = 0; f < floors; f += 1) {
    const y = 0.24 + f * 0.42;
    const shrink = f >= floors - 1 ? 0.86 : 1.0;
    const fw = w * shrink;
    const fd = d * shrink;
    wallGeos.push(boxGeo(fw, 0.38, fd, [0, y + 0.19, 0]));
    trimGeos.push(boxGeo(fw + 0.08, 0.05, fd + 0.08, [0, y + 0.4, 0]));
    for (let c = -1; c <= 1; c += 1) {
      winTransforms.push({ pos: [c * fw * 0.28, y + 0.2, fd * 0.505] });
      winTransforms.push({ pos: [c * fw * 0.28, y + 0.2, -fd * 0.505] });
    }
  }
  addPart(root, mergeSolid(wallGeos), mats.primary, "tower_walls");
  addPart(root, mergeSolid(trimGeos), mats.secondary, "tower_cornices");
  root.add(buildInstancedCopies(new THREE.BoxGeometry(0.18, 0.22, 0.03), mats.glass, winTransforms, null, "facade_windows"));
  addPart(root, cylGeo(0.025, 0.045, 0.55, 10), mats.accent, "roof_spire", [0, 0.24 + floors * 0.42 + 0.28, 0]);
}

function buildGreekTemple(root, mats) {
  addPart(root, boxGeo(2.3, 0.14, 2.8, [0, 0.07, 0]), mats.secondary, "temple_step_1");
  addPart(root, boxGeo(2.05, 0.15, 2.55, [0, 0.205, 0]), mats.secondary, "temple_step_2");
  addPart(root, boxGeo(1.15, 1.18, 1.45, [0, 0.85, 0]), mats.primary, "temple_cella");
  const colGeo = latheGeo([
    [0.002, 0.0],
    [0.14, 0.0],
    [0.14, 0.06],
    [0.105, 0.075],
    [0.085, 1.2],
    [0.14, 1.22],
    [0.14, 1.28],
    [0.002, 1.28],
  ], 16);
  const cols = [];
  for (const x of [-0.82, -0.28, 0.28, 0.82]) {
    cols.push({ pos: [x, 0.27, 1.06] }, { pos: [x, 0.27, -1.06] });
  }
  for (const z of [-0.52, 0, 0.52]) {
    cols.push({ pos: [-0.82, 0.27, z] }, { pos: [0.82, 0.27, z] });
  }
  root.add(buildInstancedCopies(colGeo, mats.primary, cols, null, "doric_columns"));
  addPart(root, boxGeo(2.05, 0.18, 2.5, [0, 1.63, 0]), mats.secondary, "entablature");
  const ped = extrudePoly([[-1.08, 0], [1.08, 0], [0, 0.48]], 2.54, 0.02, 1).translate(0, 1.71, -1.27);
  addPart(root, ped, mats.accent, "temple_pediment");
}

function buildCastleKeep(root, mats) {
  addPart(root, rboxGeo(1.92, 0.08, 1.92, 2, 0.015), mats.secondary, "castle_plinth", [0, 0.04, 0]);
  addPart(root, rboxGeo(1.45, 1.34, 1.45, 2, 0.03), mats.primary, "keep_core", [0, 0.72, 0]);
  const merlons = [];
  for (const d of [-0.36, 0, 0.36]) {
    merlons.push(boxGeo(0.16, 0.22, 0.12, [d, 1.45, 0.66]), boxGeo(0.16, 0.22, 0.12, [d, 1.45, -0.66]));
    merlons.push(boxGeo(0.12, 0.22, 0.16, [0.66, 1.45, d]), boxGeo(0.12, 0.22, 0.16, [-0.66, 1.45, d]));
  }
  addPart(root, mergeSolid(merlons), mats.secondary, "keep_crenellations");
  for (const sx of [-0.74, 0.74]) {
    for (const sz of [-0.74, 0.74]) {
      addPart(root, cylGeo(0.28, 0.32, 1.68, 18), mats.primary, `corner_tower_${sx}_${sz}`, [sx, 0.85, sz]);
      addPart(root, new THREE.ConeGeometry(0.35, 0.58, 18), mats.accent, `tower_roof_${sx}_${sz}`, [sx, 1.94, sz]);
    }
  }
  addPart(root, boxGeo(0.36, 0.5, 0.14), mats.secondary, "castle_gate", [0, 0.28, 0.72]);
}

function buildLighthouse(root, mats) {
  addPart(root, cylGeo(0.56, 0.68, 0.34, 14), mats.secondary, "lighthouse_rock_plinth", [0, 0.17, 0]);
  addPart(root, cylGeo(0.24, 0.38, 2.08, 24), mats.primary, "lighthouse_shaft", [0, 1.35, 0]);
  addPart(root, cylGeo(0.34, 0.26, 0.12, 24), mats.accent, "gallery_deck", [0, 2.42, 0]);
  const mullions = [];
  for (let i = 0; i < 4; i += 1) {
    const a = (i / 4) * Math.PI * 2 + Math.PI * 0.25;
    mullions.push(cylGeo(0.014, 0.014, 0.2, 8, [Math.cos(a) * 0.31, 2.5, Math.sin(a) * 0.31]));
    mullions.push(cylGeo(0.014, 0.014, 0.44, 8, [Math.cos(a) * 0.215, 2.66, Math.sin(a) * 0.215]));
  }
  addPart(root, mergeSolid(mullions), mats.accent, "lantern_mullions");
  addPart(root, new THREE.TorusGeometry(0.31, 0.018, 8, 24).rotateX(Math.PI * 0.5), mats.accent, "gallery_rail", [0, 2.58, 0]);
  addPart(root, cylGeo(0.2, 0.2, 0.4, 20), mats.glass, "lantern_glass", [0, 2.66, 0]);
  addPart(root, cylGeo(0.055, 0.075, 0.24, 12), mats.secondary, "beacon_pedestal", [0, 2.55, 0]);
  addPart(root, new THREE.SphereGeometry(0.1, 14, 12), mats.glow, "fresnel_beacon", [0, 2.66, 0]);
  addPart(root, latheGeo([[0.22, 0], [0.22, 0.04], [0.16, 0.16], [0.03, 0.24], [0.008, 0.38]], 20), mats.accent, "lantern_cupola", [0, 2.82, 0]);
}

function buildPagoda(root, mats, cfg) {
  const tiers = cfg.tiers ?? 4;
  addPart(root, boxGeo(1.45, 0.22, 1.45, [0, 0.11, 0]), mats.secondary, "stone_foundation");
  let y = 0.22;
  for (let t = 0; t < tiers; t += 1) {
    const s = 1.0 - t * 0.14;
    addPart(root, boxGeo(0.86 * s, 0.36, 0.86 * s, [0, y + 0.18, 0]), mats.primary, `pagoda_story_${t}`);
    const eave = new THREE.ConeGeometry(0.92 * s, 0.24, 4).rotateY(Math.PI * 0.25);
    addPart(root, eave, mats.accent, `pagoda_roof_${t}`, [0, y + 0.44, 0]);
    y += 0.46;
  }
  addPart(root, cylGeo(0.018, 0.032, 0.62, 10), mats.secondary, "pagoda_sorin_spire", [0, y + 0.32, 0]);
}

function buildBridgeOrDome(root, mats, cfg) {
  if (cfg.archetype === "dome") {
    addPart(root, cylGeo(1.02, 1.12, 0.22, 24), mats.secondary, "dome_foundation", [0, 0.11, 0]);
    addPart(root, new THREE.SphereGeometry(0.96, 20, 12, 0, Math.PI * 2, 0, Math.PI * 0.5), mats.glass, "geodesic_shell", [0, 0.22, 0]);
    const ribs = [];
    for (let i = 0; i < 6; i += 1) {
      ribs.push(new THREE.TorusGeometry(0.97, 0.025, 8, 28, Math.PI).rotateY((i / 6) * Math.PI).translate(0, 0.22, 0));
    }
    addPart(root, mergeSolid(ribs), mats.primary, "geodesic_ribs");
    addPart(root, rboxGeo(0.36, 0.42, 0.46, 2, 0.02), mats.accent, "airlock_entry", [0, 0.42, 0.98]);
    return;
  }
  addPart(root, boxGeo(2.8, 0.16, 0.78, [0, 0.96, 0]), mats.primary, "bridge_deck");
  addPart(root, boxGeo(2.8, 0.18, 0.06, [0, 1.12, 0.36]), mats.secondary, "parapet_front");
  addPart(root, boxGeo(2.8, 0.18, 0.06, [0, 1.12, -0.36]), mats.secondary, "parapet_back");
  for (const x of [-1.1, 0, 1.1]) {
    addPart(root, boxGeo(0.32, 0.96, 0.84, [x, 0.48, 0]), mats.secondary, `bridge_pier_${x}`);
  }
  for (const cx of [-0.55, 0.55]) {
    addPart(root, tubeGeo([V3(cx - 0.45, 0.42, 0), V3(cx, 0.86, 0), V3(cx + 0.45, 0.42, 0)], 16, 0.12, 8).scale(1, 1, 2.8), mats.accent, `bridge_arch_${cx}`);
  }
}

export function buildBuildingScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "building_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "tower"}_root`;
  const arch = cfg.archetype || "tower";
  if (arch === "tower") buildModularTower(root, mats, cfg);
  else if (arch === "temple") buildGreekTemple(root, mats);
  else if (arch === "castle") buildCastleKeep(root, mats);
  else if (arch === "lighthouse") buildLighthouse(root, mats);
  else if (arch === "pagoda") buildPagoda(root, mats, cfg);
  else buildBridgeOrDome(root, mats, cfg);
  scene.add(root);
  return addStudioLights(scene);
}
