import { useMemo } from "react";
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Instance, Instances, Lightformer, OrbitControls } from "@react-three/drei";
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit } from "./detail/geom_kit";
import { buildMicroPbrMaps } from "./detail/micro_textures";

const G = makeGeomKit(THREE, mergeGeometries);

function gothicLancetArch(width: number, height: number, thick: number, depth: number): THREE.BufferGeometry {
  const hw = width * 0.5, springY = height * 0.54;
  const outer: [number, number][] = [[-hw, 0], [hw, 0], [hw, springY]];
  for (let i = 1; i <= 14; i += 1) {
    const t = i / 14;
    const ang = t * Math.PI * 0.5;
    outer.push([hw * Math.cos(ang), springY + (height - springY) * Math.sin(ang)]);
  }
  for (let i = 13; i >= 0; i -= 1) {
    const t = i / 14;
    const ang = t * Math.PI * 0.5;
    outer.push([-hw * Math.cos(ang), springY + (height - springY) * Math.sin(ang)]);
  }
  const iw = hw - thick, ih = height - thick * 1.15;
  const hole: [number, number][] = [[-iw, 0.02], [iw, 0.02], [iw, springY]];
  for (let i = 1; i <= 12; i += 1) {
    const ang = (i / 12) * Math.PI * 0.5;
    hole.push([iw * Math.cos(ang), springY + (ih - springY) * Math.sin(ang)]);
  }
  for (let i = 11; i >= 0; i -= 1) {
    const ang = (i / 12) * Math.PI * 0.5;
    hole.push([-iw * Math.cos(ang), springY + (ih - springY) * Math.sin(ang)]);
  }
  return G.extrudePoly(outer, [hole], depth, 0.012, 6);
}

function buildCathedralMaterials() {
  const stoneMaps = buildMicroPbrMaps(THREE, {
    preset: "chiselled_limestone", size: 2048, repeat: [4, 4], normalStrength: 2.6,
    primaryRgb: [0.76, 0.72, 0.64], secondaryRgb: [0.38, 0.35, 0.30],
    baseRoughness: 0.78, baseMetalness: 0.02, seed: 1301,
  });
  const limestone = new THREE.MeshStandardMaterial({
    name: "chartres_chiselled_ashlar_limestone",
    ...stoneMaps, normalScale: new THREE.Vector2(1.0, 1.0),
  });

  const darkStoneMaps = buildMicroPbrMaps(THREE, {
    preset: "chiselled_limestone", size: 1536, repeat: [8, 8], normalStrength: 3.6,
    primaryRgb: [0.34, 0.35, 0.38], secondaryRgb: [0.16, 0.17, 0.20],
    baseRoughness: 0.72, baseMetalness: 0.04, seed: 1302,
  });
  const slateTrim = new THREE.MeshStandardMaterial({
    name: "purbeck_carved_marble_colonnettes",
    ...darkStoneMaps, normalScale: new THREE.Vector2(1.15, 1.15),
  });

  const copperMaps = buildMicroPbrMaps(THREE, {
    preset: "tsuchime_copper", size: 2048, repeat: [8, 8], normalStrength: 3.4,
    primaryRgb: [0.24, 0.56, 0.48], secondaryRgb: [0.26, 0.20, 0.14],
    baseRoughness: 0.44, baseMetalness: 0.62, seed: 1303,
  });
  const verdigrisCopper = new THREE.MeshPhysicalMaterial({
    name: "verdigris_patinated_copper_spire",
    ...copperMaps, normalScale: new THREE.Vector2(1.25, 1.25),
    clearcoat: 0.22, clearcoatRoughness: 0.38,
  });

  const glassMaps = buildMicroPbrMaps(THREE, {
    preset: "leaded_stained_glass", size: 2048, repeat: [3, 3], normalStrength: 4.2,
    primaryRgb: [0.86, 0.14, 0.24], secondaryRgb: [0.14, 0.15, 0.18], accentRgb: [0.96, 0.68, 0.12],
    baseRoughness: 0.14, baseMetalness: 0.18, seed: 1304,
  });
  const stainedGlass = new THREE.MeshPhysicalMaterial({
    name: "leaded_cathedral_rose_stained_glass",
    ...glassMaps, normalScale: new THREE.Vector2(1.4, 1.4),
    transmission: 0.68, ior: 1.54, thickness: 0.09,
    emissive: new THREE.Color("#521b38"), emissiveMap: glassMaps.map, emissiveIntensity: 0.85,
  });

  const goldMaps = buildMicroPbrMaps(THREE, {
    preset: "baroque_acanthus", size: 1536, repeat: [5, 5], normalStrength: 3.5,
    primaryRgb: [0.92, 0.73, 0.24], secondaryRgb: [0.48, 0.34, 0.10], accentRgb: [1.0, 0.88, 0.52],
    baseRoughness: 0.22, baseMetalness: 0.96, seed: 1305,
  });
  const liturgicalGold = new THREE.MeshPhysicalMaterial({
    name: "reliquary_repousse_gilded_bronze",
    ...goldMaps, normalScale: new THREE.Vector2(1.2, 1.2),
    clearcoat: 0.35, clearcoatRoughness: 0.16,
  });

  const timberMaps = buildMicroPbrMaps(THREE, {
    preset: "walnut_checkering", size: 1536, repeat: [6, 6], normalStrength: 2.8,
    primaryRgb: [0.28, 0.16, 0.09], secondaryRgb: [0.12, 0.06, 0.03],
    baseRoughness: 0.56, baseMetalness: 0.04, seed: 1306,
  });
  const oakDoors = new THREE.MeshStandardMaterial({
    name: "ironbound_cathedral_oak_doors",
    ...timberMaps, normalScale: new THREE.Vector2(1.0, 1.0),
  });

  const sanctuaryGlow = new THREE.MeshStandardMaterial({
    name: "vesper_candle_sanctuary_glow", color: "#ffd89a", emissive: new THREE.Color("#ff9d3b"), emissiveIntensity: 2.8, roughness: 0.2,
  });

  return { limestone, slateTrim, verdigrisCopper, stainedGlass, liturgicalGold, oakDoors, sanctuaryGlow };
}

