import * as THREE from "three";
import {
  V3,
  addPart,
  addStudioLights,
  addVertexColorGradient,
  applyMorphSculpt,
  boxGeo,
  buildSkinnedLimbChain,
  cylGeo,
  extrudePoly,
  latheGeo,
  mergeSolid,
  rboxGeo,
  tubeGeo,
} from "./geom_kit.js";

function buildKnightBody(root, mats, cfg) {
  const h = cfg.scale ?? 1.0;
  const torso = latheGeo(
    [[0.01, 0], [0.22, 0.04], [0.19, 0.16], [0.26, 0.34], [0.28, 0.52], [0.16, 0.62], [0.11, 0.68]],
    24,
  ).scale(1.05 * h, h, 0.78 * h);
  addPart(root, torso, mats.primary, "knight_cuirass", [0, 0.86 * h, 0]);
  const helm = mergeSolid([
    latheGeo([[0.01, 0], [0.13, 0.02], [0.15, 0.14], [0.13, 0.25], [0.06, 0.31], [0.01, 0.33]], 20),
    extrudePoly([[-0.015, 0], [0.015, 0], [0.02, 0.18], [0, 0.22], [-0.02, 0.18]], 0.24, 0.005, 1)
      .rotateY(Math.PI * 0.5).translate(0, 0.16, -0.11),
    boxGeo(0.22, 0.09, 0.12, [0, 0.12, 0.11], [0.18, 0, 0]),
  ]).scale(h, h, h);
  addPart(root, helm, mats.primary, "knight_helm", [0, 1.54 * h, 0]);
  addPart(root, boxGeo(0.16 * h, 0.024 * h, 0.04 * h), mats.glow, "visor_slit", [0, 1.66 * h, 0.17 * h]);

  const shoulderGeo = latheGeo([[0.08, 0], [0.16, 0.05], [0.14, 0.14], [0.04, 0.2]], 16).scale(h, h, h);
  for (const s of [-1, 1]) {
    const grp = new THREE.Group();
    grp.name = s < 0 ? "arm_left_mirrored" : "arm_right";
    if (cfg.mirrorLimb && s < 0) grp.scale.set(-1, 1, 1);
    const sx = cfg.mirrorLimb && s < 0 ? 1 : s;
    addPart(grp, shoulderGeo.clone(), mats.accent, `pauldron_${s > 0 ? "r" : "l"}`, [sx * 0.32 * h, 1.32 * h, 0], [0, 0, -sx * 0.35]);
    addPart(grp, cylGeo(0.068 * h, 0.058 * h, 0.34 * h, 14), mats.primary, `upper_arm_${s > 0 ? "r" : "l"}`, [sx * 0.35 * h, 1.15 * h, 0.02 * h], [0.12, 0, -sx * 0.12]);
    addPart(grp, cylGeo(0.056 * h, 0.048 * h, 0.32 * h, 14), mats.secondary, `forearm_${s > 0 ? "r" : "l"}`, [sx * 0.38 * h, 0.86 * h, 0.1 * h], [-0.35, 0, -sx * 0.06]);
    addPart(grp, new THREE.SphereGeometry(0.055 * h, 12, 10), mats.accent, `gauntlet_${s > 0 ? "r" : "l"}`, [sx * 0.39 * h, 0.69 * h, 0.18 * h]);
    root.add(grp);
    addPart(root, cylGeo(0.095 * h, 0.075 * h, 0.42 * h, 16), mats.primary, `thigh_${s > 0 ? "r" : "l"}`, [s * 0.14 * h, 0.66 * h, 0]);
    addPart(root, new THREE.SphereGeometry(0.078 * h, 12, 10), mats.accent, `knee_${s > 0 ? "r" : "l"}`, [s * 0.14 * h, 0.44 * h, 0.02 * h]);
    addPart(root, cylGeo(0.072 * h, 0.052 * h, 0.38 * h, 16), mats.primary, `greave_${s > 0 ? "r" : "l"}`, [s * 0.14 * h, 0.24 * h, 0]);
    addPart(root, rboxGeo(0.11 * h, 0.07 * h, 0.22 * h, 2, 0.02 * h), mats.secondary, `sabaton_${s > 0 ? "r" : "l"}`, [s * 0.14 * h, 0.035 * h, 0.05 * h]);
  }
  if (cfg.cape) {
    const capePts = [V3(0, 1.44 * h, -0.14 * h), V3(0, 0.96 * h, -0.26 * h), V3(0, 0.45 * h, -0.34 * h), V3(0, 0.12 * h, -0.42 * h)];
    addPart(root, tubeGeo(capePts, 16, 0.18 * h, 8).scale(1.6, 1, 0.22), mats.accent, "knight_cape");
  }
}

