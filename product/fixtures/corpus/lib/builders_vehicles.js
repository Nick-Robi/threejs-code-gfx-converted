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

function buildCarOrBuggy(root, mats, cfg) {
  const isBuggy = cfg.archetype === "buggy";
  const body = extrudePoly(
    [[-1.35, 0.22], [1.35, 0.22], [1.28, 0.52], [0.62, 0.58], [0.24, 0.94], [-0.56, 0.94], [-0.95, 0.62], [-1.32, 0.52]],
    0.96,
    0.04,
    2,
  ).translate(0, 0, -0.48).rotateY(Math.PI * 0.5);
  addPart(root, body, mats.primary, "vehicle_body");
  addPart(root, rboxGeo(0.84, 0.3, 0.92, 2, 0.03), mats.glass, "cabin_canopy", [0, 0.76, -0.08]);
  const spoiler = mergeSolid([
    boxGeo(0.98, 0.05, 0.22, [0, 0.82, -1.24], [0.18, 0, 0]),
    boxGeo(0.05, 0.34, 0.12, [-0.32, 0.66, -1.2]),
    boxGeo(0.05, 0.34, 0.12, [0.32, 0.66, -1.2]),
  ]);
  addPart(root, spoiler, mats.accent, "rear_spoiler");
  if (isBuggy) {
    for (const s of [-1, 1]) {
      addPart(root, tubeGeo([V3(s * 0.44, 0.52, 0.68), V3(s * 0.38, 1.04, 0.15), V3(s * 0.38, 1.04, -0.58), V3(s * 0.46, 0.54, -1.2)], 20, 0.026, 8), mats.accent, `roll_cage_${s}`);
    }
  }
  const wheelR = isBuggy ? 0.34 : 0.26;
  const wheelGeo = mergeSolid([
    latheGeo([[wheelR * 0.55, -0.11], [wheelR, -0.1], [wheelR, 0.1], [wheelR * 0.55, 0.11]], 24).rotateZ(Math.PI * 0.5),
    cylGeo(wheelR * 0.54, wheelR * 0.54, 0.16, 16, [0, 0, 0], [0, 0, Math.PI * 0.5]),
  ]);
  const wheels = [
    { pos: [-0.58, wheelR, 0.84] },
    { pos: [0.58, wheelR, 0.84] },
    { pos: [-0.6, wheelR, -0.84] },
    { pos: [0.6, wheelR, -0.84] },
  ];
  root.add(buildInstancedCopies(wheelGeo, mats.secondary, wheels, null, "vehicle_wheels"));
  for (const s of [-1, 1]) {
    addPart(root, cylGeo(0.06, 0.06, 0.04, 14, [s * 0.34, 0.46, 1.36], [Math.PI * 0.5, 0, 0]), mats.glow, `headlight_${s}`);
  }
}

function buildBiplane(root, mats) {
  const fuse = latheGeo([[0.01, -1.55], [0.06, -1.35], [0.16, -0.4], [0.24, 0.45], [0.22, 1.05], [0.14, 1.24], [0.01, 1.28]], 22).rotateX(Math.PI * 0.5);
  addPart(root, fuse, mats.primary, "fuselage", [0, 0.62, 0]);
  addPart(root, rboxGeo(2.8, 0.055, 0.48, 2, 0.015), mats.primary, "upper_wing", [0, 1.08, 0.35]);
  addPart(root, rboxGeo(2.5, 0.055, 0.46, 2, 0.015), mats.primary, "lower_wing", [0, 0.46, 0.25]);
  addPart(root, rboxGeo(0.92, 0.035, 0.34, 2, 0.01), mats.accent, "tailplane", [0, 0.68, -1.28]);
  addPart(root, extrudePoly([[0, 0], [0.42, 0], [0.26, 0.44], [0.04, 0.42]], 0.035, 0.008, 1).rotateY(Math.PI * 0.5), mats.accent, "vertical_fin", [-0.018, 0.66, -1.05]);
  const prop = mergeSolid([
    boxGeo(0.76, 0.065, 0.022, [0, 0, 0], [0, 0, 0.25]),
    cylGeo(0.05, 0.05, 0.08, 14, [0, 0, 0], [Math.PI * 0.5, 0, 0]),
  ]);
  addPart(root, prop, mats.secondary, "propeller_assembly", [0, 0.62, 1.32]);
  for (const s of [-1, 1]) {
    addPart(root, cylGeo(0.016, 0.016, 0.64, 8), mats.secondary, `strut_out_${s}`, [s * 0.92, 0.77, 0.3], [0.14, 0, 0]);
    addPart(root, cylGeo(0.016, 0.016, 0.64, 8), mats.secondary, `strut_in_${s}`, [s * 0.42, 0.77, 0.3], [0.14, 0, 0]);
    addPart(root, cylGeo(0.16, 0.16, 0.05, 18, [s * 0.38, 0.16, 0.56], [0, 0, Math.PI * 0.5]), mats.secondary, `landing_wheel_${s}`);
    addPart(root, tubeGeo([V3(s * 0.14, 0.48, 0.62), V3(s * 0.38, 0.16, 0.56), V3(s * 0.14, 0.48, 0.25)], 10, 0.016, 6), mats.accent, `gear_strut_${s}`);
  }
}