function buildCathedralGeometries() {
  const stone: THREE.BufferGeometry[] = [
    G.box(3.10, 0.16, 2.36, [0, 0.08, 0]),
    G.box(2.84, 0.144, 2.12, [0, 0.228, 0]),
    G.box(2.58, 0.124, 1.88, [0, 0.358, 0]),
    G.box(1.48, 2.268, 1.24, [0, 1.550, -0.04]),
    G.extrudePoly([[-0.78, 0], [0.78, 0], [0, 0.78]], [[-0.50, 0.08], [0.50, 0.08], [0, 0.56]].length ? [[[-0.46, 0.08], [0.46, 0.08], [0, 0.54]][0]] : [], 1.28, 0.014, 4).translate(0, 2.676, -0.04),
  ];
  const slate: THREE.BufferGeometry[] = [];
  const copper: THREE.BufferGeometry[] = [];
  const glass: THREE.BufferGeometry[] = [];
  const gold: THREE.BufferGeometry[] = [];
  const oak: THREE.BufferGeometry[] = [];
  const glow: THREE.BufferGeometry[] = [];

  const roofPitch = Math.atan2(0.78, 0.78);
  for (const s of [-1, 1]) {
    for (let row = 0; row < 9; row += 1) {
      const rt = row / 8;
      const y = 2.72 + rt * 0.72;
      const x = s * (0.74 - rt * 0.68);
      copper.push(G.box(0.14, 0.022, 1.32, [x, y + 0.015, -0.04], [0, 0, s * -roofPitch + s * 0.06]));
    }
  }
  copper.push(G.cyl(0.032, 0.032, 1.34, 16, [0, 3.49, -0.04], [Math.PI * 0.5, 0, 0]));

  for (let archOrder = 0; archOrder < 4; archOrder += 1) {
    const w = 0.88 - archOrder * 0.10, h = 1.06 - archOrder * 0.09;
    (archOrder % 2 === 0 ? stone : slate).push(
      G.xform(gothicLancetArch(w, h, 0.065, 0.075), [0, 0.412 + archOrder * 0.004, 0.61 + (3 - archOrder) * 0.055]),
    );
    for (const s of [-1, 1]) {
      slate.push(G.cyl(0.024, 0.026, 0.60, 18, [s * (w * 0.5 - 0.03), 0.705 + archOrder * 0.004, 0.62 + (3 - archOrder) * 0.055]));
    }
  }
  oak.push(G.box(0.44, 0.84, 0.06, [0, 0.826, 0.568]));
  gold.push(
    G.box(0.018, 0.82, 0.068, [0, 0.82, 0.576]),
    ...[-0.14, 0.14].flatMap((dx) => [0.64, 0.98].map((dy) => G.ringBand(0.042, 0.016, 0.012, 24, [dx, dy, 0.602], [Math.PI * 0.5, 0, 0]))),
  );

  const roseY = 2.02, roseZ = 0.615, roseR = 0.46;
  stone.push(
    G.ringBand(roseR + 0.045, 0.11, 0.078, 96, [0, roseY, roseZ], [Math.PI * 0.5, 0, 0]),
    G.ringBand(roseR * 0.52, 0.08, 0.034, 72, [0, roseY, roseZ + 0.01], [Math.PI * 0.5, 0, 0]),
    G.ringBand(roseR * 0.20, 0.08, 0.028, 48, [0, roseY, roseZ + 0.015], [Math.PI * 0.5, 0, 0]),
  );
  for (let p = 0; p < 16; p += 1) {
    const a = (p / 16) * Math.PI * 2;
    const midR = roseR * 0.58;
    slate.push(
      G.cyl(0.013, 0.015, roseR * 0.80, 14, [Math.cos(a) * midR, roseY + Math.sin(a) * midR, roseZ + 0.012], [0, 0, a - Math.PI * 0.5]),
      G.xform(new THREE.TorusGeometry(0.056, 0.012, 12, 24), [Math.cos(a + Math.PI / 16) * (roseR * 0.80), roseY + Math.sin(a + Math.PI / 16) * (roseR * 0.80), roseZ + 0.018 + (p % 2) * 0.004]),
    );
  }
  glass.push(G.cyl(roseR, roseR, 0.020, 72, [0, roseY, roseZ - 0.008], [Math.PI * 0.5, 0, 0]));
  glow.push(G.cyl(0.28, 0.28, 0.04, 36, [0, roseY, 0.34], [Math.PI * 0.5, 0, 0]));

  for (const s of [-1, 1]) {
    const tx = s * 0.96, tz = 0.24;
    stone.push(
      G.box(0.56, 2.47, 0.56, [tx, 1.648, tz]),
      G.cyl(0.30, 0.33, 0.62, 8, [tx, 3.18, tz]),
      G.xform(gothicLancetArch(0.32, 0.68, 0.05, 0.08), [tx, 1.82, tz + 0.29]),
      G.xform(gothicLancetArch(0.26, 0.48, 0.042, 0.08), [tx, 2.94, tz + 0.29]),
    );
    glass.push(G.box(0.22, 0.58, 0.024, [tx, 2.12, tz + 0.26]));
    copper.push(
      G.lathe([[0.008, 4.44], [0.045, 4.18], [0.14, 3.84], [0.27, 3.49], [0.31, 3.47], [0.01, 3.47]], 8, [tx, 0, tz]),
    );
    gold.push(
      G.cyl(0.014, 0.018, 0.34, 14, [tx, 4.56, tz]),
      G.box(0.14, 0.022, 0.022, [tx, 4.62, tz]),
      G.lathe([[0.01, -0.02], [0.068, -0.02], [0.062, 0.04], [0.036, 0.13], [0.008, 0.17]], 24, [tx, 3.485, tz + 0.24]),
    );

    for (const bz of [-0.38, 0.22]) {
      const pierX = s * 1.30;
      stone.push(
        G.box(0.24, 1.96, 0.26, [pierX, 1.39, bz]),
        G.cyl(0.02, 0.13, 0.48, 8, [pierX, 2.604, bz]),
        G.tube([[pierX, 1.92, bz], [s * 1.02, 2.22, bz], [s * 0.74, 2.34, bz]], 24, 0.052, 10, false),
        G.tube([[pierX, 1.38, bz], [s * 1.02, 1.66, bz], [s * 0.74, 1.78, bz]], 24, 0.048, 10, false),
      );
      glass.push(G.box(0.024, 0.74, 0.21, [s * 0.746, 1.62, bz - 0.125]));
    }
  }

  stone.push(G.cyl(0.18, 0.21, 0.56, 8, [0, 3.68, -0.10]));
  copper.push(G.lathe([[0.006, 4.92], [0.04, 4.58], [0.11, 4.22], [0.20, 3.97], [0.228, 3.95], [0.01, 3.95]], 8, [0, 0, -0.10]));
  gold.push(
    G.cyl(0.016, 0.020, 0.42, 16, [0, 5.06, -0.10]),
    G.box(0.18, 0.026, 0.026, [0, 5.14, -0.10]),
    G.ringBand(0.06, 0.02, 0.018, 32, [0, 5.14, -0.10], [Math.PI * 0.5, 0, 0]),
    G.cyl(0.016, 0.018, 0.26, 14, [0, 3.56, 0.56]),
    G.box(0.13, 0.022, 0.022, [0, 3.62, 0.56]),
  );

  const spireRadiusAtY = (y: number) => {
    const pts: [number, number][] = [[3.49, 0.27], [3.84, 0.14], [4.18, 0.045], [4.44, 0.008]];
    for (let i = 0; i + 1 < pts.length; i += 1) {
      const [y0, r0] = pts[i], [y1, r1] = pts[i + 1];
      if (y <= y1) return r0 + ((y - y0) / (y1 - y0)) * (r1 - r0);
    }
    return 0.01;
  };
  const crocketTransforms: { pos: [number, number, number]; scale: number }[] = [];
  for (const s of [-1, 1]) {
    for (let k = 0; k < 8; k += 1) {
      const t = k / 7;
      crocketTransforms.push({ pos: [s * (0.74 - t * 0.68), 2.74 + t * 0.71, 0.58], scale: 0.88 });
      const sy = 3.52 + t * 0.80;
      const r = Math.max(0.018, spireRadiusAtY(sy) - 0.004);
      for (let edge = 0; edge < 4; edge += 1) {
        const ea = (edge / 4) * Math.PI * 2;
        crocketTransforms.push({ pos: [s * 0.96 + Math.cos(ea) * r, sy, 0.24 + Math.sin(ea) * r], scale: 0.72 });
      }
    }
  }

  return {
    stone: G.weld(stone), slate: G.weld(slate), copper: G.weld(copper),
    glass: G.weld(glass), gold: G.weld(gold), oak: G.weld(oak), glow: G.weld(glow),
    crocketTransforms,
  };
}

