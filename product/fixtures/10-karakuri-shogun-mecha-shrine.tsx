import { useMemo } from "react";
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Instance, Instances, Lightformer, OrbitControls, TransformControls } from "@react-three/drei";
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit } from "./detail/geom_kit";
import { buildMicroPbrMaps } from "./detail/micro_textures";

const G = makeGeomKit(THREE, mergeGeometries);

function curvedArmorLame(width: number, height: number, arcRad: number, arcAngle: number, thick: number, segs = 36): THREE.BufferGeometry {
  const pts: [number, number][] = [];
  for (let i = 0; i <= segs; i += 1) {
    const a = -arcAngle * 0.5 + (arcAngle * i) / segs;
    pts.push([Math.sin(a) * arcRad, Math.cos(a) * arcRad - arcRad]);
  }
  for (let i = segs; i >= 0; i -= 1) {
    const a = -arcAngle * 0.5 + (arcAngle * i) / segs;
    pts.push([Math.sin(a) * (arcRad - thick), Math.cos(a) * (arcRad - thick) - arcRad]);
  }
  const g = G.extrudePoly(pts, [], height, Math.min(0.004, thick * 0.22), 5).rotateX(Math.PI * 0.5);
  return g.scale(width / Math.max(0.02, 2 * Math.sin(arcAngle * 0.5) * arcRad), 1, 1);
}

