import { hash2i, tileFbm2D, tileNoise2D, tileVoronoi2D } from "./geom_kit";

export type MicroPresetKind =
  | "guilloche_brass"
  | "engraved_dial"
  | "woven_odoshi_silk"
  | "damascus_steel"
  | "baroque_acanthus"
  | "chiselled_limestone"
  | "leaded_stained_glass"
  | "pebbled_leather"
  | "ballistic_ripstop"
  | "juniper_bark"
  | "raku_crackle_glaze"
  | "tsuchime_copper"
  | "walnut_checkering"
  | "kapton_foil"
  | "reptile_scales"
  | "cnc_billet_metal"
  | "volcanic_basalt"
  | "solar_microgrid";

export interface MicroMapOptions {
  preset: MicroPresetKind;
  size?: number;
  repeat?: [number, number];
  normalStrength?: number;
  primaryRgb?: [number, number, number];
  secondaryRgb?: [number, number, number];
  accentRgb?: [number, number, number];
  baseRoughness?: number;
  baseMetalness?: number;
  seed?: number;
}

const TAU = Math.PI * 2;
const clamp01 = (v: number) => (v <= 0 ? 0 : v >= 1 ? 1 : v);
const sstep = (e0: number, e1: number, x: number) => {
  const t = clamp01((x - e0) / Math.max(1e-6, e1 - e0));
  return t * t * (3 - 2 * t);
};
const mix = (a: number, b: number, t: number) => a + (b - a) * t;