function GothicCathedralReliquary() {
  const mats = useMemo(() => buildCathedralMaterials(), []);
  const geos = useMemo(() => buildCathedralGeometries(), []);

  return (
    <group name="gothic_cathedral_reliquary_root">
      <mesh name="cathedral_ashlar_limestone" geometry={geos.stone} material={mats.limestone} castShadow receiveShadow />
      <mesh name="cathedral_purbeck_tracery_trim" geometry={geos.slate} material={mats.slateTrim} castShadow receiveShadow />
      <mesh name="cathedral_verdigris_copper_spires" geometry={geos.copper} material={mats.verdigrisCopper} castShadow />
      <mesh name="cathedral_leaded_stained_glass" geometry={geos.glass} material={mats.stainedGlass} />
      <mesh name="cathedral_gilded_liturgical_finials" geometry={geos.gold} material={mats.liturgicalGold} castShadow />
      <mesh name="cathedral_carved_oak_portal" geometry={geos.oak} material={mats.oakDoors} castShadow />
      <mesh name="cathedral_vesper_sanctuary_core" geometry={geos.glow} material={mats.sanctuaryGlow} />
      <Instances name="gothic_spire_crockets" limit={geos.crocketTransforms.length} material={mats.liturgicalGold}>
        <octahedronGeometry args={[0.026, 1]} />
        {geos.crocketTransforms.map((item, idx) => (
          <Instance key={idx} position={item.pos} scale={item.scale} />
        ))}
      </Instances>
    </group>
  );
}

export default function GothicCathedralRoseReliquaryCanvas() {
  return (
    <Canvas shadows dpr={[1, 2]} camera={{ position: [3.2, 2.8, 4.1], fov: 38 }}>
      <color attach="background" args={["#131620"]} />
      <ambientLight intensity={0.5} />
      <directionalLight position={[5, 8, 6]} intensity={2.6} castShadow />
      <directionalLight position={[-4, 4, -3]} intensity={1.1} color="#9bc0ff" />
      <Environment resolution={256}>
        <Lightformer intensity={2.4} position={[0, 6, 4]} scale={[6, 2, 1]} />
        <Lightformer intensity={1.8} color="#ffbe78" position={[3, 2, -3]} scale={[4, 3, 1]} />
      </Environment>
      <GothicCathedralReliquary />
      <ContactShadows position={[0, 0.002, 0]} opacity={0.48} scale={8} blur={2.0} />
      <OrbitControls target={[0, 2.1, 0]} />
    </Canvas>
  );
}
