import * as THREE from "three";
import {
  V3,
  addPart,
  addStudioLights,
  boxGeo,
  buildInstancedCopies,
  cylGeo,
  gearWheelGeo,
  latheGeo,
  mergeSolid,
  rboxGeo,
  tubeGeo,
} from "./geom_kit.js";

function buildRobotArm(root, mats) {
  addPart(root, cylGeo(0.34, 0.42, 0.22, 20), mats.secondary, "arm_pedestal", [0, 0.11, 0]);
  addPart(root, cylGeo(0.24, 0.26, 0.28, 18), mats.primary, "arm_turntable", [0, 0.36, 0]);
  addPart(root, rboxGeo(0.18, 0.86, 0.2, 2, 0.025), mats.primary, "arm_lower_boom", [0, 0.82, 0.1], [0.22, 0, 0]);
  addPart(root, cylGeo(0.14, 0.14, 0.28, 16, [0, 1.24, 0.2], [0, 0, Math.PI * 0.5]), mats.accent, "arm_elbow_joint");
  addPart(root, rboxGeo(0.14, 0.72, 0.14, 2, 0.02), mats.primary, "arm_forearm", [0, 1.4, 0.54], [1.18, 0, 0]);
  addPart(root, cylGeo(0.08, 0.09, 0.18, 14, [0, 1.54, 0.92], [Math.PI * 0.5, 0, 0]), mats.secondary, "arm_wrist");
  for (const s of [-1, 1]) {
    addPart(root, boxGeo(0.035, 0.08, 0.22), mats.accent, `gripper_jaw_${s}`, [s * 0.07, 1.54, 1.1]);
  }
}

function buildEngineOrTurbine(root, mats, cfg) {
  if (cfg.archetype === "turbine") {
    addPart(root, cylGeo(0.22, 0.22, 1.45, 22, [0, 0.62, 0], [Math.PI * 0.5, 0, 0]), mats.secondary, "turbine_shaft");
    const blades = [];
    for (let stage = 0; stage < 3; stage += 1) {
      const z = -0.42 + stage * 0.42;
      const r = 0.44 + stage * 0.09;
      for (let b = 0; b < 14; b += 1) {
        const a = (b / 14) * Math.PI * 2;
        blades.push(boxGeo(0.024, r, 0.09, [Math.cos(a) * r * 0.55, 0.62 + Math.sin(a) * r * 0.55, z], [0.25, 0, a + Math.PI * 0.5]));
      }
    }
    addPart(root, mergeSolid(blades), mats.primary, "turbine_rotor_blades");
    addPart(root, boxGeo(0.95, 0.14, 1.65, [0, 0.07, 0]), mats.accent, "turbine_bedplate");
    return;
  }
  addPart(root, rboxGeo(0.66, 0.46, 1.18, 2, 0.03), mats.secondary, "engine_crankcase", [0, 0.36, 0]);
  const cyls = [];
  const pipes = [];
  for (const s of [-1, 1]) {
    for (let i = 0; i < 4; i += 1) {
      const z = -0.39 + i * 0.26;
      cyls.push(cylGeo(0.11, 0.11, 0.34, 14, [s * 0.28, 0.68, z], [0, 0, -s * 0.62]));
      pipes.push(tubeGeo([V3(s * 0.38, 0.74, z), V3(s * 0.62, 0.68, z), V3(s * 0.66, 0.36, z - 0.1)], 12, 0.03, 8));
    }
  }
  addPart(root, mergeSolid(cyls), mats.primary, "v8_cylinder_banks");
  addPart(root, mergeSolid(pipes), mats.accent, "exhaust_manifolds");
  addPart(root, cylGeo(0.08, 0.08, 0.2, 16, [0, 0.36, -0.57], [Math.PI * 0.5, 0, 0]), mats.secondary, "crankshaft_hub");
  addPart(root, cylGeo(0.28, 0.28, 0.08, 24, [0, 0.36, -0.66], [Math.PI * 0.5, 0, 0]), mats.accent, "flywheel");
}

function buildGearTrain(root, mats) {
  addPart(root, rboxGeo(1.68, 0.14, 0.78, 2, 0.02), mats.secondary, "gearbox_base", [0, 0.07, 0]);
  addPart(root, gearWheelGeo(18, 0.44, 0.36, 0.12, 0.1), mats.accent, "gear_main", [-0.36, 0.56, 0]);
  addPart(root, gearWheelGeo(12, 0.29, 0.22, 0.104, 0.07), mats.primary, "gear_idler", [0.335, 0.56, 0], [0, 0, 0.26]);
  addPart(root, gearWheelGeo(10, 0.24, 0.18, 0.12, 0.06), mats.accent, "gear_pinion", [0.335, 1.08, 0]);
  for (const [x, y] of [[-0.36, 0.56], [0.335, 0.56], [0.335, 1.08]]) {
    addPart(root, cylGeo(0.045, 0.045, 0.42, 12, [x, y, 0], [Math.PI * 0.5, 0, 0]), mats.secondary, `axle_${x}_${y}`);
  }
  addPart(root, boxGeo(0.14, 0.54, 0.14, [-0.36, 0.34, -0.22]), mats.secondary, "bearing_pillar_l");
  addPart(root, boxGeo(0.14, 1.06, 0.14, [0.335, 0.6, -0.22]), mats.secondary, "bearing_pillar_r");
}

