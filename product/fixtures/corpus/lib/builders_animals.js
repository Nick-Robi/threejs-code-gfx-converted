import * as THREE from "three";
import {
  V3,
  addPart,
  addStudioLights,
  applyMorphSculpt,
  buildSkinnedLimbChain,
  cylGeo,
  latheGeo,
  mergeSolid,
  tubeGeo,
} from "./geom_kit.js";

function buildQuadruped(root, mats, cfg) {
  const torso = new THREE.CapsuleGeometry(0.24, 0.72, 12, 18).rotateX(Math.PI * 0.5);
  if (cfg.morph) applyMorphSculpt(torso, 0.1, 0.08, cfg.seed ?? 5);
  const tm = addPart(root, torso, mats.primary, "quad_torso", [0, 0.68, 0]);
  if (cfg.morph) tm.morphTargetInfluences = [0.55];
  addPart(root, tubeGeo([V3(0, 0.74, 0.36), V3(0, 0.94, 0.54), V3(0, 1.06, 0.66)], 12, 0.13, 10), mats.primary, "quad_neck");
  addPart(root, new THREE.SphereGeometry(0.15, 16, 14).scale(0.85, 0.85, 1.35), mats.primary, "quad_head", [0, 1.08, 0.76]);
  for (const s of [-1, 1]) {
    addPart(root, new THREE.ConeGeometry(0.055, 0.16, 8), mats.accent, `quad_ear_${s}`, [s * 0.09, 1.24, 0.7], [0, 0, -s * 0.25]);
    for (const [tag, z] of [["f", 0.32], ["b", -0.32]]) {
      addPart(root, tubeGeo([V3(s * 0.16, 0.64, z), V3(s * 0.17, 0.34, z - 0.03), V3(s * 0.16, 0.04, z + 0.02)], 12, 0.056, 8), mats.secondary, `quad_leg_${tag}_${s}`);
    }
  }
  if (cfg.skinnedTail) {
    const tail = buildSkinnedLimbChain("quad_tail_skinned", 0.55, 0.022, 0.048, 4, 0.45, mats.accent);
    tail.position.set(0, 0.72, -0.45);
    tail.rotation.x = -1.2;
    root.add(tail);
  } else {
    addPart(root, tubeGeo([V3(0, 0.72, -0.44), V3(0, 0.64, -0.74), V3(0, 0.78, -0.94)], 14, 0.042, 8), mats.accent, "quad_tail");
  }
}

function buildBirdOrOwl(root, mats) {
  addPart(root, latheGeo([[0.01, 0], [0.16, 0.06], [0.22, 0.28], [0.19, 0.54], [0.13, 0.68], [0.01, 0.72]], 20), mats.primary, "owl_body", [0, 0.22, 0]);
  addPart(root, new THREE.SphereGeometry(0.16, 18, 14), mats.primary, "owl_head", [0, 0.92, 0.02]);
  addPart(root, new THREE.ConeGeometry(0.042, 0.1, 8).rotateX(Math.PI * 0.5), mats.accent, "owl_beak", [0, 0.9, 0.18]);
  for (const s of [-1, 1]) {
    addPart(root, new THREE.SphereGeometry(0.036, 10, 8), mats.glow, `owl_eye_${s}`, [s * 0.065, 0.95, 0.13]);
    addPart(root, new THREE.ConeGeometry(0.035, 0.14, 6), mats.secondary, `ear_tuft_${s}`, [s * 0.11, 1.07, 0.0], [0, 0, -s * 0.32]);
    addPart(root, new THREE.SphereGeometry(0.18, 14, 12).scale(0.32, 1.25, 0.85), mats.secondary, `folded_wing_${s}`, [s * 0.2, 0.56, -0.02], [0.12, 0, -s * 0.12]);
    addPart(root, cylGeo(0.022, 0.02, 0.2, 8), mats.accent, `talon_leg_${s}`, [s * 0.08, 0.12, 0.02]);
  }
  addPart(root, cylGeo(0.06, 0.065, 0.72, 12, [0, 0.06, 0.02], [0, 0, Math.PI * 0.5]), mats.secondary, "perch_branch");
}