function buildRobotBody(root, mats, cfg) {
  const w = cfg.bulk ?? 1.0;
  addPart(root, rboxGeo(0.56 * w, 0.62, 0.36 * w, 3, 0.04), mats.primary, "robot_chassis", [0, 1.12, 0]);
  addPart(root, cylGeo(0.14, 0.14, 0.08, 18, [0, 1.18, 0.18 * w], [Math.PI * 0.5, 0, 0]), mats.glow, "reactor_core");
  addPart(root, rboxGeo(0.32, 0.26, 0.28, 3, 0.03), mats.primary, "robot_head", [0, 1.62, 0]);
  addPart(root, boxGeo(0.24, 0.06, 0.04), mats.glow, "optic_bar", [0, 1.64, 0.14]);
  addPart(root, cylGeo(0.015, 0.025, 0.22, 8), mats.accent, "comms_antenna", [0.12, 1.84, -0.04]);
  addPart(root, rboxGeo(0.42 * w, 0.2, 0.28, 2, 0.03), mats.secondary, "pelvis_block", [0, 0.72, 0]);
  for (const s of [-1, 1]) {
    addPart(root, new THREE.TorusGeometry(0.085, 0.028, 10, 18).rotateY(Math.PI * 0.5), mats.accent, `shoulder_joint_${s}`, [s * 0.36 * w, 1.32, 0]);
    addPart(root, rboxGeo(0.14, 0.36, 0.14, 2, 0.02), mats.secondary, `arm_upper_${s}`, [s * 0.42 * w, 1.12, 0]);
    addPart(root, rboxGeo(0.12, 0.34, 0.12, 2, 0.02), mats.primary, `arm_lower_${s}`, [s * 0.42 * w, 0.78, 0.06], [-0.24, 0, 0]);
    addPart(root, rboxGeo(0.16, 0.38, 0.18, 2, 0.02), mats.primary, `leg_upper_${s}`, [s * 0.16 * w, 0.48, 0]);
    addPart(root, rboxGeo(0.14, 0.36, 0.16, 2, 0.02), mats.secondary, `leg_lower_${s}`, [s * 0.16 * w, 0.2, -0.02]);
    addPart(root, rboxGeo(0.18, 0.08, 0.28, 2, 0.02), mats.accent, `foot_pad_${s}`, [s * 0.16 * w, 0.04, 0.05]);
  }
}

function buildAstronautBody(root, mats) {
  addPart(root, new THREE.CapsuleGeometry(0.24, 0.42, 12, 20), mats.primary, "eva_torso", [0, 1.08, 0]);
  addPart(root, rboxGeo(0.36, 0.52, 0.22, 3, 0.04), mats.secondary, "plss_backpack", [0, 1.16, -0.26]);
  addPart(root, rboxGeo(0.22, 0.16, 0.1, 2, 0.02), mats.accent, "chest_rcu", [0, 1.18, 0.24]);
  addPart(root, new THREE.SphereGeometry(0.19, 24, 18), mats.primary, "helmet_shell", [0, 1.56, 0]);
  addPart(root, new THREE.SphereGeometry(0.165, 22, 16, -Math.PI * 0.4, Math.PI * 0.8, Math.PI * 0.22, Math.PI * 0.55), mats.accent, "gold_visor", [0, 1.56, 0.045]);
  addPart(root, new THREE.TorusGeometry(0.17, 0.026, 10, 24).rotateX(Math.PI * 0.5), mats.secondary, "neck_ring", [0, 1.38, 0]);
  for (const s of [-1, 1]) {
    addPart(root, tubeGeo([V3(s * 0.24, 1.3, 0), V3(s * 0.36, 1.04, 0.08), V3(s * 0.32, 0.78, 0.2)], 16, 0.082, 12), mats.primary, `eva_arm_${s}`);
    addPart(root, new THREE.SphereGeometry(0.082, 12, 10), mats.secondary, `eva_glove_${s}`, [s * 0.32, 0.76, 0.2]);
    addPart(root, tubeGeo([V3(s * 0.13, 0.76, 0), V3(s * 0.15, 0.42, 0.02), V3(s * 0.14, 0.1, 0)], 16, 0.095, 12), mats.primary, `eva_leg_${s}`);
    addPart(root, rboxGeo(0.14, 0.11, 0.25, 2, 0.03), mats.secondary, `lunar_boot_${s}`, [s * 0.14, 0.055, 0.05]);
  }
}

