import { useMemo } from "react";
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Instance, Instances, Lightformer, OrbitControls } from "@react-three/drei";
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit } from "./detail/geom_kit";
import { buildMicroPbrMaps } from "./detail/micro_textures";

const G = makeGeomKit(THREE, mergeGeometries);

function buildEspressoMaterials() {
  const copperMaps = buildMicroPbrMaps(THREE, {
    preset: "tsuchime_copper", size: 2048, repeat: [6, 5], normalStrength: 4.0,
    primaryRgb: [0.88, 0.46, 0.26], secondaryRgb: [0.48, 0.20, 0.10],
    baseRoughness: 0.20, baseMetalness: 0.96, seed: 1801,
  });
  const hammeredCopper = new THREE.MeshPhysicalMaterial({
    name: "tsuchime_hand_hammered_boiler_copper",
    ...copperMaps, normalScale: new THREE.Vector2(1.32, 1.32),
    clearcoat: 0.32, clearcoatRoughness: 0.14,
  });

  const steelMaps = buildMicroPbrMaps(THREE, {
    preset: "cnc_billet_metal", size: 2048, repeat: [7, 7], normalStrength: 2.6,
    primaryRgb: [0.85, 0.88, 0.92], secondaryRgb: [0.58, 0.62, 0.68],
    baseRoughness: 0.18, baseMetalness: 0.98, seed: 1802,
  });
  const brushedStainless = new THREE.MeshPhysicalMaterial({
    name: "rotary_brushed_316l_e61_stainless",
    ...steelMaps, normalScale: new THREE.Vector2(0.95, 0.95),
    clearcoat: 0.4, clearcoatRoughness: 0.10,
  });

  const brassMaps = buildMicroPbrMaps(THREE, {
    preset: "guilloche_brass", size: 2048, repeat: [6, 6], normalStrength: 3.4,
    primaryRgb: [0.90, 0.71, 0.26], secondaryRgb: [0.50, 0.36, 0.10], accentRgb: [0.98, 0.86, 0.50],
    baseRoughness: 0.22, baseMetalness: 0.96, seed: 1803,
  });
  const machinedBrass = new THREE.MeshPhysicalMaterial({
    name: "knurled_italian_boiler_brass",
    ...brassMaps, normalScale: new THREE.Vector2(1.2, 1.2),
  });

  const dialMaps = buildMicroPbrMaps(THREE, {
    preset: "engraved_dial", size: 2048, repeat: [1, 1], normalStrength: 3.8,
    primaryRgb: [0.95, 0.92, 0.84], secondaryRgb: [0.10, 0.12, 0.15], accentRgb: [0.78, 0.16, 0.12],
    baseRoughness: 0.28, baseMetalness: 0.12, seed: 1804,
  });
  const manometerDial = new THREE.MeshStandardMaterial({
    name: "dual_scale_bar_manometer_dial",
    ...dialMaps, normalScale: new THREE.Vector2(1.25, 1.25),
  });

  const walnutMaps = buildMicroPbrMaps(THREE, {
    preset: "walnut_checkering", size: 2048, repeat: [7, 4], normalStrength: 3.6,
    primaryRgb: [0.38, 0.19, 0.09], secondaryRgb: [0.15, 0.06, 0.02],
    baseRoughness: 0.32, baseMetalness: 0.02, seed: 1805,
  });
  const turnedWalnut = new THREE.MeshPhysicalMaterial({
    name: "knurled_american_walnut_handles",
    ...walnutMaps, normalScale: new THREE.Vector2(1.2, 1.2),
    clearcoat: 0.55, clearcoatRoughness: 0.18,
  });

  const ceramicMaps = buildMicroPbrMaps(THREE, {
    preset: "raku_crackle_glaze", size: 2048, repeat: [4, 4], normalStrength: 3.4,
    primaryRgb: [0.88, 0.85, 0.79], secondaryRgb: [0.36, 0.31, 0.26],
    baseRoughness: 0.14, baseMetalness: 0.03, seed: 1806,
  });
  const stonewareCeramic = new THREE.MeshPhysicalMaterial({
    name: "speckled_crackle_stoneware_demitasse",
    ...ceramicMaps, normalScale: new THREE.Vector2(1.15, 1.15),
    clearcoat: 0.90, clearcoatRoughness: 0.07,
  });

  const cremaMaps = buildMicroPbrMaps(THREE, {
    preset: "damascus_steel", size: 1536, repeat: [3, 3], normalStrength: 2.2,
    primaryRgb: [0.64, 0.34, 0.12], secondaryRgb: [0.22, 0.09, 0.03], accentRgb: [0.84, 0.56, 0.24],
    baseRoughness: 0.36, baseMetalness: 0.02, seed: 1807,
  });
  const espressoCrema = new THREE.MeshPhysicalMaterial({
    name: "tiger_mottled_espresso_crema",
    ...cremaMaps, normalScale: new THREE.Vector2(0.85, 0.85),
    clearcoat: 0.65, clearcoatRoughness: 0.22,
  });

  const sightGlass = new THREE.MeshPhysicalMaterial({
    name: "borosilicate_manometer_and_sight_glass", color: "#eef9ff", roughness: 0.04, metalness: 0.0,
    transmission: 0.90, ior: 1.52, thickness: 0.05, attenuationColor: new THREE.Color("#cceeff"), attenuationDistance: 0.6,
  });

  const rubyPilot = new THREE.MeshStandardMaterial({
    name: "boiler_neon_indicator_jewel", color: "#ff5c2b", emissive: new THREE.Color("#ff3b14"), emissiveIntensity: 3.2, roughness: 0.15,
  });

  return { hammeredCopper, brushedStainless, machinedBrass, manometerDial, turnedWalnut, stonewareCeramic, espressoCrema, sightGlass, rubyPilot };
}