function buildSeaTurtle(root, mats) {
  const shell = new THREE.SphereGeometry(0.52, 24, 16, 0, Math.PI * 2, 0, Math.PI * 0.55).scale(0.92, 0.56, 1.24);
  const plastron = new THREE.CylinderGeometry(0.46, 0.42, 0.08, 22).scale(0.88, 1, 1.18).translate(0, 0.02, 0);
  addPart(root, mergeSolid([shell, plastron]), mats.primary, "turtle_carapace", [0, 0.24, 0]);
  addPart(root, tubeGeo([V3(0, 0.34, 0.52), V3(0, 0.38, 0.72), V3(0, 0.42, 0.86)], 12, 0.1, 10), mats.secondary, "turtle_head_neck");
  for (const s of [-1, 1]) {
    const flipper = tubeGeo([V3(s * 0.24, 0.02, 0.3), V3(s * 0.72, -0.02, 0.16), V3(s * 1.04, -0.06, -0.14)], 14, 0.088, 8)
      .scale(1, 0.36, 1)
      .translate(0, 0.28, 0);
    addPart(root, flipper, mats.secondary, `front_flipper_${s}`);
    const rear = tubeGeo([V3(s * 0.16, 0.0, -0.36), V3(s * 0.42, -0.03, -0.72)], 10, 0.068, 8)
      .scale(1, 0.38, 1)
      .translate(0, 0.27, 0);
    addPart(root, rear, mats.secondary, `rear_flipper_${s}`);
  }
}

function buildSerpentOrOctopus(root, mats, cfg) {
  if (cfg.archetype === "octopus") {
    addPart(root, new THREE.SphereGeometry(0.32, 20, 16).scale(0.9, 1.22, 0.95), mats.primary, "octopus_mantle", [0, 0.62, 0]);
    const arms = [];
    for (let i = 0; i < 8; i += 1) {
      const a = (i / 8) * Math.PI * 2;
      arms.push(tubeGeo([
        V3(Math.cos(a) * 0.16, 0.38, Math.sin(a) * 0.16),
        V3(Math.cos(a) * 0.52, 0.14, Math.sin(a) * 0.52),
        V3(Math.cos(a + 0.35) * 0.86, 0.26, Math.sin(a + 0.35) * 0.86),
        V3(Math.cos(a + 0.6) * 0.98, 0.42, Math.sin(a + 0.6) * 0.98),
      ], 18, 0.048, 8));
    }
    addPart(root, mergeSolid(arms), mats.secondary, "octopus_tentacles");
    return;
  }
  const pts = Array.from({ length: 24 }, (_, i) => {
    const t = i / 23;
    const ang = t * Math.PI * 3.2;
    const rad = 0.62 * (1 - t * 0.52);
    return V3(Math.cos(ang) * rad, 0.08 + t * 0.95, Math.sin(ang) * rad);
  });
  addPart(root, tubeGeo(pts, 48, 0.085, 12), mats.primary, "coiled_serpent_body");
  const headP = pts[pts.length - 1];
  addPart(root, new THREE.SphereGeometry(0.13, 14, 12).scale(0.85, 0.72, 1.45), mats.accent, "serpent_head", [headP.x, headP.y + 0.06, headP.z]);
}

function buildInsectOrBeetle(root, mats) {
  addPart(root, new THREE.SphereGeometry(0.28, 18, 14).scale(0.92, 0.64, 1.38), mats.primary, "beetle_elytra", [0, 0.34, -0.14]);
  addPart(root, new THREE.SphereGeometry(0.21, 16, 12).scale(1.0, 0.75, 0.85), mats.secondary, "beetle_thorax", [0, 0.34, 0.28]);
  addPart(root, new THREE.SphereGeometry(0.14, 14, 10), mats.secondary, "beetle_head", [0, 0.34, 0.52]);
  for (const s of [-1, 1]) {
    addPart(root, tubeGeo([V3(s * 0.08, 0.36, 0.6), V3(s * 0.16, 0.4, 0.84), V3(s * 0.06, 0.44, 1.02)], 12, 0.025, 7), mats.accent, `mandible_${s}`);
    for (const [k, z] of [[0, 0.24], [1, 0.0], [2, -0.24]]) {
      addPart(root, tubeGeo([V3(s * 0.18, 0.28, z), V3(s * 0.48, 0.32, z), V3(s * 0.62, 0.04, z - 0.06)], 10, 0.02, 6), mats.secondary, `insect_leg_${s}_${k}`);
    }
  }
}

export function buildAnimalScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "animal_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "quadruped"}_root`;
  const arch = cfg.archetype || "quadruped";
  if (arch === "quadruped") buildQuadruped(root, mats, cfg);
  else if (arch === "bird") buildBirdOrOwl(root, mats);
  else if (arch === "turtle") buildSeaTurtle(root, mats);
  else if (arch === "serpent" || arch === "octopus") buildSerpentOrOctopus(root, mats, cfg);
  else buildInsectOrBeetle(root, mats);
  scene.add(root);
  return addStudioLights(scene);
}
