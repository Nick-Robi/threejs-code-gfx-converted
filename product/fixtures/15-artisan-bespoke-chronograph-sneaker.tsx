import { useMemo } from "react";
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Instance, Instances, Lightformer, OrbitControls } from "@react-three/drei";
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit, tileFbm2D } from "./detail/geom_kit";
import { buildMicroPbrMaps } from "./detail/micro_textures";

const G = makeGeomKit(THREE, mergeGeometries);

function shoeWidthHalf(t: number): number {
  if (t < 0.10) {
    const h = (0.10 - t) / 0.10;
    return 0.24 * Math.sqrt(Math.max(0.0004, 1 - h * h));
  }
  if (t < 0.25) return 0.24 + ((t - 0.10) / 0.15) * 0.06;
  if (t < 0.55) return 0.30 - ((t - 0.25) / 0.30) * 0.04;
  if (t < 0.82) return 0.26 + Math.sin(((t - 0.55) / 0.27) * Math.PI) * 0.11;
  const u = (t - 0.82) / 0.18;
  return 0.26 * Math.sqrt(Math.max(0.0004, 1 - u * u));
}

function shoeCenterX(t: number): number {
  return Math.sin(t * Math.PI) * 0.032 - (t > 0.6 ? (t - 0.6) * 0.08 : 0);
}

function shoeTopHeight(t: number): number {
  if (t < 0.34) {
    const collarScoop = t > 0.05 ? Math.sin(((t - 0.05) / 0.29) * Math.PI) * 0.15 : 0;
    return 0.72 - t * 0.28 - collarScoop;
  }
  if (t < 0.68) return 0.62 - (t - 0.34) * 0.94;
  const u = (t - 0.68) / 0.32;
  return 0.30 * Math.sqrt(Math.max(0.001, 1 - Math.pow(u, 2.4)));
}