function buildShip(root, mats) {
  const hull = latheGeo([[0.01, 0], [0.42, 0.08], [0.68, 0.34], [0.62, 0.66], [0.01, 0.66]], 24).scale(0.85, 1, 2.3);
  addPart(root, hull, mats.primary, "ship_hull");
  addPart(root, rboxGeo(0.74, 0.34, 0.72, 2, 0.03), mats.secondary, "stern_cabin", [0, 0.82, -0.82]);
  addPart(root, cylGeo(0.035, 0.055, 2.1, 12), mats.secondary, "main_mast", [0, 1.56, 0.05]);
  addPart(root, cylGeo(0.025, 0.04, 1.45, 10), mats.secondary, "fore_mast", [0, 1.24, 0.88]);
  addPart(root, cylGeo(0.02, 0.02, 1.32, 8, [0, 1.74, 0.08], [0, 0, Math.PI * 0.5]), mats.secondary, "main_yard");
  addPart(root, rboxGeo(1.18, 0.68, 0.03, 2, 0.01), mats.accent, "main_sail", [0, 1.38, 0.12], [0.08, 0, 0]);
  addPart(root, rboxGeo(0.82, 0.52, 0.03, 2, 0.01), mats.accent, "fore_sail", [0, 1.18, 0.92], [0.08, 0, 0]);
}

function buildLocomotive(root, mats) {
  addPart(root, cylGeo(0.42, 0.42, 1.85, 24, [0, 0.86, 0.28], [Math.PI * 0.5, 0, 0]), mats.secondary, "boiler_barrel");
  addPart(root, rboxGeo(0.92, 0.24, 2.55, 2, 0.02), mats.accent, "chassis_frame", [0, 0.36, 0]);
  addPart(root, rboxGeo(0.96, 0.92, 0.78, 2, 0.03), mats.primary, "engineer_cab", [0, 0.92, -0.88]);
  addPart(root, rboxGeo(1.06, 0.1, 0.88, 2, 0.02), mats.secondary, "cab_roof", [0, 1.39, -0.88]);
  addPart(root, latheGeo([[0.09, 0], [0.08, 0.22], [0.13, 0.36], [0.08, 0.38]], 16), mats.secondary, "smokestack", [0, 1.22, 0.95]);
  addPart(root, new THREE.SphereGeometry(0.18, 16, 12), mats.accent, "steam_dome", [0, 1.28, 0.2]);
  addPart(root, new THREE.ConeGeometry(0.45, 0.38, 4).rotateY(Math.PI * 0.25).rotateX(Math.PI * 0.5), mats.accent, "cowcatcher", [0, 0.24, 1.38]);
  for (const s of [-1, 1]) {
    for (const z of [-0.72, 0.0, 0.72]) {
      addPart(root, cylGeo(0.24, 0.24, 0.06, 20, [s * 0.49, 0.24, z], [0, 0, Math.PI * 0.5]), mats.accent, `drive_wheel_${s}_${z}`);
    }
    addPart(root, boxGeo(0.03, 0.05, 1.52), mats.primary, `coupling_rod_${s}`, [s * 0.53, 0.22, 0]);
  }
}