export function buildMicroPbrMaps(THREE: any, opts: MicroMapOptions) {
  const size = opts.size ?? 1536;
  const rep = opts.repeat ?? [4, 4];
  const strength = opts.normalStrength ?? 3.2;
  const c0 = opts.primaryRgb ?? [0.76, 0.58, 0.26];
  const c1 = opts.secondaryRgb ?? [0.42, 0.30, 0.12];
  const c2 = opts.accentRgb ?? [0.94, 0.84, 0.56];
  const rBase = opts.baseRoughness ?? 0.34;
  const mBase = opts.baseMetalness ?? 0.85;
  const seed = opts.seed ?? 1337;
  const pxCount = size * size;

  const height = new Float32Array(pxCount);
  const albedo = new Uint8Array(pxCount * 4);
  const rough = new Uint8Array(pxCount * 4);
  const metal = new Uint8Array(pxCount * 4);
  const preset = opts.preset;
  const inv = 1 / size;

  for (let y = 0; y < size; y += 1) {
    const v = (y + 0.5) * inv;
    for (let x = 0; x < size; x += 1) {
      const u = (x + 0.5) * inv;
      const i = y * size + x;
      let h = 0.5, cr = c0[0], cg = c0[1], cb = c0[2], rg = rBase, mt = mBase;

      if (preset === "guilloche_brass") {
        const dx = u - 0.5, dy = v - 0.5;
        const rad = Math.hypot(dx, dy), ang = Math.atan2(dy, dx);
        const wave1 = Math.sin(rad * TAU * 42 + Math.sin(ang * 18) * 1.9);
        const wave2 = Math.cos(rad * TAU * 42 - Math.cos(ang * 24) * 1.7);
        const ridge = 0.5 + 0.25 * wave1 + 0.25 * wave2;
        const brush = Math.sin(rad * TAU * 180 + ang * 6) * 0.08;
        h = ridge * 0.84 + brush;
        const t = sstep(0.22, 0.86, ridge);
        cr = mix(c1[0], c2[0], t); cg = mix(c1[1], c2[1], t); cb = mix(c1[2], c2[2], t);
        rg = clamp01(rBase + (1 - t) * 0.24 - t * 0.08);
      } else if (preset === "engraved_dial") {
        const dx = u - 0.5, dy = v - 0.5;
        const rad = Math.hypot(dx, dy) * 2, ang = (Math.atan2(dy, dx) + Math.PI) / TAU;
        const deg360 = Math.abs(Math.sin(ang * 360 * Math.PI));
        const deg72 = Math.abs(Math.sin(ang * 72 * Math.PI));
        const deg12 = Math.abs(Math.sin(ang * 12 * Math.PI));
        const inFine = rad > 0.72 && rad < 0.94 ? 1 - sstep(0.0, 0.16, deg360) : 0;
        const inMid = rad > 0.64 && rad < 0.95 ? 1 - sstep(0.0, 0.09, deg72) : 0;
        const inMaj = rad > 0.54 && rad < 0.96 ? 1 - sstep(0.0, 0.055, deg12) : 0;
        const rings = 1 - sstep(0.0, 0.012, Math.min(Math.abs(rad - 0.95), Math.abs(rad - 0.71), Math.abs(rad - 0.53)));
        const turn = Math.sin(rad * 260) * 0.04;
        const engrave = Math.max(inFine * 0.55, inMid * 0.82, inMaj, rings * 0.9);
        h = 0.72 + turn - engrave * 0.62;
        cr = mix(c0[0], c1[0], engrave); cg = mix(c0[1], c1[1], engrave); cb = mix(c0[2], c1[2], engrave);
        rg = clamp01(rBase + engrave * 0.38);
        mt = clamp01(mBase - engrave * 0.25);
      } else if (preset === "woven_odoshi_silk") {
        const wu = u * 16, wv = v * 16;
        const iu = Math.floor(wu), iv = Math.floor(wv);
        const fu = wu - iu, fv = wv - iv;
        const over = ((iu + iv) & 1) === 0;
        const prof = over ? Math.sin(fu * Math.PI) * (0.72 + 0.28 * Math.sin(fv * Math.PI)) : Math.sin(fv * Math.PI) * (0.72 + 0.28 * Math.sin(fu * Math.PI));
        const fiber = over ? Math.sin(fu * TAU * 9 + fv * 2.4) : Math.sin(fv * TAU * 9 - fu * 2.4);
        h = prof * 0.82 + fiber * 0.11;
        const sheen = sstep(0.2, 0.95, prof);
        const stripe = ((over ? iu : iv) % 4 === 0) ? 1 : 0;
        const baseR = stripe ? c2[0] : c0[0], baseG = stripe ? c2[1] : c0[1], baseB = stripe ? c2[2] : c0[2];
        cr = mix(c1[0], baseR, sheen); cg = mix(c1[1], baseG, sheen); cb = mix(c1[2], baseB, sheen);
        rg = clamp01(0.62 - sheen * 0.22 + Math.abs(fiber) * 0.08);
        mt = stripe ? 0.45 : 0.04;
      } else if (preset === "damascus_steel") {
        const n1 = tileFbm2D(u, v, 8, 4, seed);
        const n2 = tileNoise2D(u * 2, v * 2, 16, seed + 31);
        const bands = Math.sin((u * 22 + v * 7 + n1 * 6.5 + n2 * 1.4) * TAU) * 0.5 + 0.5;
        const sharp = sstep(0.28, 0.72, bands);
        const grind = Math.sin((v * 240 + u * 8) * TAU) * 0.04;
        h = 0.35 + sharp * 0.52 + grind;
        cr = mix(c1[0], c2[0], sharp); cg = mix(c1[1], c2[1], sharp); cb = mix(c1[2], c2[2], sharp);
        rg = clamp01(0.42 - sharp * 0.26);
        mt = clamp01(0.84 + sharp * 0.14);
      } else if (preset === "baroque_acanthus") {
        const su = (u * 4) % 1, sv = (v * 4) % 1;
        const cx = su - 0.5, cy = sv - 0.5;
        const r = Math.hypot(cx, cy) * 2.2, a = Math.atan2(cy, cx);
        const spiral = Math.sin(r * 13.5 - a * 3.0) * Math.exp(-r * 0.55);
        const leaf = Math.sin(a * 8 + r * 5.0) * 0.35;
        const scroll = sstep(0.08, 0.42, spiral + leaf * 0.45);
        const border = 1 - sstep(0.03, 0.08, Math.min(su, 1 - su, sv, 1 - sv));
        const stipple = (hash2i(x, y, seed) - 0.5) * 0.18 * (1 - Math.max(scroll, border));
        const relief = Math.max(scroll, border * 0.88);
        h = 0.22 + relief * 0.72 + stipple;
        cr = mix(c1[0], c2[0], relief); cg = mix(c1[1], c2[1], relief); cb = mix(c1[2], c2[2], relief);
        rg = clamp01(0.58 - relief * 0.38);
        mt = clamp01(0.76 + relief * 0.22);
      } else if (preset === "chiselled_limestone") {
        const row = Math.floor(v * 8);
        const bu = (u * 4 + (row & 1) * 0.5) % 1, bv = (v * 8) % 1;
        const mortar = 1 - sstep(0.018, 0.048, Math.min(bu, 1 - bu, bv * 0.65, (1 - bv) * 0.65));
        const fbm = tileFbm2D(u, v, 12, 4, seed);
        const chisel = Math.sin((u * 95 + v * 95 + fbm * 2.2) * TAU) * 0.08;
        const [vDist, , cid] = tileVoronoi2D(u, v, 28, 0.9, seed + 17);
        const pit = (1 - sstep(0.04, 0.16, vDist)) * 0.22;
        h = (0.74 + fbm * 0.2 + chisel - pit) * (1 - mortar * 0.68);
        const blockTint = (hash2i(Math.floor(u * 4 + (row & 1) * 0.5), row, seed) - 0.5) * 0.12 + (cid - 0.5) * 0.05;
        cr = clamp01(mix(c0[0] + blockTint, c1[0], mortar + pit));
        cg = clamp01(mix(c0[1] + blockTint, c1[1], mortar + pit));
        cb = clamp01(mix(c0[2] + blockTint * 0.8, c1[2], mortar + pit));
        rg = clamp01(0.72 + mortar * 0.22 + pit * 0.15 - chisel * 0.1);
        mt = 0.02;
      } else if (preset === "leaded_stained_glass") {
        const [, edge, cid] = tileVoronoi2D(u, v, 14, 0.78, seed);
        const diamond = Math.min(Math.abs(((u * 10 + v * 10) % 1) - 0.5), Math.abs(((u * 10 - v * 10 + 10) % 1) - 0.5));
        const came = Math.max(1 - sstep(0.03, 0.075, edge), 1 - sstep(0.02, 0.05, diamond));
        const ripple = tileFbm2D(u, v, 20, 3, seed + 5) * 0.12;
        h = mix(0.38 + ripple, 0.92, came);
        const jewel = cid < 0.33 ? c0 : cid < 0.66 ? c2 : [0.14, 0.52, 0.88];
        cr = mix(jewel[0], c1[0], came); cg = mix(jewel[1], c1[1], came); cb = mix(jewel[2], c1[2], came);
        rg = mix(0.08 + ripple * 0.3, 0.52, came);
        mt = mix(0.04, 0.86, came);
      } else if (preset === "pebbled_leather") {
        const [f1, edge, cid] = tileVoronoi2D(u, v, 44, 0.88, seed);
        const pebble = sstep(0.02, 0.22, edge) * (1 - f1 * 0.32);
        const pore = 1 - sstep(0.0, 0.09, f1);
        const wrinkle = Math.sin((u * 18 + tileFbm2D(u, v, 8, 3, seed) * 3.5) * TAU) * 0.06;
        h = clamp01(0.32 + pebble * 0.56 - pore * 0.26 + wrinkle);
        const shade = 0.86 + cid * 0.18;
        cr = clamp01(mix(c1[0], c0[0] * shade, pebble));
        cg = clamp01(mix(c1[1], c0[1] * shade, pebble));
        cb = clamp01(mix(c1[2], c0[2] * shade, pebble));
        rg = clamp01(rBase + (1 - pebble) * 0.28 + pore * 0.16);
        mt = 0.03;
      } else if (preset === "ballistic_ripstop") {
        const wu = (u * 64) % 1, wv = (v * 64) % 1;
        const iu = Math.floor(u * 64), iv = Math.floor(v * 64);
        const over = ((iu + iv) & 1) === 0;
        const weave = over ? Math.sin(wu * Math.PI) : Math.sin(wv * Math.PI);
        const ribU = (iu % 8 === 0) ? 0.28 : 0, ribV = (iv % 8 === 0) ? 0.28 : 0;
        h = clamp01(0.30 + weave * 0.42 + Math.max(ribU, ribV));
        const hi = sstep(0.2, 0.9, h);
        cr = mix(c1[0], c0[0], hi); cg = mix(c1[1], c0[1], hi); cb = mix(c1[2], c0[2], hi);
        rg = clamp01(0.54 - hi * 0.16);
        mt = 0.06;
      } else if (preset === "juniper_bark") {
        const warp = tileFbm2D(u, v, 8, 4, seed);
        const strip = Math.sin((u * 26 + warp * 4.2) * TAU) * 0.5 + 0.5;
        const fissure = sstep(0.18, 0.68, strip);
        const fine = tileNoise2D(u * 4, v * 0.8, 32, seed + 19) * 0.22;
        h = clamp01(0.16 + fissure * 0.66 + fine);
        cr = mix(c1[0], c0[0], fissure); cg = mix(c1[1], c0[1], fissure); cb = mix(c1[2], c0[2], fissure);
        rg = clamp01(0.86 - fissure * 0.16);
        mt = 0.01;
      } else if (preset === "raku_crackle_glaze") {
        const [, edge, cid] = tileVoronoi2D(u, v, 22, 0.92, seed);
        const [, edge2] = tileVoronoi2D(u + 0.17, v + 0.31, 46, 0.88, seed + 71);
        const crack = Math.max(1 - sstep(0.008, 0.045, edge), (1 - sstep(0.006, 0.032, edge2)) * 0.65);
        const speckle = hash2i(x >> 1, y >> 1, seed + 3) > 0.965 ? 1 : 0;
        h = clamp01(0.82 + (cid - 0.5) * 0.06 - crack * 0.58 - speckle * 0.15);
        cr = mix(c0[0], c1[0], Math.max(crack, speckle * 0.7));
        cg = mix(c0[1], c1[1], Math.max(crack, speckle * 0.7));
        cb = mix(c0[2], c1[2], Math.max(crack, speckle * 0.7));
        rg = clamp01(0.11 + crack * 0.58 + speckle * 0.25);
        mt = 0.04;
      } else if (preset === "tsuchime_copper") {
        const [f1, edge, cid] = tileVoronoi2D(u, v, 18, 0.72, seed);
        const dish = clamp01(f1 * 1.45);
        const ridge = 1 - sstep(0.0, 0.08, edge);
        const microBrush = Math.sin((u * 180 + cid * 6) * TAU) * 0.03;
        h = clamp01(0.35 + dish * dish * 0.48 + ridge * 0.12 + microBrush);
        const pat = 1 - sstep(0.08, 0.45, dish);
        cr = mix(c0[0], c1[0], pat * 0.45); cg = mix(c0[1], c1[1], pat * 0.45); cb = mix(c0[2], c1[2], pat * 0.45);
        rg = clamp01(rBase + pat * 0.22 - ridge * 0.06);
        mt = clamp01(mBase);
      } else if (preset === "walnut_checkering") {
        const d1 = Math.abs(Math.sin((u * 36 + v * 36) * Math.PI));
        const d2 = Math.abs(Math.sin((u * 36 - v * 36) * Math.PI));
        const pyr = d1 * d2;
        const grain = tileFbm2D(u, v * 0.25, 12, 4, seed);
        h = clamp01(0.20 + pyr * 0.72 + grain * 0.08);
        const wood = sstep(0.2, 0.85, grain);
        cr = mix(c1[0], c0[0], wood) * (0.72 + pyr * 0.36);
        cg = mix(c1[1], c0[1], wood) * (0.72 + pyr * 0.36);
        cb = mix(c1[2], c0[2], wood) * (0.72 + pyr * 0.36);
        rg = clamp01(0.56 - pyr * 0.16);
        mt = 0.02;
      } else if (preset === "kapton_foil") {
        const [, e1, c1Id] = tileVoronoi2D(u, v, 12, 0.95, seed);
        const [, e2] = tileVoronoi2D(u * 2 + 0.13, v * 2 + 0.29, 20, 0.9, seed + 53);
        const crease1 = 1 - sstep(0.0, 0.14, e1);
        const crease2 = 1 - sstep(0.0, 0.10, e2);
        const crinkle = tileFbm2D(u, v, 16, 4, seed + 9) * 0.3;
        h = clamp01(0.45 + (c1Id - 0.5) * 0.24 + crease1 * 0.32 - crease2 * 0.22 + crinkle);
        const glint = clamp01(0.82 + (h - 0.5) * 0.35);
        cr = clamp01(c0[0] * glint); cg = clamp01(c0[1] * glint); cb = clamp01(c0[2] * glint);
        rg = clamp01(0.16 + crease2 * 0.18);
        mt = 0.98;
      } else if (preset === "reptile_scales") {
        const row = Math.floor(v * 24);
        const su = (u * 24 + (row & 1) * 0.5) % 1, sv = (v * 24) % 1;
        const arch = 1 - Math.hypot((su - 0.5) * 1.9, (sv - 0.42) * 1.6);
        const plate = sstep(-0.08, 0.35, arch);
        const keel = plate * Math.exp(-Math.pow((su - 0.5) * 7.5, 2)) * 0.34;
        const stria = plate * Math.sin(sv * 44) * 0.04;
        h = clamp01(0.14 + plate * 0.56 + keel + stria);
        cr = mix(c1[0], mix(c0[0], c2[0], keel * 2.2), plate);
        cg = mix(c1[1], mix(c0[1], c2[1], keel * 2.2), plate);
        cb = mix(c1[2], mix(c0[2], c2[2], keel * 2.2), plate);
        rg = clamp01(0.58 - plate * 0.32 - keel * 0.18);
        mt = 0.08;
      } else if (preset === "cnc_billet_metal") {
        const swirl = Math.sin(Math.hypot(((u * 8) % 1) - 0.5, ((v * 8) % 1) - 0.5) * TAU * 18) * 0.5 + 0.5;
        const mill = Math.sin((u * 140 + v * 12) * TAU) * 0.5 + 0.5;
        h = clamp01(0.4 + swirl * 0.32 + mill * 0.24);
        const sh = 0.88 + swirl * 0.16;
        cr = clamp01(c0[0] * sh); cg = clamp01(c0[1] * sh); cb = clamp01(c0[2] * sh);
        rg = clamp01(rBase + (1 - swirl) * 0.14);
        mt = mBase;
      } else if (preset === "volcanic_basalt") {
        const [f1, edge, cid] = tileVoronoi2D(u, v, 14, 0.92, seed);
        const [p1] = tileVoronoi2D(u * 3 + 0.17, v * 3 + 0.31, 24, 0.95, seed + 71);
        const strata = tileFbm2D(u, v * 1.4, 10, 4, seed + 19);
        const fissure = 1 - sstep(0.0, 0.09, edge);
        const pore = 1 - sstep(0.0, 0.18, p1);
        h = clamp01(0.48 + (strata - 0.5) * 0.42 + (cid - 0.5) * 0.14 - fissure * 0.34 - pore * 0.24 + f1 * 0.08);
        const tone = clamp01(0.35 + strata * 0.65 - fissure * 0.45 - pore * 0.25);
        cr = mix(c1[0], c0[0], tone); cg = mix(c1[1], c0[1], tone); cb = mix(c1[2], c0[2], tone);
        rg = clamp01(rBase + fissure * 0.12 + pore * 0.10 - strata * 0.08);
        mt = clamp01(mBase);
      } else {
        const cu = (u * 12) % 1, cv = (v * 24) % 1;
        const frame = 1 - sstep(0.025, 0.055, Math.min(cu, 1 - cu, cv, 1 - cv));
        const busbar = 1 - sstep(0.012, 0.028, Math.abs(cu - 0.25) < Math.abs(cu - 0.75) ? Math.abs(cu - 0.25) : Math.abs(cu - 0.75));
        const finger = 1 - sstep(0.0, 0.12, Math.abs(Math.sin(cv * Math.PI * 18)));
        const trace = Math.max(frame, busbar * 0.9, finger * 0.45 * (1 - frame));
        h = clamp01(0.36 + trace * 0.48);
        cr = mix(c0[0], c2[0], trace); cg = mix(c0[1], c2[1], trace); cb = mix(c0[2], c2[2], trace);
        rg = mix(0.12, 0.34, trace);
        mt = mix(0.35, 0.96, trace);
      }

      height[i] = h;
      const o = i * 4;
      albedo[o] = Math.round(clamp01(cr) * 255);
      albedo[o + 1] = Math.round(clamp01(cg) * 255);
      albedo[o + 2] = Math.round(clamp01(cb) * 255);
      albedo[o + 3] = 255;
      const rb = Math.round(clamp01(rg) * 255);
      rough[o] = rb; rough[o + 1] = rb; rough[o + 2] = rb; rough[o + 3] = 255;
      const mb = Math.round(clamp01(mt) * 255);
      metal[o] = mb; metal[o + 1] = mb; metal[o + 2] = mb; metal[o + 3] = 255;
    }
  }

  const norm = new Uint8Array(pxCount * 4);
  const scale = strength * (size / 512);
  for (let y = 0; y < size; y += 1) {
    const ym = ((y - 1 + size) % size) * size, yc = y * size, yp = ((y + 1) % size) * size;
    for (let x = 0; x < size; x += 1) {
      const xm = (x - 1 + size) % size, xp = (x + 1) % size;
      const tl = height[ym + xm], tc = height[ym + x], tr = height[ym + xp];
      const ml = height[yc + xm], mr = height[yc + xp];
      const bl = height[yp + xm], bc = height[yp + x], br = height[yp + xp];
      const dX = ((tr + 2 * mr + br) - (tl + 2 * ml + bl)) * 0.125 * scale;
      const dY = ((bl + 2 * bc + br) - (tl + 2 * tc + tr)) * 0.125 * scale;
      const nx = -dX, ny = -dY, nz = 1.0;
      const len = Math.hypot(nx, ny, nz);
      const o = (yc + x) * 4;
      norm[o] = Math.round(((nx / len) * 0.5 + 0.5) * 255);
      norm[o + 1] = Math.round(((ny / len) * 0.5 + 0.5) * 255);
      norm[o + 2] = Math.round(((nz / len) * 0.5 + 0.5) * 255);
      norm[o + 3] = 255;
    }
  }

  const mkTex = (data: Uint8Array, isSrgb: boolean) => {
    const t = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
    t.colorSpace = isSrgb ? THREE.SRGBColorSpace : THREE.NoColorSpace;
    t.wrapS = THREE.RepeatWrapping;
    t.wrapT = THREE.RepeatWrapping;
    t.repeat.set(rep[0], rep[1]);
    t.minFilter = THREE.LinearMipmapLinearFilter;
    t.magFilter = THREE.LinearFilter;
    t.generateMipmaps = true;
    t.anisotropy = 16;
    t.needsUpdate = true;
    return t;
  };

  return {
    map: mkTex(albedo, true),
    normalMap: mkTex(norm, false),
    roughnessMap: mkTex(rough, false),
    metalnessMap: mkTex(metal, false),
  };
}