function buildSneakerMaterials() {
  const cognacMaps = buildMicroPbrMaps(THREE, {
    preset: "pebbled_leather", size: 2048, repeat: [6, 6], normalStrength: 4.0,
    primaryRgb: [0.58, 0.29, 0.12], secondaryRgb: [0.30, 0.13, 0.05],
    baseRoughness: 0.36, baseMetalness: 0.03, seed: 1601,
  });
  const cognacLeather = new THREE.MeshPhysicalMaterial({
    name: "tuscan_full_grain_cognac_calfskin",
    ...cognacMaps, normalScale: new THREE.Vector2(1.32, 1.32),
    clearcoat: 0.24, clearcoatRoughness: 0.34, sheen: 0.35, sheenRoughness: 0.6, sheenColor: new THREE.Color("#e8a26e"),
  });

  const obsidianMaps = buildMicroPbrMaps(THREE, {
    preset: "pebbled_leather", size: 2048, repeat: [7, 7], normalStrength: 3.8,
    primaryRgb: [0.12, 0.13, 0.16], secondaryRgb: [0.05, 0.05, 0.07],
    baseRoughness: 0.42, baseMetalness: 0.04, seed: 1602,
  });
  const obsidianNubuck = new THREE.MeshPhysicalMaterial({
    name: "obsidian_tumbled_nubuck_overlays",
    ...obsidianMaps, normalScale: new THREE.Vector2(1.25, 1.25),
    sheen: 0.72, sheenRoughness: 0.55, sheenColor: new THREE.Color("#637089"),
  });

  const ripstopMaps = buildMicroPbrMaps(THREE, {
    preset: "ballistic_ripstop", size: 2048, repeat: [8, 8], normalStrength: 3.8,
    primaryRgb: [0.22, 0.27, 0.34], secondaryRgb: [0.09, 0.12, 0.16],
    baseRoughness: 0.48, baseMetalness: 0.08, seed: 1603,
  });
  const ballisticMesh = new THREE.MeshPhysicalMaterial({
    name: "cordura_ballistic_ripstop_quarter",
    ...ripstopMaps, normalScale: new THREE.Vector2(1.3, 1.3),
  });

  const laceMaps = buildMicroPbrMaps(THREE, {
    preset: "woven_odoshi_silk", size: 1536, repeat: [12, 3], normalStrength: 3.6,
    primaryRgb: [0.92, 0.88, 0.79], secondaryRgb: [0.58, 0.52, 0.42], accentRgb: [0.84, 0.38, 0.12],
    baseRoughness: 0.64, baseMetalness: 0.02, seed: 1604,
  });
  const braidedLace = new THREE.MeshPhysicalMaterial({
    name: "waxed_herringbone_cotton_lace_and_thread",
    ...laceMaps, normalScale: new THREE.Vector2(1.2, 1.2),
    sheen: 0.55, sheenRoughness: 0.45,
  });

  const midsoleMaps = buildMicroPbrMaps(THREE, {
    preset: "chiselled_limestone", size: 1536, repeat: [9, 4], normalStrength: 2.2,
    primaryRgb: [0.93, 0.91, 0.86], secondaryRgb: [0.76, 0.73, 0.67],
    baseRoughness: 0.52, baseMetalness: 0.01, seed: 1605,
  });
  const evaMidsole = new THREE.MeshStandardMaterial({
    name: "sculpted_phylon_sail_midsole",
    ...midsoleMaps, normalScale: new THREE.Vector2(0.75, 0.75),
  });

  const gumMaps = buildMicroPbrMaps(THREE, {
    preset: "walnut_checkering", size: 1536, repeat: [12, 12], normalStrength: 3.6,
    primaryRgb: [0.56, 0.36, 0.16], secondaryRgb: [0.32, 0.19, 0.07],
    baseRoughness: 0.62, baseMetalness: 0.02, seed: 1606,
  });
  const gumOutsole = new THREE.MeshStandardMaterial({
    name: "micro_siped_crepe_gum_outsole",
    ...gumMaps, normalScale: new THREE.Vector2(1.2, 1.2),
  });

  const hardwareMaps = buildMicroPbrMaps(THREE, {
    preset: "guilloche_brass", size: 1536, repeat: [6, 6], normalStrength: 3.2,
    primaryRgb: [0.90, 0.71, 0.26], secondaryRgb: [0.48, 0.34, 0.10],
    baseRoughness: 0.20, baseMetalness: 0.97, seed: 1607,
  });
  const anodizedGold = new THREE.MeshPhysicalMaterial({
    name: "machined_anodized_brass_eyelets",
    ...hardwareMaps, normalScale: new THREE.Vector2(1.1, 1.1),
    clearcoat: 0.35, clearcoatRoughness: 0.14,
  });

  const airWindow = new THREE.MeshPhysicalMaterial({
    name: "pressurized_urethane_air_sole_chamber", color: "#dff6ff", roughness: 0.06, metalness: 0.0,
    transmission: 0.88, ior: 1.49, thickness: 0.12, attenuationColor: new THREE.Color("#ff9b42"), attenuationDistance: 0.35,
  });

  const plinthMaps = buildMicroPbrMaps(THREE, {
    preset: "cnc_billet_metal", size: 1536, repeat: [8, 8], normalStrength: 2.6,
    primaryRgb: [0.16, 0.18, 0.21], secondaryRgb: [0.08, 0.09, 0.11],
    baseRoughness: 0.30, baseMetalness: 0.88, seed: 1608,
  });
  const displayPlinth = new THREE.MeshStandardMaterial({
    name: "anodized_atelier_display_plinth",
    ...plinthMaps, normalScale: new THREE.Vector2(0.9, 0.9),
  });

  return { cognacLeather, obsidianNubuck, ballisticMesh, braidedLace, evaMidsole, gumOutsole, anodizedGold, airWindow, displayPlinth };
}