function buildEspressoGeometries() {
  const walnutParts: THREE.BufferGeometry[] = [
    G.box(1.76, 0.088, 1.72, [0, 0.068, 0.16]),
    ...[-0.72, 0.72].flatMap((sx) => [-0.58, 0.82].map((sz) => G.cyl(0.055, 0.048, 0.042, 24, [sx, 0.021, sz]))),
  ];

  const steelParts: THREE.BufferGeometry[] = [
    G.cyl(0.58, 0.64, 0.148, 64, [0, 0.182, -0.10]),
    G.box(0.86, 0.138, 0.62, [0, 0.174, 0.56]),
    G.box(0.80, 0.014, 0.56, [0, 0.246, 0.56]),
  ];
  for (let row = 0; row < 5; row += 1) {
    for (let col = 0; col < 11; col += 1) {
      steelParts.push(G.cyl(0.012, 0.012, 0.024, 12, [-0.32 + col * 0.064, 0.247, 0.38 + row * 0.088]));
    }
  }

  const copperParts: THREE.BufferGeometry[] = [
    G.lathe([
      [0.44, 0.24], [0.46, 0.30], [0.45, 1.18], [0.47, 1.22], [0.44, 1.26],
      [0.39, 1.44], [0.24, 1.58], [0.10, 1.64], [0.01, 1.65],
    ], 84, [0, 0, -0.10]),
  ];

  const brassParts: THREE.BufferGeometry[] = [
    G.ringBand(0.465, 0.055, 0.032, 72, [0, 0.276, -0.10]),
    G.ringBand(0.465, 0.048, 0.030, 72, [0, 0.88, -0.10]),
    G.ringBand(0.465, 0.052, 0.032, 72, [0, 1.22, -0.10]),
    G.lathe([[0.01, 1.64], [0.095, 1.64], [0.068, 1.72], [0.088, 1.79], [0.042, 1.88], [0.012, 1.96], [0.003, 2.00]], 48, [0, 0, -0.10]),
    G.cyl(0.055, 0.055, 0.17, 32, [-0.485, 0.98, 0.08], [0, 0, Math.PI * 0.5]),
    G.cyl(0.055, 0.055, 0.17, 32, [-0.485, 0.54, 0.08], [0, 0, Math.PI * 0.5]),
    G.ringBand(0.136, 0.054, 0.026, 56, [0.35, 1.05, 0.31], [Math.PI * 0.5, -0.35, 0]),
    G.tube([[0.22, 1.05, 0.18], [0.35, 1.05, 0.28]], 16, 0.024, 14, false),
    G.box(0.008, 0.092, 0.006, [0.365, 1.072, 0.326], [0, -0.35, -0.62]),
  ];

  const glassParts: THREE.BufferGeometry[] = [
    G.cyl(0.026, 0.026, 0.44, 28, [-0.51, 0.76, 0.08]),
    G.cyl(0.124, 0.124, 0.012, 48, [0.36, 1.05, 0.336], [Math.PI * 0.5, -0.35, 0]),
  ];
  for (let g = 0; g < 4; g += 1) {
    const ga = (g / 4) * Math.PI * 2;
    brassParts.push(G.cyl(0.006, 0.006, 0.44, 10, [-0.51 + Math.cos(ga) * 0.042, 0.76, 0.08 + Math.sin(ga) * 0.042]));
  }

  const dialFace = G.cyl(0.128, 0.128, 0.012, 56, [0.35, 1.05, 0.3125], [Math.PI * 0.5, -0.35, 0]);

  const gz = 0.58, gy = 0.88;
  steelParts.push(
    G.box(0.22, 0.20, 0.38, [0, gy, 0.34]),
    G.lathe([
      [0.08, gy - 0.18], [0.135, gy - 0.18], [0.142, gy - 0.06], [0.118, gy + 0.04],
      [0.132, gy + 0.16], [0.105, gy + 0.26], [0.01, gy + 0.26],
    ], 56, [0, 0, gz]),
    G.cyl(0.056, 0.064, 0.24, 36, [0, gy + 0.36, gz]),
    G.cyl(0.020, 0.020, 0.62, 20, [0, gy + 0.64, gz + 0.20], [1.12, 0, 0]),
  );
  walnutParts.push(
    G.lathe([[0.01, 0], [0.028, 0.02], [0.042, 0.12], [0.036, 0.24], [0.045, 0.28], [0.01, 0.30]], 36, [0, gy + 0.76, gz + 0.45], [1.12, 0, 0]),
  );

  brassParts.push(
    G.lathe([[0.088, 0], [0.128, 0], [0.134, 0.085], [0.118, 0.085], [0.114, 0.02], [0.088, 0.02]], 56, [0, gy - 0.246, gz]),
    G.cyl(0.032, 0.036, 0.08, 24, [0, gy - 0.21, gz + 0.15], [Math.PI * 0.5, 0, 0]),
  );
  steelParts.push(
    G.cyl(0.112, 0.105, 0.055, 48, [0, gy - 0.225, gz]),
    G.cyl(0.022, 0.022, 0.11, 20, [0, gy - 0.21, gz + 0.22], [Math.PI * 0.5, 0, 0]),
  );
  walnutParts.push(
    G.lathe([[0.01, 0], [0.026, 0.02], [0.044, 0.14], [0.048, 0.28], [0.032, 0.32], [0.01, 0.33]], 40, [0, gy - 0.21, gz + 0.27], [Math.PI * 0.5 + 0.08, 0, 0]),
  );

  for (const s of [-1, 1]) {
    brassParts.push(
      G.cyl(0.038, 0.042, 0.132, 24, [s * 0.34, 0.96, 0.175], [Math.PI * 0.5, s * 0.35, 0]),
      G.cyl(0.052, 0.052, 0.028, 8, [s * 0.38, 0.96, 0.25], [Math.PI * 0.5, s * 0.35, 0]),
    );
    steelParts.push(
      G.tube([
        [s * 0.35, 0.93, 0.20],
        [s * 0.44, 0.72, 0.28],
        [s * 0.40, 0.46, 0.36],
        [s * 0.43, 0.36, 0.40],
      ], 32, 0.014, 14, false),
      G.cyl(0.022, 0.016, 0.055, 18, [s * 0.43, 0.35, 0.40]),
    );
  }

  const cupY = 0.254, cupZ = gz;
  const ceramicParts = [
    G.lathe([[0.05, cupY - 0.004], [0.10, cupY - 0.004], [0.145, cupY + 0.008], [0.185, cupY + 0.028], [0.19, cupY + 0.036], [0.135, cupY + 0.014], [0.01, cupY + 0.014]], 56, [0, 0, cupZ]),
    G.lathe([
      [0.01, cupY + 0.012], [0.075, cupY + 0.012], [0.118, cupY + 0.11], [0.128, cupY + 0.21],
      [0.114, cupY + 0.21], [0.102, cupY + 0.11], [0.01, cupY + 0.035],
    ], 56, [0, 0, cupZ]),
    G.xform(new THREE.TorusGeometry(0.052, 0.014, 16, 32, Math.PI * 1.15), [0.125, cupY + 0.13, cupZ], [0, 0, -Math.PI * 0.55]),
  ];
  const cremaGeo = G.weld([
    G.cyl(0.108, 0.104, 0.016, 48, [0, cupY + 0.175, cupZ]),
    G.cyl(0.008, 0.012, 0.21, 16, [0, 0.530, cupZ]),
  ]);

  const pilotGeo = G.xform(new THREE.SphereGeometry(0.026, 18, 14), [-0.23, 1.16, 0.29]);

  const rivets: [number, number, number][] = [];
  for (let i = 0; i < 28; i += 1) {
    const a = (i / 28) * Math.PI * 2;
    rivets.push([Math.cos(a) * 0.481, 0.88, -0.10 + Math.sin(a) * 0.481]);
    rivets.push([Math.cos(a) * 0.481, 1.22, -0.10 + Math.sin(a) * 0.481]);
  }

  return {
    copper: G.weld(copperParts),
    steel: G.weld(steelParts),
    brass: G.weld(brassParts),
    dialFace,
    walnut: G.weld(walnutParts),
    ceramic: G.weld(ceramicParts),
    cremaGeo,
    glass: G.weld(glassParts),
    pilotGeo,
    rivets,
  };
}