function buildSkinnedFigure(root, mats, cfg) {
  const spine = buildSkinnedLimbChain("hero_spine_skinned", 0.78, 0.16, 0.14, 4, cfg.bend ?? 0.14, mats.primary);
  spine.position.set(0, 0.72, 0);
  root.add(spine);
  for (const s of [-1, 1]) {
    const arm = buildSkinnedLimbChain(`hero_arm_${s > 0 ? "r" : "l"}_skinned`, 0.62, 0.045, 0.062, 3, s * 0.38, mats.secondary);
    arm.position.set(s * 0.13, 1.34, 0);
    arm.rotation.z = -s * 2.45;
    root.add(arm);
    const leg = buildSkinnedLimbChain(`hero_leg_${s > 0 ? "r" : "l"}_skinned`, 0.74, 0.082, 0.052, 3, s * 0.08, mats.primary);
    leg.position.set(s * 0.11, 0.0, 0);
    root.add(leg);
  }
  const headGeo = new THREE.SphereGeometry(0.14, 20, 16);
  if (cfg.morph) {
    applyMorphSculpt(headGeo, 0.12, 0.08, cfg.seed ?? 1);
  }
  const head = addPart(root, headGeo, mats.accent, "hero_head", [0, 1.64, 0]);
  if (cfg.morph) head.morphTargetInfluences = [0.65];
}

function buildClassicalStatue(root, mats, cfg) {
  const ped = latheGeo([[0.01, 0], [0.34, 0], [0.34, 0.08], [0.28, 0.12], [0.24, 0.56], [0.3, 0.62], [0.32, 0.68], [0.01, 0.68]], 28);
  addPart(root, ped, mats.secondary, "marble_pedestal");
  const bustGeo = latheGeo(
    [[0.01, 0], [0.16, 0.02], [0.34, 0.16], [0.36, 0.3], [0.13, 0.42], [0.11, 0.52], [0.16, 0.64], [0.15, 0.8], [0.09, 0.88], [0.01, 0.9]],
    32,
  ).scale(1.15, 1, 0.82);
  if (cfg.vertexColors) addVertexColorGradient(bustGeo, "#7c736a", "#f2ece4");
  addPart(root, bustGeo, mats.primary, "classical_bust", [0, 0.68, 0]);
  addPart(root, new THREE.TorusGeometry(0.155, 0.024, 10, 24).rotateX(Math.PI * 0.46), mats.accent, "laurel_crown", [0, 1.46, 0]);
}

function buildSamuraiOrSentinel(root, mats, cfg) {
  const isSamurai = cfg.archetype === "samurai";
  addPart(root, cylGeo(0.2, 0.26, 0.62, 14), mats.primary, "do_cuirass", [0, 1.05, 0]);
  for (let i = 0; i < 4; i += 1) {
    addPart(root, cylGeo(0.28 + i * 0.02, 0.3 + i * 0.02, 0.1, 14), mats.secondary, `kusazuri_tier_${i}`, [0, 0.72 - i * 0.11, 0]);
  }
  addPart(root, new THREE.SphereGeometry(0.15, 20, 14), mats.primary, "kabuto_bowl", [0, 1.54, 0]);
  const crest = isSamurai
    ? new THREE.TorusGeometry(0.16, 0.018, 8, 20, Math.PI).rotateZ(Math.PI)
    : new THREE.ConeGeometry(0.19, 0.34, 16);
  addPart(root, crest, mats.accent, "helmet_crest", [0, isSamurai ? 1.72 : 1.78, isSamurai ? 0.1 : 0]);
  for (const s of [-1, 1]) {
    addPart(root, boxGeo(0.16, 0.24, 0.22), mats.accent, `sode_plate_${s}`, [s * 0.32, 1.24, 0], [0, 0, -s * 0.22]);
    addPart(root, cylGeo(0.06, 0.05, 0.56, 12), mats.secondary, `sleeve_${s}`, [s * 0.34, 0.94, 0.06], [-0.25, 0, -s * 0.12]);
    addPart(root, cylGeo(0.08, 0.06, 0.68, 12), mats.primary, `shin_${s}`, [s * 0.14, 0.34, 0]);
  }
}

export function buildHumanoidScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "humanoid_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "knight"}_root`;
  const arch = cfg.archetype || "knight";
  if (arch === "knight") buildKnightBody(root, mats, cfg);
  else if (arch === "robot") buildRobotBody(root, mats, cfg);
  else if (arch === "astronaut") buildAstronautBody(root, mats);
  else if (arch === "skinned") buildSkinnedFigure(root, mats, cfg);
  else if (arch === "statue") buildClassicalStatue(root, mats, cfg);
  else buildSamuraiOrSentinel(root, mats, cfg);
  scene.add(root);
  return addStudioLights(scene);
}