function buildLastShell(yMinFrac: number, yMaxFrac: number, tMin: number, tMax: number, inflate: number, segsT = 72, segsU = 56): THREE.BufferGeometry {
  const positions = new Float32Array((segsT + 1) * (segsU + 1) * 3);
  const uvs = new Float32Array((segsT + 1) * (segsU + 1) * 2);
  const indices: number[] = [];
  let vi = 0, ui = 0;
  for (let it = 0; it <= segsT; it += 1) {
    const ft = it / segsT, t = tMin + (tMax - tMin) * ft;
    const z = -0.96 + t * 1.96;
    const hw = shoeWidthHalf(t) + inflate;
    const cx = shoeCenterX(t);
    const soleY = 0.28 + (t > 0.72 ? Math.pow((t - 0.72) / 0.28, 1.8) * 0.06 : 0);
    const topY = soleY + shoeTopHeight(t) + inflate;
    for (let iu = 0; iu <= segsU; iu += 1) {
      const fu = iu / segsU;
      const ang = -Math.PI * 0.5 + fu * Math.PI * 2;
      const ca = Math.cos(ang), sa = Math.sin(ang);
      const yFrac = clampVal((sa + 1) * 0.5, yMinFrac, yMaxFrac);
      const archPinch = t > 0.3 && t < 0.6 && ca < 0 ? 0.86 : 1.0;
      const throatOpen = t > 0.26 && t < 0.64 && yFrac > 0.82 ? 0.90 : 1.0;
      const px = cx + ca * hw * archPinch * throatOpen * (1 - Math.pow(yFrac, 2.2) * 0.22);
      const py = soleY + yFrac * (topY - soleY) + (tileFbm2D(fu, ft, 8, 2, 71) - 0.5) * 0.004;
      positions[vi] = px; positions[vi + 1] = py; positions[vi + 2] = z;
      vi += 3;
      uvs[ui] = ft * 2.2; uvs[ui + 1] = fu * 2.0;
      ui += 2;
    }
  }
  const stride = segsU + 1;
  for (let it = 0; it < segsT; it += 1) {
    for (let iu = 0; iu < segsU; iu += 1) {
      const a = it * stride + iu, b = (it + 1) * stride + iu, c = (it + 1) * stride + iu + 1, d = it * stride + iu + 1;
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

function clampVal(v: number, lo: number, hi: number): number {
  return v < lo ? lo : v > hi ? hi : v;
}

function buildSneakerGeometries() {
  const plinth = G.weld([
    G.box(1.42, 0.10, 2.46, [0, 0.05, 0.02]),
    G.box(1.26, 0.06, 2.30, [0, 0.13, 0.02]),
  ]);

  const outsoleParts: THREE.BufferGeometry[] = [buildLastShell(0.0, 0.09, 0.0, 1.0, 0.030, 64, 44)];
  for (let it = 0; it < 18; it += 1) {
    const t = 0.04 + (it / 17) * 0.92;
    const z = -0.96 + t * 1.96;
    const hw = shoeWidthHalf(t) * 0.82;
    const cx = shoeCenterX(t);
    const lugY = 0.175 + (t > 0.72 ? Math.pow((t - 0.72) / 0.28, 1.8) * 0.05 : 0);
    for (const side of [-1, 0, 1]) {
      outsoleParts.push(G.box(hw * 0.52, 0.034, 0.052, [cx + side * hw * 0.54, lugY, z], [0, side * 0.28, 0]));
    }
  }

  const midsole = G.weld([
    buildLastShell(0.06, 0.25, 0.0, 1.0, 0.022, 68, 48),
    ...[-1, 1].flatMap((s) => [0, 1, 2].map((p) => G.cyl(0.024, 0.024, 0.085, 16, [s * 0.21, 0.29, -0.68 + p * 0.13]))),
  ]);
  const airWin = G.weld([-1, 1].map((s) => G.box(0.045, 0.072, 0.36, [s * 0.255, 0.29, -0.55])));

  const quarterMesh = buildLastShell(0.22, 1.0, 0.0, 1.0, 0.0, 76, 56);
  const cognacPanels = G.weld([
    buildLastShell(0.20, 0.62, 0.60, 0.86, 0.009, 28, 48),
    buildLastShell(0.20, 1.0, 0.84, 1.0, 0.010, 24, 48),
    buildLastShell(0.22, 1.0, 0.0, 0.34, 0.010, 36, 48),
    G.sculptGeometry(new THREE.BoxGeometry(0.24, 0.56, 0.045, 8, 24, 2), (x, y, z) => [
      x, 0.74 + y * 0.72, -0.08 + (y + 0.28) * -0.34 + z + Math.sin(y * 36) * 0.006,
    ]),
  ]);

  const obsidianOverlays = G.weld([
    buildLastShell(0.20, 0.44, 0.0, 0.42, 0.017, 32, 44),
    G.xform(new THREE.CylinderGeometry(0.18, 0.16, 0.28, 32), [0.01, 0.68, -0.60], [-0.14, 0, 0], [1.0, 1.0, 1.48]),
    ...[-1, 1].map((s) =>
      G.tube([
        [shoeCenterX(0.30) + s * 0.24, 0.82, -0.38],
        [shoeCenterX(0.46) + s * 0.21, 0.72, -0.05],
        [shoeCenterX(0.66) + s * 0.18, 0.54, 0.34],
      ], 28, 0.034, 12, false),
    ),
    ...[-1, 1].map((s) =>
      G.tube([
        [s * 0.255, 0.70, -0.56],
        [s * 0.285, 0.54, -0.14],
        [s * 0.275, 0.47, 0.28],
        [s * 0.215, 0.56, 0.06],
      ], 32, 0.024, 10, false),
    ),
  ]);

  const stitches: THREE.BufferGeometry[] = [];
  const mudLeft: number[][] = [], mudRight: number[][] = [];
  for (let i = 0; i <= 16; i += 1) {
    const t = 0.60 + (i / 16) * 0.38;
    const z = -0.96 + t * 1.96, hw = (shoeWidthHalf(t) + 0.013) * 0.92, cx = shoeCenterX(t);
    const y = 0.44 - (t - 0.60) * 0.26;
    mudLeft.push([cx - hw, y, z]);
    mudRight.push([cx + hw, y, z]);
  }
  stitches.push(
    G.saddleStitchRun(mudLeft, 34, 0.0032, 0.005, [-1, 0.4, 0]),
    G.saddleStitchRun(mudRight, 34, 0.0032, 0.005, [1, 0.4, 0]),
  );

  for (const s of [-1, 1]) {
    stitches.push(
      G.saddleStitchRun([
        [shoeCenterX(0.30) + s * 0.27, 0.95, -0.38],
        [shoeCenterX(0.46) + s * 0.23, 0.77, -0.05],
        [shoeCenterX(0.66) + s * 0.20, 0.57, 0.34],
      ], 32, 0.0030, 0.0048, [s * 0.8, 0.6, 0]),
      G.saddleStitchRun([
        [s * 0.28, 0.88, -0.68],
        [s * 0.29, 0.64, -0.50],
        [s * 0.28, 0.42, -0.34],
      ], 28, 0.0030, 0.0048, [s, 0.2, 0]),
    );
  }

  const laces: THREE.BufferGeometry[] = [];
  const eyelets: { pos: [number, number, number]; rot: [number, number, number] }[] = [];
  const rungPts: [[number, number, number], [number, number, number]][] = [];
  for (let r = 0; r < 8; r += 1) {
    const u = r / 7;
    const t = 0.64 - u * 0.32;
    const z = -0.96 + t * 1.96;
    const y = 0.58 + u * 0.35;
    const spread = 0.145 + (1 - u) * 0.035;
    const cx = shoeCenterX(t);
    const lp: [number, number, number] = [cx - spread, y, z];
    const rp: [number, number, number] = [cx + spread, y, z];
    rungPts.push([lp, rp]);
    eyelets.push({ pos: lp, rot: [0.4, 0, 0.6] }, { pos: rp, rot: [0.4, 0, -0.6] });
  }
  for (let r = 0; r < 7; r += 1) {
    const [l0, r0] = rungPts[r], [l1, r1] = rungPts[r + 1];
    laces.push(
      G.tube([l0, [(l0[0] + r1[0]) * 0.5, (l0[1] + r1[1]) * 0.5 + 0.024, (l0[2] + r1[2]) * 0.5 + 0.015], r1], 20, 0.013, 10, false),
      G.tube([r0, [(r0[0] + l1[0]) * 0.5, (r0[1] + l1[1]) * 0.5 + 0.014, (r0[2] + l1[2]) * 0.5 + 0.012], l1], 20, 0.013, 10, false),
    );
  }
  const [lt, rt] = rungPts[7];
  laces.push(
    G.tube([lt, [lt[0] - 0.06, lt[1] + 0.05, lt[2] + 0.06], [lt[0] - 0.09, lt[1] - 0.08, lt[2] + 0.11]], 18, 0.012, 10, false),
    G.tube([rt, [rt[0] + 0.06, rt[1] + 0.05, rt[2] + 0.06], [rt[0] + 0.09, rt[1] - 0.08, rt[2] + 0.11]], 18, 0.012, 10, false),
  );

  const hardware = G.weld([
    G.cyl(0.055, 0.055, 0.014, 32, [0, 1.00, -0.22], [0.95, 0, 0]),
    G.box(0.11, 0.026, 0.018, [0, 0.58, 0.36], [-0.45, 0, 0]),
    G.cyl(0.014, 0.012, 0.048, 14, [lt[0] - 0.09, lt[1] - 0.10, lt[2] + 0.11]),
    G.cyl(0.014, 0.012, 0.048, 14, [rt[0] + 0.09, rt[1] - 0.10, rt[2] + 0.11]),
  ]);

  return {
    plinth, outsole: G.weld(outsoleParts), midsole, airWin,
    quarterMesh, cognacPanels, obsidianOverlays,
    lacesAndStitches: G.weld([...laces, ...stitches]),
    hardware, eyelets,
  };
}

function BespokeChronographSneaker() {
  const mats = useMemo(() => buildSneakerMaterials(), []);
  const geos = useMemo(() => buildSneakerGeometries(), []);

  return (
    <group name="artisan_bespoke_sneaker_root">
      <mesh name="atelier_display_plinth" geometry={geos.plinth} material={mats.displayPlinth} receiveShadow />
      <mesh name="sneaker_micro_siped_gum_outsole" geometry={geos.outsole} material={mats.gumOutsole} castShadow receiveShadow />
      <mesh name="sneaker_sculpted_phylon_midsole" geometry={geos.midsole} material={mats.evaMidsole} castShadow receiveShadow />
      <mesh name="sneaker_air_cushion_windows" geometry={geos.airWin} material={mats.airWindow} />
      <mesh name="sneaker_ballistic_ripstop_quarter" geometry={geos.quarterMesh} material={mats.ballisticMesh} castShadow />
      <mesh name="sneaker_cognac_calfskin_panels" geometry={geos.cognacPanels} material={mats.cognacLeather} castShadow />
      <mesh name="sneaker_obsidian_nubuck_overlays" geometry={geos.obsidianOverlays} material={mats.obsidianNubuck} castShadow />
      <mesh name="sneaker_herringbone_laces_and_saddle_stitches" geometry={geos.lacesAndStitches} material={mats.braidedLace} castShadow />
      <mesh name="sneaker_anodized_medallion_and_aglets" geometry={geos.hardware} material={mats.anodizedGold} castShadow />
      <Instances name="sneaker_hex_eyelets" limit={geos.eyelets.length} material={mats.anodizedGold}>
        <torusGeometry args={[0.022, 0.007, 12, 6]} />
        {geos.eyelets.map((ey, idx) => (
          <Instance key={idx} position={ey.pos} rotation={ey.rot} />
        ))}
      </Instances>
    </group>
  );
}

export default function ArtisanBespokeChronographSneakerCanvas() {
  return (
    <Canvas shadows dpr={[1, 2]} camera={{ position: [2.2, 1.4, 2.3], fov: 36 }}>
      <color attach="background" args={["#14161d"]} />
      <ambientLight intensity={0.52} />
      <directionalLight position={[4, 6, 4]} intensity={2.7} castShadow />
      <directionalLight position={[-3, 3, -2]} intensity={1.1} color="#9ec2ff" />
      <Environment resolution={256}>
        <Lightformer intensity={2.5} position={[0, 5, 3]} scale={[5, 2, 1]} />
        <Lightformer intensity={1.6} color="#ffbc7d" position={[-3, 2, 2]} scale={[3, 2, 1]} />
      </Environment>
      <BespokeChronographSneaker />
      <ContactShadows position={[0, 0.002, 0]} opacity={0.5} scale={6} blur={2.0} />
      <OrbitControls target={[0, 0.65, 0]} />
    </Canvas>
  );
}