function ArtisanalEspressoStation() {
  const mats = useMemo(() => buildEspressoMaterials(), []);
  const geos = useMemo(() => buildEspressoGeometries(), []);

  return (
    <group name="artisanal_espresso_grouphead_station_root">
      <mesh name="barista_walnut_base_and_handles" geometry={geos.walnut} material={mats.turnedWalnut} castShadow receiveShadow />
      <mesh name="tsuchime_hammered_copper_boiler" geometry={geos.copper} material={mats.hammeredCopper} castShadow receiveShadow />
      <mesh name="brushed_316l_e61_grouphead_and_tray" geometry={geos.steel} material={mats.brushedStainless} castShadow receiveShadow />
      <mesh name="knurled_brass_boiler_fittings" geometry={geos.brass} material={mats.machinedBrass} castShadow />
      <mesh name="precision_bar_manometer_dial" geometry={geos.dialFace} material={mats.manometerDial} />
      <mesh name="borosilicate_sight_and_dial_glass" geometry={geos.glass} material={mats.sightGlass} />
      <mesh name="crackle_stoneware_demitasse" geometry={geos.ceramic} material={mats.stonewareCeramic} castShadow />
      <mesh name="tiger_espresso_crema_extraction" geometry={geos.cremaGeo} material={mats.espressoCrema} />
      <mesh name="boiler_pilot_jewel" geometry={geos.pilotGeo} material={mats.rubyPilot} />
      <Instances name="copper_boiler_band_rivets" limit={geos.rivets.length} material={mats.machinedBrass}>
        <sphereGeometry args={[0.012, 12, 10]} />
        {geos.rivets.map((pos, idx) => (
          <Instance key={idx} position={pos} />
        ))}
      </Instances>
    </group>
  );
}

export default function ArtisanalEspressoGroupheadStationCanvas() {
  return (
    <Canvas shadows dpr={[1, 2]} camera={{ position: [2.1, 1.65, 2.45], fov: 37 }}>
      <color attach="background" args={["#15171e"]} />
      <ambientLight intensity={0.5} />
      <directionalLight position={[4, 7, 5]} intensity={2.7} castShadow />
      <directionalLight position={[-4, 3, -2]} intensity={1.1} color="#9bc2ff" />
      <Environment resolution={256}>
        <Lightformer intensity={2.6} position={[0, 5, 3]} scale={[5, 2, 1]} />
        <Lightformer intensity={1.7} color="#ffbf80" position={[-3, 2, 2]} scale={[3, 2, 1]} />
      </Environment>
      <ArtisanalEspressoStation />
      <ContactShadows position={[0, 0.002, 0]} opacity={0.5} scale={6} blur={2.0} />
      <OrbitControls target={[0, 0.95, 0.05]} />
    </Canvas>
  );
}