function buildShogunMaterials() {
  const crimsonMaps = buildMicroPbrMaps(THREE, {
    preset: "baroque_acanthus", size: 1536, repeat: [5, 5], normalStrength: 2.8,
    primaryRgb: [0.54, 0.05, 0.07], secondaryRgb: [0.18, 0.02, 0.03], accentRgb: [0.84, 0.58, 0.16],
    baseRoughness: 0.16, baseMetalness: 0.24, seed: 1101,
  });
  const crimsonArmor = new THREE.MeshPhysicalMaterial({
    name: "urushi_makie_crimson_lacquer",
    ...crimsonMaps, normalScale: new THREE.Vector2(1.05, 1.05),
    clearcoat: 0.94, clearcoatRoughness: 0.07, ior: 1.55,
  });

  const obsidianMaps = buildMicroPbrMaps(THREE, {
    preset: "cnc_billet_metal", size: 1536, repeat: [7, 7], normalStrength: 2.4,
    primaryRgb: [0.08, 0.09, 0.12], secondaryRgb: [0.03, 0.04, 0.06],
    baseRoughness: 0.24, baseMetalness: 0.65, seed: 1102,
  });
  const obsidianArmor = new THREE.MeshPhysicalMaterial({
    name: "kuro_lacquered_titanium",
    ...obsidianMaps, normalScale: new THREE.Vector2(0.95, 0.95),
    clearcoat: 0.86, clearcoatRoughness: 0.10,
  });

  const odoshiMaps = buildMicroPbrMaps(THREE, {
    preset: "woven_odoshi_silk", size: 2048, repeat: [8, 8], normalStrength: 4.0,
    primaryRgb: [0.12, 0.26, 0.58], secondaryRgb: [0.04, 0.08, 0.20], accentRgb: [0.86, 0.66, 0.20],
    baseRoughness: 0.54, baseMetalness: 0.12, seed: 1103,
  });
  const silkOdoshi = new THREE.MeshPhysicalMaterial({
    name: "kon_ito_odoshi_silk_braid",
    ...odoshiMaps, normalScale: new THREE.Vector2(1.35, 1.35),
    sheen: 0.85, sheenRoughness: 0.34, sheenColor: new THREE.Color("#79a4ff"),
  });

  const goldMaps = buildMicroPbrMaps(THREE, {
    preset: "guilloche_brass", size: 2048, repeat: [6, 6], normalStrength: 3.4,
    primaryRgb: [0.94, 0.75, 0.26], secondaryRgb: [0.56, 0.39, 0.10], accentRgb: [1.0, 0.89, 0.54],
    baseRoughness: 0.20, baseMetalness: 0.97, seed: 1104,
  });
  const gildedBrass = new THREE.MeshPhysicalMaterial({
    name: "chased_shogun_gilded_brass",
    ...goldMaps, normalScale: new THREE.Vector2(1.2, 1.2),
    clearcoat: 0.34, clearcoatRoughness: 0.16,
  });

  const carbonMaps = buildMicroPbrMaps(THREE, {
    preset: "ballistic_ripstop", size: 1536, repeat: [10, 10], normalStrength: 3.2,
    primaryRgb: [0.15, 0.17, 0.20], secondaryRgb: [0.06, 0.07, 0.09],
    baseRoughness: 0.38, baseMetalness: 0.42, seed: 1105,
  });
  const actuatorFrame = new THREE.MeshPhysicalMaterial({
    name: "braided_carbon_actuator_weave",
    ...carbonMaps, normalScale: new THREE.Vector2(1.15, 1.15),
  });

  const damascusMaps = buildMicroPbrMaps(THREE, {
    preset: "damascus_steel", size: 2048, repeat: [9, 3], normalStrength: 3.6,
    primaryRgb: [0.76, 0.82, 0.89], secondaryRgb: [0.34, 0.39, 0.46], accentRgb: [0.96, 0.98, 1.0],
    baseRoughness: 0.16, baseMetalness: 0.98, seed: 1106,
  });
  const katanaSteel = new THREE.MeshPhysicalMaterial({
    name: "tamahagane_folded_damascus_blade",
    ...damascusMaps, normalScale: new THREE.Vector2(1.25, 1.25),
    clearcoat: 0.45, clearcoatRoughness: 0.08,
  });

  const stoneMaps = buildMicroPbrMaps(THREE, {
    preset: "chiselled_limestone", size: 1536, repeat: [4, 4], normalStrength: 2.5,
    primaryRgb: [0.27, 0.29, 0.33], secondaryRgb: [0.13, 0.14, 0.17],
    baseRoughness: 0.78, baseMetalness: 0.03, seed: 1107,
  });
  const basaltStone = new THREE.MeshStandardMaterial({
    name: "chiselled_basalt_shrine_masonry",
    ...stoneMaps, normalScale: new THREE.Vector2(1.0, 1.0),
  });

  const vermilionMaps = buildMicroPbrMaps(THREE, {
    preset: "juniper_bark", size: 1536, repeat: [5, 5], normalStrength: 2.2,
    primaryRgb: [0.76, 0.15, 0.08], secondaryRgb: [0.45, 0.07, 0.04],
    baseRoughness: 0.30, baseMetalness: 0.06, seed: 1108,
  });
  const toriiWood = new THREE.MeshPhysicalMaterial({
    name: "lacquered_hinoki_torii_timber",
    ...vermilionMaps, normalScale: new THREE.Vector2(0.85, 0.85),
    clearcoat: 0.76, clearcoatRoughness: 0.14,
  });

  const thrusterTi = new THREE.MeshPhysicalMaterial({
    name: "heat_blued_titanium_thruster", color: "#8ba6c9", roughness: 0.20, metalness: 0.98,
    iridescence: 0.92, iridescenceIOR: 1.42, iridescenceThicknessRange: [160, 520],
  });
  const reactorGlass = new THREE.MeshPhysicalMaterial({
    name: "quartz_reactor_containment", color: "#e8fbff", roughness: 0.04, metalness: 0.0,
    transmission: 0.90, ior: 1.54, thickness: 0.18, attenuationColor: new THREE.Color("#63e6ff"), attenuationDistance: 0.42,
  });
  const plasmaEmissive = new THREE.MeshStandardMaterial({
    name: "cyan_karakuri_plasma", color: "#7ff4ff", emissive: new THREE.Color("#19d8ff"), emissiveIntensity: 3.4, roughness: 0.18,
  });
  const hiddenMat = new THREE.MeshStandardMaterial({ name: "diagnostic_cutaway_ghost", color: "#ff00ff" });
  hiddenMat.visible = false;

  return { crimsonArmor, obsidianArmor, silkOdoshi, gildedBrass, actuatorFrame, katanaSteel, basaltStone, toriiWood, thrusterTi, reactorGlass, plasmaEmissive, hiddenMat };
}

