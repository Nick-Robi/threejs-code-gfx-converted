import { useMemo } from "react";
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Instance, Instances, Lightformer, OrbitControls } from "@react-three/drei";
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit, mulberry32, tileFbm2D } from "./detail/geom_kit";
import { buildMicroPbrMaps } from "./detail/micro_textures";

const G = makeGeomKit(THREE, mergeGeometries);

function buildBonsaiMaterials() {
  const potMaps = buildMicroPbrMaps(THREE, {
    preset: "raku_crackle_glaze", size: 2048, repeat: [5, 3], normalStrength: 3.6,
    primaryRgb: [0.36, 0.56, 0.50], secondaryRgb: [0.12, 0.14, 0.11],
    baseRoughness: 0.16, baseMetalness: 0.04, seed: 1501,
  });
  const celadonPot = new THREE.MeshPhysicalMaterial({
    name: "celadon_crackle_raku_bonsai_pot",
    ...potMaps, normalScale: new THREE.Vector2(1.25, 1.25),
    clearcoat: 0.88, clearcoatRoughness: 0.09, ior: 1.53,
  });

  const standMaps = buildMicroPbrMaps(THREE, {
    preset: "walnut_checkering", size: 1536, repeat: [6, 6], normalStrength: 2.6,
    primaryRgb: [0.26, 0.13, 0.07], secondaryRgb: [0.10, 0.04, 0.02],
    baseRoughness: 0.34, baseMetalness: 0.02, seed: 1502,
  });
  const rosewoodStand = new THREE.MeshPhysicalMaterial({
    name: "carved_shitan_display_stand",
    ...standMaps, normalScale: new THREE.Vector2(0.9, 0.9),
    clearcoat: 0.62, clearcoatRoughness: 0.18,
  });

  const barkMaps = buildMicroPbrMaps(THREE, {
    preset: "juniper_bark", size: 2048, repeat: [4, 8], normalStrength: 4.4,
    primaryRgb: [0.44, 0.25, 0.16], secondaryRgb: [0.17, 0.09, 0.05],
    baseRoughness: 0.82, baseMetalness: 0.01, seed: 1503,
  });
  const liveBark = new THREE.MeshStandardMaterial({
    name: "itoigawa_peeling_juniper_bark",
    ...barkMaps, normalScale: new THREE.Vector2(1.42, 1.42),
  });

  const shariMaps = buildMicroPbrMaps(THREE, {
    preset: "juniper_bark", size: 2048, repeat: [5, 10], normalStrength: 3.8,
    primaryRgb: [0.86, 0.82, 0.73], secondaryRgb: [0.52, 0.47, 0.39],
    baseRoughness: 0.74, baseMetalness: 0.01, seed: 1504,
  });
  const deadwoodShari = new THREE.MeshStandardMaterial({
    name: "bleached_jin_shari_deadwood",
    ...shariMaps, normalScale: new THREE.Vector2(1.3, 1.3),
  });

  const foliageMaps = buildMicroPbrMaps(THREE, {
    preset: "reptile_scales", size: 1536, repeat: [6, 6], normalStrength: 3.6,
    primaryRgb: [0.17, 0.42, 0.21], secondaryRgb: [0.06, 0.18, 0.09], accentRgb: [0.34, 0.64, 0.28],
    baseRoughness: 0.56, baseMetalness: 0.02, seed: 1505,
  });
  const juniperNeedles = new THREE.MeshPhysicalMaterial({
    name: "itoigawa_scale_foliage_needles",
    ...foliageMaps, normalScale: new THREE.Vector2(1.25, 1.25),
    sheen: 0.45, sheenRoughness: 0.55, sheenColor: new THREE.Color("#8be27b"),
  });

  const mossMaps = buildMicroPbrMaps(THREE, {
    preset: "pebbled_leather", size: 1536, repeat: [10, 10], normalStrength: 3.8,
    primaryRgb: [0.24, 0.48, 0.16], secondaryRgb: [0.14, 0.22, 0.08],
    baseRoughness: 0.88, baseMetalness: 0.01, seed: 1506,
  });
  const velvetMoss = new THREE.MeshPhysicalMaterial({
    name: "kyoto_velvet_soil_moss",
    ...mossMaps, normalScale: new THREE.Vector2(1.3, 1.3),
    sheen: 0.7, sheenRoughness: 0.7, sheenColor: new THREE.Color("#9fe868"),
  });

  const stoneMaps = buildMicroPbrMaps(THREE, {
    preset: "volcanic_basalt", size: 1536, repeat: [5, 5], normalStrength: 4.0,
    primaryRgb: [0.44, 0.45, 0.47], secondaryRgb: [0.16, 0.17, 0.19],
    baseRoughness: 0.86, baseMetalness: 0.03, seed: 1507,
  });
  const volcanicRock = new THREE.MeshStandardMaterial({
    name: "ishizuki_granite_and_akadama",
    ...stoneMaps, normalScale: new THREE.Vector2(1.25, 1.25),
  });

  const lanternGlow = new THREE.MeshStandardMaterial({
    name: "yukimi_lantern_hearth_candle", color: "#ffe0a3", emissive: new THREE.Color("#ff9c38"), emissiveIntensity: 3.0, roughness: 0.2,
  });

  return { celadonPot, rosewoodStand, liveBark, deadwoodShari, juniperNeedles, velvetMoss, volcanicRock, lanternGlow };
}