function buildCraneOrLathe(root, mats, cfg) {
  if (cfg.archetype === "lathe") {
    addPart(root, rboxGeo(1.95, 0.32, 0.54, 2, 0.02), mats.secondary, "lathe_bed", [0, 0.32, 0]);
    addPart(root, rboxGeo(0.46, 0.54, 0.52, 2, 0.03), mats.primary, "lathe_headstock", [-0.72, 0.72, 0]);
    addPart(root, cylGeo(0.18, 0.18, 0.14, 18, [-0.42, 0.72, 0], [0, 0, Math.PI * 0.5]), mats.accent, "lathe_chuck");
    addPart(root, rboxGeo(0.32, 0.34, 0.44, 2, 0.02), mats.primary, "lathe_tailstock", [0.74, 0.64, 0]);
    addPart(root, cylGeo(0.06, 0.06, 0.96, 16, [0.06, 0.72, 0], [0, 0, Math.PI * 0.5]), mats.accent, "machined_workpiece");
    addPart(root, rboxGeo(0.28, 0.24, 0.38, 2, 0.02), mats.accent, "tool_carriage", [0.04, 0.54, 0.12]);
    return;
  }
  addPart(root, boxGeo(0.84, 0.18, 0.84, [0, 0.09, 0]), mats.secondary, "crane_base");
  const struts = [];
  for (const sx of [-0.22, 0.22]) {
    for (const sz of [-0.22, 0.22]) struts.push(boxGeo(0.05, 1.95, 0.05, [sx, 1.08, sz]));
  }
  for (let i = 0; i < 6; i += 1) {
    struts.push(boxGeo(0.46, 0.04, 0.46, [0, 0.34 + i * 0.32, 0]));
  }
  addPart(root, mergeSolid(struts), mats.accent, "crane_mast_lattice");
  addPart(root, boxGeo(2.2, 0.18, 0.24, [0.42, 2.08, 0]), mats.primary, "crane_jib");
  addPart(root, rboxGeo(0.44, 0.36, 0.42, 2, 0.02), mats.secondary, "counterweight", [-0.66, 2.04, 0]);
  addPart(root, cylGeo(0.015, 0.015, 0.84, 8), mats.secondary, "hoist_cable", [1.24, 1.62, 0]);
  addPart(root, new THREE.TorusGeometry(0.09, 0.024, 8, 16, Math.PI * 1.4), mats.accent, "crane_hook", [1.24, 1.14, 0]);
}

function buildTurretOrAstrolabe(root, mats, cfg) {
  if (cfg.archetype === "astrolabe") {
    addPart(root, latheGeo([[0.01, 0], [0.34, 0], [0.28, 0.08], [0.1, 0.16], [0.08, 0.45]], 24), mats.secondary, "astrolabe_stand");
    addPart(root, cylGeo(0.015, 0.015, 1.14, 12), mats.secondary, "orrery_axis_rod", [0, 0.98, 0]);
    addPart(root, cylGeo(0.012, 0.012, 1.12, 10, [0, 0.98, 0], [0, 0, Math.PI * 0.5]), mats.secondary, "orrery_cross_rod");
    addPart(root, new THREE.TorusGeometry(0.56, 0.028, 12, 40), mats.accent, "meridian_ring", [0, 0.98, 0]);
    addPart(root, new THREE.TorusGeometry(0.48, 0.022, 10, 36), mats.primary, "ecliptic_ring", [0, 0.98, 0], [0.42, 0.55, 0]);
    addPart(root, new THREE.TorusGeometry(0.38, 0.018, 10, 32), mats.accent, "equator_ring", [0, 0.98, 0], [-0.65, 0.3, 0.2]);
    addPart(root, new THREE.SphereGeometry(0.11, 18, 14), mats.glow, "orrery_sun_core", [0, 0.98, 0]);
    return;
  }
  addPart(root, cylGeo(0.44, 0.52, 0.24, 20), mats.secondary, "turret_pedestal", [0, 0.12, 0]);
  addPart(root, rboxGeo(0.68, 0.38, 0.82, 2, 0.04), mats.primary, "turret_housing", [0, 0.44, 0]);
  const bolts = Array.from({ length: 8 }, (_, i) => {
    const a = (i / 8) * Math.PI * 2;
    return { pos: [Math.cos(a) * 0.46, 0.25, Math.sin(a) * 0.46] };
  });
  root.add(buildInstancedCopies(cylGeo(0.025, 0.025, 0.04, 6), mats.accent, bolts, null, "turret_ring_bolts"));
  for (const s of [-1, 1]) {
    addPart(root, cylGeo(0.048, 0.062, 0.92, 16, [s * 0.16, 0.46, 0.72], [Math.PI * 0.5, 0, 0]), mats.secondary, `turret_barrel_${s}`);
    addPart(root, cylGeo(0.068, 0.056, 0.14, 14, [s * 0.16, 0.46, 1.2], [Math.PI * 0.5, 0, 0]), mats.accent, `muzzle_brake_${s}`);
  }
}

export function buildMachineryScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "machinery_scene";
  const root = new THREE.Group();
  root.name = `${cfg.archetype || "robotarm"}_root`;
  const arch = cfg.archetype || "robotarm";
  if (arch === "robotarm") buildRobotArm(root, mats);
  else if (arch === "engine" || arch === "turbine") buildEngineOrTurbine(root, mats, cfg);
  else if (arch === "gears") buildGearTrain(root, mats);
  else if (arch === "crane" || arch === "lathe") buildCraneOrLathe(root, mats, cfg);
  else buildTurretOrAstrolabe(root, mats, cfg);
  scene.add(root);
  return addStudioLights(scene);
}