function buildShogunGeometries() {
  const shrineStone = G.weld([
    G.cyl(1.88, 2.02, 0.16, 12, [0, 0.08, 0]),
    G.cyl(1.66, 1.78, 0.14, 12, [0, 0.215, 0]),
    G.cyl(1.44, 1.52, 0.095, 24, [0, 0.315, 0]),
    ...[-1.34, 1.34].flatMap((sx) => [
      G.lathe([[0.01, 0.22], [0.23, 0.22], [0.25, 0.36], [0.19, 0.48], [0.17, 0.56], [0.01, 0.56]], 32, [sx, 0, -0.58]),
      G.lathe([[0.01, 0.17], [0.21, 0.17], [0.15, 0.30], [0.13, 0.66], [0.23, 0.72], [0.23, 0.76], [0.01, 0.76]], 24, [sx * 0.94, 0, 0.88]),
      G.lathe([[0.01, 0.92], [0.28, 0.92], [0.18, 1.07], [0.07, 1.16], [0.01, 1.22]], 8, [sx * 0.94, 0, 0.88]),
      ...[0, 1, 2, 3].map((p) => {
        const a = (p / 4) * Math.PI * 2 + Math.PI * 0.25;
        return G.cyl(0.022, 0.022, 0.24, 10, [sx * 0.94 + Math.cos(a) * 0.13, 0.85, 0.88 + Math.sin(a) * 0.13]);
      }),
    ]),
  ]);

  const toriiTimber = G.weld([
    ...[-1.34, 1.34].map((sx) => G.cyl(0.125, 0.148, 2.74, 32, [sx, 1.92, -0.58])),
    G.box(3.16, 0.14, 0.18, [0, 2.86, -0.58]),
    G.extrudePoly([[-1.82, 0], [1.82, 0], [1.96, 0.18], [1.62, 0.23], [0, 0.15], [-1.62, 0.23], [-1.96, 0.18]], [], 0.26, 0.016, 6).translate(0, 3.22, -0.58),
    G.box(0.24, 0.38, 0.16, [0, 3.04, -0.58]),
    G.tube([[1.34, 2.38, -0.58], [1.14, 2.40, -0.22], [0.92, 2.26, 0.18]], 28, 0.028, 12, false),
  ]);

  const crimson = [
    G.xform(curvedArmorLame(0.84, 0.56, 0.56, 1.56, 0.068, 38), [0, 1.72, 0.28]),
    G.xform(curvedArmorLame(0.78, 0.52, 0.52, 1.44, 0.060, 34), [0, 1.73, -0.24], [0, Math.PI, 0]),
    G.lathe([[0.01, 2.22], [0.27, 2.22], [0.285, 2.34], [0.245, 2.49], [0.145, 2.60], [0.045, 2.65], [0.01, 2.65]], 44, [0, 0, 0.02]),
  ];
  const silk = [
    G.tube([[-0.82, 2.86, -0.46], [-0.42, 2.75, -0.45], [0, 2.72, -0.45], [0.42, 2.75, -0.45], [0.82, 2.86, -0.46]], 44, 0.036, 14, false),
  ];
  const obsidian = [
    G.box(0.46, 0.25, 0.38, [0, 1.30, 0.02]),
    G.xform(curvedArmorLame(0.28, 0.18, 0.20, 1.5, 0.032, 28), [0, 2.20, 0.18]),
  ];
  const frame = [
    G.cyl(0.22, 0.25, 0.42, 32, [0, 1.44, 0.01]),
    G.cyl(0.11, 0.13, 0.28, 24, [0, 2.10, 0.02]),
  ];
  const gold = [
    G.ringBand(0.21, 0.036, 0.032, 64, [0, 1.74, 0.295], [Math.PI * 0.5, 0, 0]),
    G.cyl(0.16, 0.16, 0.024, 48, [0, 1.74, 0.288], [Math.PI * 0.5, 0, 0]),
    ...[-1, 1].map((s) =>
      G.xform(
        G.extrudePoly([[0, 0], [s * 0.09, 0.10], [s * 0.28, 0.30], [s * 0.40, 0.56], [s * 0.32, 0.58], [s * 0.19, 0.34], [s * 0.04, 0.15]], [], 0.022, 0.004, 6),
        [s * 0.04, 2.38, 0.27], [-0.14, s * -0.15, 0],
      ),
    ),
    G.ringBand(0.105, 0.034, 0.028, 48, [0, 2.41, 0.275], [Math.PI * 0.5, 0, 0]),
  ];

  for (let r = 0; r < 24; r += 1) {
    const a = (r / 24) * Math.PI * 2;
    gold.push(G.tube([
      [Math.cos(a) * 0.276, 2.24, 0.02 + Math.sin(a) * 0.276],
      [Math.cos(a) * 0.242, 2.46, 0.02 + Math.sin(a) * 0.242],
      [Math.cos(a) * 0.065, 2.63, 0.02 + Math.sin(a) * 0.065],
    ], 18, 0.0075, 8, false));
  }
  for (let t = 0; t < 5; t += 1) {
    crimson.push(G.xform(curvedArmorLame(0.56 + t * 0.03, 0.052, 0.31 + t * 0.014, 1.95, 0.022, 28), [0, 2.23 - t * 0.046, -0.05 - t * 0.006], [0.22 + t * 0.05, Math.PI, 0]));
    silk.push(G.ringBand(0.285 + t * 0.015, 0.018, 0.018, 40, [0, 2.215 - t * 0.046, -0.03]));
  }

  for (let k = 0; k < 6; k += 1) {
    const ka = ((k - 2.5) / 5) * Math.PI * 1.45;
    for (let row = 0; row < 4; row += 1) {
      const target = row % 2 === 0 ? crimson : obsidian;
      target.push(G.xform(curvedArmorLame(0.27, 0.095, 0.36, 0.78, 0.028, 20), [Math.sin(ka) * (0.37 + row * 0.026), 1.18 - row * 0.086, Math.cos(ka) * (0.35 + row * 0.026)], [0.24 + row * 0.06, ka, 0]));
      silk.push(G.xform(new THREE.BoxGeometry(0.18, 0.1175 - row * 0.0009, 0.088).translate(0, row * 0.00045 - 0.00625, 0), [Math.sin(ka) * (0.355 + row * 0.026), 1.20 - row * 0.086, Math.cos(ka) * (0.335 + row * 0.026)], [0.24 + row * 0.06, ka, 0]));
    }
  }

  for (const s of [-1, 1]) {
    frame.push(
      G.cyl(0.088, 0.088, 0.24, 24, [s * 0.52, 1.94, 0.02], [0, 0, Math.PI * 0.5]),
      G.cyl(0.076, 0.068, 0.38, 24, [s * 0.62, 1.66, 0.04], [0.16, 0, s * -0.15]),
      G.xform(new THREE.SphereGeometry(0.084, 24, 18), [s * 0.68, 1.45, 0.10]),
      G.cyl(0.064, 0.056, 0.42, 24, [s * 0.72, 1.25, 0.23], [0.55, 0, s * -0.08]),
      G.box(0.12, 0.15, 0.15, [s * 0.715, 1.13, 0.295], [0.55, 0, 0]),
      G.xform(new THREE.SphereGeometry(0.115, 24, 18), [s * 0.27, 1.18, 0.02]),
      G.cyl(0.105, 0.088, 0.44, 26, [s * 0.31, 0.94, 0.05], [-0.10, 0, s * -0.06]),
      G.xform(new THREE.SphereGeometry(0.098, 24, 18), [s * 0.33, 0.70, 0.08]),
      G.cyl(0.088, 0.072, 0.42, 26, [s * 0.34, 0.49, 0.03], [0.10, 0, 0]),
      G.helicalCoil([s * 0.22, 0.80, -0.08], [s * 0.24, 1.10, -0.06], 7, 0.032, 0.007, 64),
    );
    for (let sl = 0; sl < 6; sl += 1) {
      crimson.push(G.xform(curvedArmorLame(0.38, 0.086, 0.32, 1.32, 0.028, 22), [s * (0.58 + sl * 0.026), 2.04 - sl * 0.072, 0.02], [0.06 * sl, s * (Math.PI * 0.5), s * -0.30]));
      silk.push(G.box(0.115, 0.070, 0.216 - sl * 0.006, [s * (0.532 + sl * 0.026), 2.04 - sl * 0.072, 0.02], [0, 0, s * -0.30]));
    }
    obsidian.push(
      G.xform(curvedArmorLame(0.19, 0.34, 0.15, 1.75, 0.032, 24), [s * 0.74, 1.27, 0.24], [0.55, s * 0.3, 0]),
      G.xform(curvedArmorLame(0.25, 0.42, 0.20, 1.65, 0.036, 26), [s * 0.35, 0.52, 0.12]),
      G.extrudePoly([[-0.12, 0], [0.12, 0], [0.14, 0.08], [0.09, 0.15], [-0.09, 0.15], [-0.14, 0.08]], [], 0.35, 0.012, 5).translate(s * 0.34, 0.34, 0.07),
    );
    gold.push(G.box(0.09, 0.15, 0.065, [s * 0.34, 0.71, 0.175]));
  }

  const blades: THREE.BufferGeometry[] = [];
  for (const [ang, sideX] of [[0.42, -1], [-0.42, 1]] as const) {
    const curvePts: number[][] = [];
    for (let i = 0; i <= 28; i += 1) {
      const t = i / 28;
      curvePts.push([sideX * (0.20 + t * 0.72), 1.56 + t * 1.30 + t * t * 0.18, -0.38 - t * 0.12]);
    }
    blades.push(G.xform(G.tube(curvePts, 48, 0.026, 8, false), [0, 0, 0], [0, 0, 0], [0.34, 1.0, 1.15]));
    gold.push(G.cyl(0.088, 0.088, 0.018, 28, [sideX * 0.22, 1.58, -0.38], [0.2, 0, ang]));
    silk.push(G.cyl(0.028, 0.026, 0.32, 18, [sideX * 0.12, 1.42, -0.35], [0, 0, -ang * 0.82]));
  }

  obsidian.push(G.box(0.56, 0.51, 0.26, [0, 1.775, -0.34]));
  const thrusters = G.weld([-0.22, 0.22].flatMap((tx) => [1.92, 1.60].map((ty) =>
    G.lathe([[0.036, 0], [0.066, -0.04], [0.098, -0.14], [0.112, -0.20], [0.096, -0.20], [0.062, -0.06], [0.032, 0]], 36, [tx, ty, -0.46], [-0.72, 0, 0]),
  )));

  const reactorMulti = G.cyl(0.135, 0.135, 0.18, 48, [0, 1.74, 0.19], [Math.PI * 0.5, 0, 0]);
  reactorMulti.clearGroups();
  const totalIdx = reactorMulti.index ? reactorMulti.index.count : reactorMulti.attributes.position.count;
  const sideEnd = Math.floor((totalIdx * 0.66) / 3) * 3;
  reactorMulti.addGroup(0, sideEnd, 0);
  reactorMulti.addGroup(sideEnd, totalIdx - sideEnd, 1);

  const plasma = G.weld([
    G.xform(new THREE.OctahedronGeometry(0.092, 3), [0, 1.74, 0.19]),
    G.cyl(0.014, 0.014, 0.28, 12, [0, 1.74, 0.19]),
    G.cyl(0.014, 0.014, 0.28, 12, [0, 1.74, 0.19], [0, 0, Math.PI * 0.5]),
    G.box(0.18, 0.026, 0.036, [0, 2.34, 0.232]),
    ...[-1.34, 1.34].map((sx) => G.xform(new THREE.SphereGeometry(0.064, 20, 16), [sx * 0.94, 0.80, 0.88])),
  ]);

  const studPositions: [number, number, number][] = [];
  for (let i = 0; i < 36; i += 1) {
    const a = (i / 36) * Math.PI * 2;
    studPositions.push([Math.cos(a) * 1.41, 0.354, Math.sin(a) * 1.41]);
  }
  for (let r = 0; r < 24; r += 1) {
    const a = (r / 24) * Math.PI * 2;
    studPositions.push([Math.cos(a) * 0.274, 2.26, 0.02 + Math.sin(a) * 0.274]);
  }

  return {
    shrineStone, toriiTimber,
    crimson: G.weld(crimson), obsidian: G.weld(obsidian), silk: G.weld(silk),
    frame: G.weld(frame), gold: G.weld(gold), blades: G.weld(blades),
    thrusters, reactorMulti, plasma, studPositions,
  };
}