function buildHelicopterOrSpacecraft(root, mats, cfg) {
  if (cfg.archetype === "helicopter") {
    addPart(root, new THREE.SphereGeometry(0.44, 22, 16).scale(0.85, 0.78, 1.6), mats.primary, "heli_fuselage", [0, 0.66, 0.22]);
    addPart(root, new THREE.SphereGeometry(0.36, 18, 14).scale(0.8, 0.68, 1.0), mats.glass, "heli_cockpit", [0, 0.72, 0.58]);
    addPart(root, cylGeo(0.08, 0.14, 1.55, 12, [0, 0.72, -0.95], [Math.PI * 0.5, 0, 0]), mats.primary, "tail_boom");
    addPart(root, cylGeo(0.05, 0.06, 0.24, 12), mats.secondary, "rotor_mast", [0, 1.12, 0.18]);
    addPart(root, cylGeo(0.08, 0.08, 0.06, 14), mats.secondary, "rotor_hub", [0, 1.24, 0.18]);
    for (let i = 0; i < 4; i += 1) {
      const a = (i * Math.PI) / 2;
      addPart(root, boxGeo(0.68, 0.022, 0.085, [0.38, 0, 0]), mats.secondary, `rotor_blade_${i}`, [0, 1.24, 0.18], [0, a, 0]);
    }
    for (const s of [-1, 1]) {
      const skid = mergeSolid([
        tubeGeo([V3(s * 0.34, 0.08, -0.55), V3(s * 0.34, 0.08, 0.72), V3(s * 0.34, 0.18, 0.88)], 14, 0.025, 8),
        cylGeo(0.022, 0.022, 0.46, 8, [s * 0.24, 0.28, -0.08], [0, 0, s * 0.44]),
        cylGeo(0.022, 0.022, 0.46, 8, [s * 0.24, 0.28, 0.48], [0, 0, s * 0.44]),
      ]);
      addPart(root, skid, mats.accent, `landing_skid_${s}`);
    }
    return;
  }
  const nose = latheGeo([[0.01, 1.55], [0.18, 1.05], [0.36, 0.2], [0.34, -0.95], [0.24, -1.25], [0.01, -1.28]], 16).scale(1.1, 0.65, 1).rotateX(Math.PI * 0.5);
  addPart(root, nose, mats.primary, "fighter_hull", [0, 0.42, 0]);
  addPart(root, new THREE.CapsuleGeometry(0.16, 0.38, 10, 16).rotateX(Math.PI * 0.5), mats.glass, "starfighter_canopy", [0, 0.58, 0.26]);
  for (const s of [-1, 1]) {
    const wing = extrudePoly([[0, 0], [1.15, -0.45], [1.18, -0.78], [0, -0.68]], 0.045, 0.01, 1).rotateX(Math.PI * 0.5);
    const wm = addPart(root, wing, mats.secondary, `delta_wing_${s}`, [s * 0.28, 0.4, 0.1]);
    if (s < 0) wm.scale.set(-1, 1, 1);
    addPart(root, cylGeo(0.11, 0.13, 0.42, 16, [s * 0.2, 0.4, -1.16], [Math.PI * 0.5, 0, 0]), mats.accent, `thruster_nozzle_${s}`);
    addPart(root, cylGeo(0.08, 0.08, 0.04, 14, [s * 0.2, 0.4, -1.38], [Math.PI * 0.5, 0, 0]), mats.glow, `thruster_glow_${s}`);
  }
}

function buildMechWalker(root, mats) {
  addPart(root, rboxGeo(0.76, 0.54, 0.86, 3, 0.05), mats.primary, "mech_cockpit_pod", [0, 1.48, 0]);
  addPart(root, rboxGeo(0.48, 0.22, 0.16, 2, 0.02), mats.glass, "mech_viewport", [0, 1.54, 0.4]);
  addPart(root, cylGeo(0.22, 0.28, 0.22, 16), mats.secondary, "mech_waist_turret", [0, 1.12, 0]);
  for (const s of [-1, 1]) {
    addPart(root, cylGeo(0.06, 0.07, 0.72, 14, [s * 0.4, 1.44, 0.36], [Math.PI * 0.5, 0, 0]), mats.accent, `autocannon_${s}`);
    addPart(root, tubeGeo([V3(s * 0.28, 1.06, 0), V3(s * 0.38, 0.62, -0.18), V3(s * 0.34, 0.12, 0.08)], 16, 0.09, 10), mats.secondary, `mech_leg_${s}`);
    addPart(root, rboxGeo(0.28, 0.1, 0.44, 2, 0.02), mats.primary, `mech_foot_${s}`, [s * 0.34, 0.05, 0.12]);
  }
}

export function buildVehicleScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "vehicle_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "car"}_root`;
  const arch = cfg.archetype || "car";
  if (arch === "car" || arch === "buggy") buildCarOrBuggy(root, mats, cfg);
  else if (arch === "biplane") buildBiplane(root, mats);
  else if (arch === "ship") buildShip(root, mats);
  else if (arch === "locomotive") buildLocomotive(root, mats);
  else if (arch === "mech") buildMechWalker(root, mats);
  else buildHelicopterOrSpacecraft(root, mats, cfg);
  scene.add(root);
  return addStudioLights(scene);
}