function taperedSplineBranch(pts: number[][], rStart: number, rEnd: number, segs = 56, rSegs = 22, seed = 17): THREE.BufferGeometry {
  const curve = new THREE.CatmullRomCurve3(pts.map((p) => new THREE.Vector3(p[0], p[1], p[2])));
  const frames = curve.computeFrenetFrames(segs, false);
  const positions = new Float32Array((segs + 1) * (rSegs + 1) * 3);
  const uvs = new Float32Array((segs + 1) * (rSegs + 1) * 2);
  const indices: number[] = [];
  let vi = 0, ui = 0;
  for (let i = 0; i <= segs; i += 1) {
    const t = i / segs;
    const center = curve.getPointAt(t);
    const N = frames.normals[i], B = frames.binormals[i];
    const baseR = rStart * Math.pow(Math.max(0.05, rEnd / rStart), t);
    for (let j = 0; j <= rSegs; j += 1) {
      const u = j / rSegs, ang = u * Math.PI * 2;
      const flute = 1 + Math.sin(ang * 5 + t * 11) * 0.11 + (tileFbm2D(u, t * 2, 8, 3, seed) - 0.5) * 0.14;
      const r = baseR * flute;
      const ca = Math.cos(ang), sa = Math.sin(ang);
      positions[vi] = center.x + (N.x * ca + B.x * sa) * r;
      positions[vi + 1] = center.y + (N.y * ca + B.y * sa) * r;
      positions[vi + 2] = center.z + (N.z * ca + B.z * sa) * r;
      vi += 3;
      uvs[ui] = u; uvs[ui + 1] = t * 2.5;
      ui += 2;
    }
  }
  const stride = rSegs + 1;
  for (let i = 0; i < segs; i += 1) {
    for (let j = 0; j < rSegs; j += 1) {
      const a = i * stride + j, b = (i + 1) * stride + j, c = (i + 1) * stride + j + 1, d = i * stride + j + 1;
      indices.push(a, d, b, b, d, c);
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geo.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  geo.setIndex(indices);
  geo.computeVertexNormals();
  return geo;
}

function buildBonsaiGeometries() {
  const stand = G.weld([
    G.box(2.18, 0.056, 1.54, [0, 0.142, 0]),
    G.box(2.04, 0.04, 1.40, [0, 0.184, 0]),
    ...[-0.96, 0.96].flatMap((sx) => [-0.64, 0.64].map((sz) =>
      G.weld([
        G.box(0.16, 0.10, 0.16, [sx, 0.08, sz]),
        G.box(0.22, 0.04, 0.22, [sx, 0.02, sz]),
      ]),
    )),
  ]);

  const potRaw = G.lathe([
    [0.01, 0.20], [0.84, 0.20], [0.92, 0.26], [1.02, 0.50], [1.08, 0.54],
    [1.08, 0.58], [0.96, 0.58], [0.94, 0.48], [0.01, 0.48],
  ], 84);
  potRaw.scale(1.0, 1.0, 0.72);
  const potFeet = [-0.72, 0.72].flatMap((sx) => [-0.48, 0.48].map((sz) => G.box(0.18, 0.06, 0.14, [sx, 0.21, sz])));
  const pot = G.weld([potRaw, ...potFeet]);

  const soilMound = G.sculptGeometry(new THREE.SphereGeometry(0.95, 64, 36, 0, Math.PI * 2, 0, Math.PI * 0.5), (x, y, z, u, v) => {
    const bump = (tileFbm2D(u * 3, v * 3, 10, 3, 211) - 0.5) * 0.05;
    return [x * 0.96, y * 0.24 + 0.47 + bump, z * 0.68];
  });

  const rock = G.sculptGeometry(new THREE.DodecahedronGeometry(0.36, 4), (x, y, z, u, v) => {
    const crag = (tileFbm2D(u * 2, v * 2, 8, 4, 313) - 0.5) * 0.14;
    const rawY = y * 1.25 + 0.68 + crag;
    const smoothY = rawY < 0.48 ? 0.48 - (0.48 - rawY) * 0.18 : rawY;
    return [x * 0.92 - 0.42 + crag * 0.5, smoothY, z * 0.85 + 0.12];
  });
  const lx = 0.56, lz = 0.22;
  const lantern = G.weld([
    ...[-0.08, 0.08].flatMap((dx) => [-0.08, 0.08].map((dz) => G.cyl(0.022, 0.028, 0.16, 10, [lx + dx, 0.58, lz + dz]))),
    G.cyl(0.15, 0.13, 0.04, 6, [lx, 0.67, lz]),
    ...Array.from({ length: 6 }, (_, k) => {
      const a = (k / 6) * Math.PI * 2;
      return G.cyl(0.015, 0.015, 0.13, 8, [lx + Math.cos(a) * 0.095, 0.75, lz + Math.sin(a) * 0.095]);
    }),
    G.lathe([[0.01, 0.81], [0.23, 0.81], [0.16, 0.90], [0.06, 0.96], [0.025, 1.01], [0.005, 1.04]], 6, [lx, 0, lz]),
  ]);
  const glow = G.xform(new THREE.SphereGeometry(0.052, 16, 12), [lx, 0.715, lz]);

  const barkParts = [
    taperedSplineBranch([[-0.12, 0.50, -0.02], [-0.28, 0.86, 0.12], [-0.06, 1.28, -0.10], [0.22, 1.66, 0.06], [0.04, 2.04, 0.02]], 0.20, 0.042, 68, 26, 41),
    taperedSplineBranch([[-0.18, 0.54, 0.04], [-0.46, 0.70, 0.22], [-0.66, 0.52, 0.30]], 0.095, 0.024, 32, 16, 42),
    taperedSplineBranch([[-0.08, 0.52, -0.08], [0.18, 0.66, -0.22], [0.42, 0.50, -0.32]], 0.088, 0.022, 32, 16, 43),
    taperedSplineBranch([[-0.22, 0.96, 0.08], [-0.56, 1.12, 0.18], [-0.84, 1.18, 0.10]], 0.086, 0.020, 40, 18, 44),
    taperedSplineBranch([[0.02, 1.36, -0.06], [0.46, 1.48, -0.14], [0.78, 1.54, -0.04]], 0.076, 0.018, 40, 18, 45),
    taperedSplineBranch([[0.16, 1.64, 0.04], [-0.24, 1.78, 0.24], [-0.52, 1.84, 0.28]], 0.064, 0.016, 36, 16, 46),
    taperedSplineBranch([[0.14, 1.82, 0.04], [0.38, 1.94, 0.22], [0.56, 1.98, 0.26]], 0.052, 0.014, 32, 14, 47),
    taperedSplineBranch([[-0.06, 1.28, -0.10], [-0.16, 1.44, -0.18], [-0.22, 1.52, -0.22]], 0.056, 0.015, 24, 14, 48),
    taperedSplineBranch([[-0.14, 1.04, 0.06], [0.12, 1.16, 0.18], [0.32, 1.22, 0.26]], 0.058, 0.015, 24, 14, 49),
  ];

  const shariParts = [
    taperedSplineBranch([[-0.06, 0.52, 0.07], [-0.20, 0.90, 0.19], [0.02, 1.30, -0.03], [0.28, 1.70, 0.11], [0.16, 2.16, 0.06], [0.08, 2.30, -0.03]], 0.072, 0.008, 64, 18, 88),
    taperedSplineBranch([[-0.50, 1.12, 0.17], [-0.74, 1.22, 0.24], [-0.94, 1.30, 0.18]], 0.034, 0.006, 28, 12, 89),
  ];

  const sprigTemplate = G.weld([
    G.xform(new THREE.IcosahedronGeometry(0.060, 1), [0, 0.036, 0], [0, 0, 0], [1.18, 0.72, 1.12]),
    G.xform(new THREE.ConeGeometry(0.036, 0.105, 9), [0, 0.072, 0]),
    G.xform(new THREE.ConeGeometry(0.032, 0.092, 9), [0.030, 0.054, 0.014], [0.24, 0, -0.62]),
    G.xform(new THREE.ConeGeometry(0.032, 0.092, 9), [-0.030, 0.054, -0.014], [-0.24, 0, 0.62]),
    G.xform(new THREE.ConeGeometry(0.030, 0.088, 9), [0.012, 0.052, 0.032], [0.62, 0, 0.18]),
    G.xform(new THREE.ConeGeometry(0.030, 0.088, 9), [-0.012, 0.052, -0.032], [-0.62, 0, -0.18]),
  ]);

  const padCenters: [number, number, number, number, number][] = [
    [-0.84, 1.20, 0.10, 0.36, 0.13],
    [0.78, 1.56, -0.04, 0.38, 0.14],
    [-0.52, 1.86, 0.28, 0.34, 0.12],
    [0.56, 2.00, 0.26, 0.30, 0.11],
    [0.04, 2.08, 0.02, 0.42, 0.16],
    [-0.22, 1.54, -0.22, 0.30, 0.11],
    [0.32, 1.24, 0.26, 0.28, 0.10],
  ];

  const rng = mulberry32(1515);
  const shariPoints: [number, number, number][] = [
    [-0.74, 1.22, 0.24],
    [-0.50, 1.12, 0.17],
    [-0.94, 1.30, 0.18],
    [0.02, 1.30, -0.03],
  ];
  const distSq3 = (a: [number, number, number], b: [number, number, number]): number => {
    const dx = a[0] - b[0], dy = a[1] - b[1], dz = a[2] - b[2];
    return dx * dx + dy * dy + dz * dz;
  };
  const foliageItems: { pos: [number, number, number]; rot: [number, number, number]; scale: number }[] = [];
  for (const [cx, cy, cz, rx, ry] of padCenters) {
    let padCount = 0;
    for (let attempt = 0; attempt < 2000 && padCount < 64; attempt += 1) {
      const rad = Math.sqrt(rng()) * rx * 0.82;
      const ang = rng() * Math.PI * 2;
      const rimT = rad / Math.max(0.05, rx);
      const dome = Math.cos(rimT * Math.PI * 0.5) * ry;
      const pos: [number, number, number] = [cx + Math.cos(ang) * rad, cy + dome * (0.15 + rng() * 0.72) - 0.02, cz + Math.sin(ang) * rad * 0.84];
      const rot: [number, number, number] = [Math.sin(ang) * rimT * 0.45 + (rng() - 0.5) * 0.45, rng() * Math.PI * 2, -Math.cos(ang) * rimT * 0.45 + (rng() - 0.5) * 0.45];
      const scale = (0.95 - rimT * 0.22) + rng() * 0.38;
      if (shariPoints.some((sp) => distSq3(pos, sp) < 0.075 * 0.075)) continue;
      if (foliageItems.some((item) => distSq3(pos, item.pos) < 0.112 * 0.112)) continue;
      foliageItems.push({ pos, rot, scale });
      padCount += 1;
    }
  }

  const pebbles: { pos: [number, number, number]; scale: [number, number, number] }[] = [];
  for (let attempt = 0; attempt < 1400 && pebbles.length < 96; attempt += 1) {
    const r = 0.16 + Math.sqrt(rng()) * 0.66;
    const a = rng() * Math.PI * 2;
    const px = Math.cos(a) * r, pz = Math.sin(a) * r * 0.68;
    const h = 0.464 + Math.sqrt(Math.max(0, 1 - (r / 0.95) * (r / 0.95))) * 0.215;
    const s = 0.022 + rng() * 0.024;
    const pos: [number, number, number] = [px, h, pz];
    if ((px + 0.42) * (px + 0.42) + (pz - 0.12) * (pz - 0.12) < 0.36 * 0.36) continue;
    if ((px - lx) * (px - lx) + (pz - lz) * (pz - lz) < 0.18 * 0.18) continue;
    if (pebbles.some((p) => distSq3(pos, p.pos) < 0.088 * 0.088)) continue;
    pebbles.push({ pos, scale: [s * 1.25, s * 0.9, s] });
  }

  return {
    stand, pot, soilMound, stones: G.weld([rock, lantern]), glow,
    bark: G.weld(barkParts), shari: G.weld(shariParts),
    sprigTemplate, foliageItems, pebbles,
  };
}

function JuniperBonsaiTerrarium() {
  const mats = useMemo(() => buildBonsaiMaterials(), []);
  const geos = useMemo(() => buildBonsaiGeometries(), []);

  return (
    <group name="ancient_juniper_bonsai_terrarium_root">
      <mesh name="bonsai_shitan_display_stand" geometry={geos.stand} material={mats.rosewoodStand} castShadow receiveShadow />
      <mesh name="bonsai_celadon_crackle_pot" geometry={geos.pot} material={mats.celadonPot} castShadow receiveShadow />
      <mesh name="bonsai_velvet_moss_mound" geometry={geos.soilMound} material={mats.velvetMoss} receiveShadow />
      <mesh name="bonsai_ishizuki_rock_and_yukimi_lantern" geometry={geos.stones} material={mats.volcanicRock} castShadow receiveShadow />
      <mesh name="yukimi_lantern_hearth_glow" geometry={geos.glow} material={mats.lanternGlow} />
      <mesh name="juniper_live_peeling_bark" geometry={geos.bark} material={mats.liveBark} castShadow receiveShadow />
      <mesh name="juniper_bleached_shari_deadwood" geometry={geos.shari} material={mats.deadwoodShari} castShadow />
      <Instances name="juniper_cloud_foliage_sprigs" limit={geos.foliageItems.length} geometry={geos.sprigTemplate} material={mats.juniperNeedles} castShadow>
        {geos.foliageItems.map((it, idx) => (
          <Instance key={idx} position={it.pos} rotation={it.rot} scale={it.scale} />
        ))}
      </Instances>
      <Instances name="akadama_soil_granules" limit={geos.pebbles.length} material={mats.volcanicRock}>
        <icosahedronGeometry args={[1, 1]} />
        {geos.pebbles.map((p, idx) => (
          <Instance key={idx} position={p.pos} scale={p.scale} />
        ))}
      </Instances>
    </group>
  );
}

export default function AncientJuniperBonsaiTerrariumCanvas() {
  return (
    <Canvas shadows dpr={[1, 2]} camera={{ position: [2.5, 1.9, 2.9], fov: 38 }}>
      <color attach="background" args={["#14181c"]} />
      <ambientLight intensity={0.52} />
      <directionalLight position={[4, 7, 4]} intensity={2.6} castShadow />
      <directionalLight position={[-3, 3, -2]} intensity={1.0} color="#a4d4ff" />
      <Environment resolution={256}>
        <Lightformer intensity={2.4} position={[0, 5, 3]} scale={[5, 2, 1]} />
        <Lightformer intensity={1.5} color="#ffd093" position={[3, 2, -2]} scale={[3, 2, 1]} />
      </Environment>
      <JuniperBonsaiTerrarium />
      <ContactShadows position={[0, 0.002, 0]} opacity={0.5} scale={6} blur={2.0} />
      <OrbitControls target={[0, 1.2, 0]} />
    </Canvas>
  );
}