function ShogunShrineScene() {
  const mats = useMemo(() => buildShogunMaterials(), []);
  const geos = useMemo(() => buildShogunGeometries(), []);

  return (
    <group name="karakuri_shogun_shrine_root">
      <mesh name="shrine_basalt_plinth_and_lanterns" geometry={geos.shrineStone} material={mats.basaltStone} castShadow receiveShadow />
      <mesh name="shrine_vermilion_torii_gate" geometry={geos.toriiTimber} material={mats.toriiWood} castShadow receiveShadow />
      <group name="karakuri_shogun_mecha">
        <mesh name="shogun_makie_crimson_armor" geometry={geos.crimson} material={mats.crimsonArmor} castShadow receiveShadow />
        <mesh name="shogun_obsidian_subarmor" geometry={geos.obsidian} material={mats.obsidianArmor} castShadow receiveShadow />
        <mesh name="shogun_woven_silk_odoshi" geometry={geos.silk} material={mats.silkOdoshi} castShadow />
        <mesh name="shogun_carbon_actuator_frame" geometry={geos.frame} material={mats.actuatorFrame} castShadow />
        <mesh name="shogun_chased_gilded_crests" geometry={geos.gold} material={mats.gildedBrass} castShadow />
        <mesh name="shogun_twin_damascus_odachi" geometry={geos.blades} material={mats.katanaSteel} castShadow />
        <mesh name="shogun_cryo_thruster_bells" geometry={geos.thrusters} material={mats.thrusterTi} castShadow />
        <mesh name="shogun_reactor_containment_sleeve" geometry={geos.reactorMulti} material={[mats.reactorGlass, mats.hiddenMat]} />
        <mesh name="shogun_plasma_core_and_optics" geometry={geos.plasma} material={mats.plasmaEmissive} />
      </group>
      <Instances name="gilded_rivet_studs" limit={geos.studPositions.length} material={mats.gildedBrass}>
        <sphereGeometry args={[0.017, 14, 10]} />
        {geos.studPositions.map((pos, idx) => (
          <Instance key={idx} position={pos} />
        ))}
      </Instances>
      <TransformControls position={[0.92, 2.26, 0.18]} size={0.45}>
        <group name="tethered_calibration_kami_drone">
          <mesh name="kami_drone_gimbal_ring" material={mats.gildedBrass}>
            <torusGeometry args={[0.14, 0.020, 18, 48]} />
          </mesh>
          <mesh name="kami_drone_gimbal_spindle" material={mats.gildedBrass}>
            <cylinderGeometry args={[0.012, 0.012, 0.30, 12]} />
          </mesh>
          <mesh name="kami_drone_core" material={mats.plasmaEmissive}>
            <octahedronGeometry args={[0.075, 2]} />
          </mesh>
        </group>
      </TransformControls>
    </group>
  );
}

export default function KarakuriShogunMechaShrineCanvas() {
  return (
    <Canvas shadows dpr={[1, 2]} camera={{ position: [3.1, 2.3, 3.8], fov: 38 }}>
      <color attach="background" args={["#12151e"]} />
      <ambientLight intensity={0.48} />
      <directionalLight position={[5, 8, 5]} intensity={2.7} castShadow />
      <directionalLight position={[-4, 3, -3]} intensity={1.0} color="#7ea8ff" />
      <Environment resolution={256}>
        <Lightformer intensity={2.6} position={[0, 5, 3]} scale={[6, 2, 1]} />
        <Lightformer intensity={1.6} color="#ff9658" position={[-4, 2, -2]} scale={[4, 3, 1]} />
      </Environment>
      <ShogunShrineScene />
      <ContactShadows position={[0, 0.002, 0]} opacity={0.5} scale={9} blur={2.0} />
      <OrbitControls target={[0, 1.65, 0]} />
    </Canvas>
  );
}
