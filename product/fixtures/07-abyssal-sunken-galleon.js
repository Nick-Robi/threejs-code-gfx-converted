import * as THREE from "three/webgpu";
import {
  abs, clamp, cos, float, mix, mx_fractal_noise_float, mx_noise_float,
  mx_worley_noise_float, normalWorld, positionLocal, positionWorld, pow, sin, smoothstep, vec3,
} from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";

const V3 = (x, y, z) => new THREE.Vector3(x, y, z);
const clampNum = (x, lo, hi) => Math.max(lo, Math.min(hi, x));
const latheGeo = (pairs, segs) => new THREE.LatheGeometry(pairs.map(([r, y]) => new THREE.Vector2(r, y)), segs);
const tubeGeo = (pts, segs, rad, rSegs = 8) => new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), segs, rad, rSegs, false);
const boxGeo = (w, h, d, x = 0, y = 0, z = 0, rx = 0, ry = 0, rz = 0) => new THREE.BoxGeometry(w, h, d)
  .applyMatrix4(new THREE.Matrix4().compose(V3(x, y, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(rx, ry, rz)), V3(1, 1, 1)));

function mergeSolid(list) {
  const prepped = list.filter(Boolean).map((geo) => {
    const g = geo.index ? geo.toNonIndexed() : geo.clone();
    if (!g.getAttribute("normal")) g.computeVertexNormals();
    if (!g.getAttribute("uv")) g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(g.getAttribute("position").count * 2), 2));
    for (const k of Object.keys(g.attributes)) if (k !== "position" && k !== "normal" && k !== "uv") g.deleteAttribute(k);
    return g;
  });
  const out = mergeGeometries(prepped, false);
  for (const g of prepped) g.dispose();
  out.computeBoundingBox();
  out.computeBoundingSphere();
  return out;
}

function pushQuad(pos, uvs, a, b, c, d, ctr, u0, u1, v0, v1) {
  const n = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
  const fwd = n.dot(V3((a.x + b.x + c.x + d.x) * 0.25 - ctr.x, (a.y + b.y + c.y + d.y) * 0.25 - ctr.y, (a.z + b.z + c.z + d.z) * 0.25 - ctr.z)) >= 0;
  const pts = fwd ? [a, b, c, a, c, d] : [a, d, c, a, c, b];
  const tc = fwd ? [u0, v0, u1, v0, u1, v1, u0, v0, u1, v1, u0, v1] : [u0, v0, u0, v1, u1, v1, u0, v0, u1, v1, u1, v0];
  for (const p of pts) pos.push(p.x, p.y, p.z);
  for (let i = 0; i < 12; i += 1) uvs.push(tc[i]);
}

function finishBuf(pos, uvs) {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute("uv", new THREE.Float32BufferAttribute(uvs, 2));
  g.computeVertexNormals();
  return g;
}

function ribbonSolid(rails) {
  const [pos, uvs, n] = [[], [], rails[0].length - 1];
  const ctr = (i) => rails[0][i].clone().add(rails[1][i]).add(rails[2][i]).add(rails[3][i]).multiplyScalar(0.25);
  for (let i = 0; i < n; i += 1) {
    const c = ctr(i).add(ctr(i + 1)).multiplyScalar(0.5);
    for (let f = 0; f < 4; f += 1) pushQuad(pos, uvs, rails[f][i], rails[f][i + 1], rails[(f + 1) % 4][i + 1], rails[(f + 1) % 4][i], c, i / n, (i + 1) / n, 0, 1);
  }
  pushQuad(pos, uvs, rails[0][0], rails[1][0], rails[2][0], rails[3][0], ctr(0).lerp(ctr(1), 0.35), 0, 1, 0, 1);
  pushQuad(pos, uvs, rails[0][n], rails[3][n], rails[2][n], rails[1][n], ctr(n).lerp(ctr(n - 1), 0.35), 0, 1, 0, 1);
  return finishBuf(pos, uvs);
}

function addQuad(pos, uvs, a, b, c, d, outRef, u0, u1, v0, v1) {
  const n = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
  const fwd = n.dot(outRef) >= 0;
  const pts = fwd ? [a, b, c, a, c, d] : [a, d, c, a, c, b];
  const tc = fwd ? [u0, v0, u1, v0, u1, v1, u0, v0, u1, v1, u0, v1] : [u0, v0, u0, v1, u1, v1, u0, v0, u1, v1, u1, v0];
  for (const p of pts) pos.push(p.x, p.y, p.z);
  for (let i = 0; i < 12; i += 1) uvs.push(tc[i]);
}

function sheetSolid(topG, botG, segU, segV) {
  const [pos, uvs] = [[], []];
  for (let iu = 0; iu < segU; iu += 1) {
    for (let iv = 0; iv < segV; iv += 1) {
      const topOut = topG[iu][iv].clone().add(topG[iu + 1][iv + 1]).sub(botG[iu][iv]).sub(botG[iu + 1][iv + 1]);
      addQuad(pos, uvs, topG[iu][iv], topG[iu + 1][iv], topG[iu + 1][iv + 1], topG[iu][iv + 1], topOut, iu / segU, (iu + 1) / segU, iv / segV, (iv + 1) / segV);
      addQuad(pos, uvs, botG[iu][iv], botG[iu][iv + 1], botG[iu + 1][iv + 1], botG[iu + 1][iv], topOut.clone().negate(), iu / segU, (iu + 1) / segU, iv / segV, (iv + 1) / segV);
    }
    const side0Out = topG[iu][0].clone().sub(topG[iu][1]).add(botG[iu + 1][0]).sub(botG[iu + 1][1]);
    addQuad(pos, uvs, topG[iu][0], topG[iu + 1][0], botG[iu + 1][0], botG[iu][0], side0Out, iu / segU, (iu + 1) / segU, 0, 1);
    const side1Out = topG[iu][segV].clone().sub(topG[iu][segV - 1]).add(botG[iu + 1][segV]).sub(botG[iu + 1][segV - 1]);
    addQuad(pos, uvs, topG[iu][segV], botG[iu][segV], botG[iu + 1][segV], topG[iu + 1][segV], side1Out, iu / segU, (iu + 1) / segU, 0, 1);
  }
  for (let iv = 0; iv < segV; iv += 1) {
    const u0Out = topG[0][iv].clone().sub(topG[1][iv]).add(botG[0][iv + 1]).sub(botG[1][iv + 1]);
    addQuad(pos, uvs, topG[0][iv], botG[0][iv], botG[0][iv + 1], topG[0][iv + 1], u0Out, 0, 1, iv / segV, (iv + 1) / segV);
    const u1Out = topG[segU][iv].clone().sub(topG[segU - 1][iv]).add(botG[segU][iv + 1]).sub(botG[segU - 1][iv + 1]);
    addQuad(pos, uvs, topG[segU][iv], topG[segU][iv + 1], botG[segU][iv + 1], botG[segU][iv], u1Out, 0, 1, iv / segV, (iv + 1) / segV);
  }
  return finishBuf(pos, uvs);
}

const hullZ = (u) => -2.65 + u * 5.55;
const hullKeelY = (u) => -0.58 + Math.pow(Math.max(0, (u - 0.72) / 0.28), 2) * 0.62 + Math.pow(Math.max(0, (0.14 - u) / 0.14), 2) * 0.24;
const hullSheerY = (u) => 0.78 + Math.pow(Math.max(0, (0.34 - u) / 0.34), 1.65) * 0.74 + Math.pow(Math.max(0, (u - 0.72) / 0.28), 1.6) * 0.42 - Math.sin(u * Math.PI) * 0.12;
const hullHalfBeam = (u, v) => Math.max(0.03, Math.max(0.04, 0.31 * Math.pow(1 - u, 1.5) + Math.sin(Math.pow(clampNum(u, 0.001, 0.999), 0.78) * Math.PI) * 0.9) * Math.pow(Math.sin(clampNum(v, 0.02, 1.0) * Math.PI * 0.58), 0.72) * (v > 0.64 ? 1.0 - 0.17 * Math.pow((v - 0.64) / 0.36, 1.7) : 1.0));
const hullPt = (side, u, v, inset = 0) => V3(side * Math.max(0.02, hullHalfBeam(u, v) - inset), hullKeelY(u) + (hullSheerY(u) - hullKeelY(u)) * v, hullZ(u));
const makePbrNode = (opts, col, rough, metal, emissive = null) => Object.assign(new THREE.MeshPhysicalNodeMaterial(opts), { colorNode: col, roughnessNode: rough, metalnessNode: metal }, emissive ? { emissiveNode: emissive } : {});

function createMaterials() {
  const grain = sin(positionWorld.z.mul(22.0).add(mx_fractal_noise_float(positionWorld.mul(4.5), 3, 2.0, 0.5).mul(3.4))).mul(0.5).add(0.5);
  const seam = smoothstep(0.04, 0.22, abs(sin(positionWorld.y.mul(26.0))));
  const moss = smoothstep(0.34, 0.78, normalWorld.y.add(mx_fractal_noise_float(positionWorld.mul(2.4), 3, 2.0, 0.5).mul(0.32)));
  const patina = smoothstep(0.36, 0.74, mx_fractal_noise_float(positionWorld.mul(4.2), 3, 2.1, 0.5).mul(0.5).add(0.5).add(normalWorld.y.mul(0.25)));
  const weave = sin(positionWorld.x.mul(52.0)).mul(cos(positionWorld.y.mul(52.0))).mul(0.5).add(0.5);
  const stain = mx_noise_float(positionWorld.mul(2.1)).mul(0.5).add(0.5);
  const glowBand = clamp(float(1.0).sub(abs(positionLocal.y).mul(2.2)), 0.25, 1.0);
  const pores = clamp(mx_worley_noise_float(positionWorld.mul(7.5)), 0.0, 1.0);
  const polyp = pow(smoothstep(0.62, 0.96, float(1.0).sub(pores).mul(clamp(normalWorld.y.add(0.5), 0.0, 1.0))), float(2.0));
  const kelpV = mx_noise_float(positionWorld.mul(3.6)).mul(0.5).add(0.5);
  const mDorsal = smoothstep(-0.18, 0.26, normalWorld.y);
  const mSpot = smoothstep(0.58, 0.84, mx_noise_float(positionLocal.mul(5.2)).mul(0.5).add(0.5));
  const silt = smoothstep(0.45, 0.85, normalWorld.y.add(mx_fractal_noise_float(positionWorld.mul(1.8), 3, 2.0, 0.5).mul(0.28)));
  return {
    oakMat: makePbrNode({ clearcoat: 0.34, clearcoatRoughness: 0.44, ior: 1.46 }, mix(mix(vec3(0.09, 0.065, 0.045), vec3(0.24, 0.165, 0.105), grain).mul(mix(float(0.55), float(1.0), seam)), vec3(0.08, 0.23, 0.14), moss.mul(0.68)), clamp(float(0.62).add(moss.mul(0.24)).sub(grain.mul(0.14)), 0.42, 0.94), float(0.02)),
    darkOakMat: makePbrNode({ clearcoat: 0.22, clearcoatRoughness: 0.56 }, mix(vec3(0.06, 0.045, 0.032), vec3(0.15, 0.105, 0.065), grain), clamp(float(0.74).sub(grain.mul(0.12)), 0.52, 0.92), float(0.03)),
    bronzeMat: makePbrNode({ clearcoat: 0.28, clearcoatRoughness: 0.48 }, mix(vec3(0.52, 0.36, 0.17), vec3(0.13, 0.44, 0.39), patina), clamp(mix(float(0.26), float(0.78), patina), 0.2, 0.88), clamp(mix(float(0.86), float(0.18), patina), 0.12, 0.92)),
    sailRopeMat: makePbrNode({ sheen: 0.3, sheenRoughness: 0.85 }, mix(vec3(0.24, 0.27, 0.22), vec3(0.58, 0.52, 0.41), stain.mul(0.75).add(weave.mul(0.25))), clamp(float(0.84).add(weave.mul(0.1)), 0.76, 0.96), float(0.0)),
    lanternMat: makePbrNode({ clearcoat: 0.92, clearcoatRoughness: 0.1 }, mix(vec3(0.95, 0.48, 0.12), vec3(1.0, 0.86, 0.45), glowBand), float(0.14), float(0.05), vec3(1.0, 0.58, 0.14).mul(glowBand.mul(3.1))),
    coralMat: makePbrNode({ clearcoat: 0.25, clearcoatRoughness: 0.5 }, mix(vec3(0.56, 0.18, 0.24), vec3(0.84, 0.44, 0.28), pores), clamp(float(0.58).add(pores.mul(0.28)), 0.4, 0.92), float(0.0), vec3(0.12, 0.88, 0.94).mul(polyp.mul(2.1))),
    kelpMat: makePbrNode({ clearcoat: 0.52, clearcoatRoughness: 0.24 }, mix(vec3(0.05, 0.22, 0.11), vec3(0.24, 0.48, 0.19), kelpV), clamp(float(0.32).add(kelpV.mul(0.18)), 0.24, 0.56), float(0.0)),
    mantaMat: makePbrNode({ clearcoat: 0.82, clearcoatRoughness: 0.15, ior: 1.44 }, mix(vec3(0.76, 0.82, 0.85), mix(vec3(0.07, 0.13, 0.22), vec3(0.34, 0.48, 0.58), mSpot.mul(0.52)), mDorsal), clamp(mix(float(0.32), float(0.22), mDorsal), 0.18, 0.42), float(0.04)),
    reefMat: makePbrNode({ clearcoat: 0.14, clearcoatRoughness: 0.72 }, mix(vec3(0.08, 0.11, 0.14), vec3(0.27, 0.31, 0.28), silt), clamp(float(0.82).add(silt.mul(0.12)), 0.72, 0.96), float(0.03)),
  };
}

function buildReefBaseGeo() {
  const mound = latheGeo([[0.01, 0], [3.35, 0], [3.12, 0.26], [2.58, 0.56], [1.75, 0.8], [0.85, 0.72], [0.01, 0.64]], 44).scale(0.84, 1, 1.24);
  const p = mound.getAttribute("position");
  for (let i = 0; i < p.count; i += 1) {
    const [x, y, z] = [p.getX(i), p.getY(i), p.getZ(i)];
    if (y > 0.05) p.setY(i, Math.max(0.02, y + (Math.sin(x * 2.1 + z * 1.4) * 0.11 + Math.cos(z * 2.8 - x * 1.6) * 0.08 + Math.sin(Math.hypot(x * 0.9, z * 0.7) * 3.4) * 0.05) * Math.min(1, y * 1.9)));
  }
  mound.computeVertexNormals();
  const rockData = [[-1.7, 0.36, -1.6, 0.62, 0.42, 0.55], [1.65, 0.3, 1.35, 0.58, 0.36, 0.64], [1.82, 0.34, -0.7, 0.52, 0.44, 0.48], [-1.55, 0.38, 1.55, 0.54, 0.38, 0.52], [0.25, 0.38, 2.75, 0.68, 0.34, 0.46], [-0.45, 0.4, -2.55, 0.64, 0.4, 0.52]];
  return mergeSolid([mound, ...rockData.map(([x, y, z, sx, sy, sz]) => {
    const r = new THREE.IcosahedronGeometry(1, 2);
    const rp = r.getAttribute("position");
    for (let i = 0; i < rp.count; i += 1) {
      const [vx, vy, vz] = [rp.getX(i), rp.getY(i), rp.getZ(i)];
      const f = 0.82 + 0.18 * Math.sin(vx * 4.3 + vz * 3.7) * Math.cos(vy * 3.9);
      rp.setXYZ(i, vx * sx * f + x, Math.max(0.02, vy * sy * f + y), vz * sz * f + z);
    }
    r.computeVertexNormals();
    return r;
  })]);
}

const buildPlankSeg = (side, v0, v1, uA, uB, segs, thick, proud = 0) => {
  const us = Array.from({ length: segs + 1 }, (_, i) => uA + ((uB - uA) * i) / segs);
  const locThick = (u, v) => Math.min(thick, Math.max(0.012, hullHalfBeam(u, v) * 0.45));
  return ribbonSolid([us.map((u) => hullPt(side, u, v0, -proud)), us.map((u) => hullPt(side, u, v1, -proud)), us.map((u) => hullPt(side, u, v1, locThick(u, v1))), us.map((u) => hullPt(side, u, v0, locThick(u, v0)))]);
};

function buildHullAndStructure() {
  const [oak, dark, glass] = [[], [], []];
  for (const side of [-1, 1]) {
    for (let s = 0; s < 16; s += 1) {
      const [v0, v1] = [s / 16 + 0.004, (s + 1) / 16 - 0.004];
      if (side === 1 && s >= 4 && s <= 11) {
        const [uA, uB] = [0.39 + Math.sin(s * 2.7) * 0.042, 0.64 + Math.cos(s * 3.1) * 0.04];
        oak.push(buildPlankSeg(side, v0, v1, 0, uA, 14, 0.068), buildPlankSeg(side, v0, v1, uB, 1, 14, 0.068), buildPlankSeg(side, v0 - 0.03, v1 - 0.03, uA - 0.018, uA + 0.052, 3, 0.010, 0.016));
      } else oak.push(buildPlankSeg(side, v0, v1, 0, 1, 28, 0.068));
    }
    dark.push(tubeGeo(Array.from({ length: 27 }, (_, i) => {
      const p = hullPt(side, i / 26, 1.0, 0.034);
      p.y += 0.038;
      return p;
    }), 30, 0.046, 8));
  }
  dark.push(tubeGeo([...Array.from({ length: 25 }, (_, i) => V3(0, hullKeelY(i / 24) - 0.05, hullZ(i / 24))), V3(0, 0.62, 3.12), V3(0, 1.18, 3.38)], 34, 0.088, 10), boxGeo(0.1, 0.85, 0.36, 0, -0.08, -2.86, 0.14, 0.22, 0));
  for (let r = 0; r < 17; r += 1) {
    const u = 0.05 + (r / 16) * 0.88;
    for (const side of [-1, 1]) dark.push(tubeGeo(Array.from({ length: 13 }, (_, k) => hullPt(side, u, (k / 12) * 0.94, 0.118)), 14, 0.036, 7));
    const dv = u < 0.3 ? 0.72 : u > 0.76 ? 0.78 : 0.66;
    const beamY = r === 0 ? 0.7475 : r >= 4 && r <= 12 ? 0.2271 : hullKeelY(u) + (hullSheerY(u) - hullKeelY(u)) * dv - 0.05;
    if (r % 2 === 0) dark.push(boxGeo((hullHalfBeam(u, (beamY - hullKeelY(u)) / (hullSheerY(u) - hullKeelY(u))) - 0.1) * 2, 0.065, 0.075, 0, beamY, hullZ(u)));
  }
  for (let p = -6; p <= 6; p += 1) {
    const [uMin, uMax] = [0.05 + Math.abs(p) * 0.025, 0.84 - Math.abs(p) * 0.05];
    for (const [ua, ub] of Math.abs(p) <= 2 ? [[uMin, 0.42], [0.58, uMax]] : [[uMin, uMax]]) if (ub > ua + 0.05) oak.push(boxGeo(0.118, 0.048, hullZ(ub) - hullZ(ua), p * 0.132, 0.26 + p * 0.0012 + Math.sin(p * 1.9 + ua * 6.0) * 0.012, (hullZ(ua) + hullZ(ub)) * 0.5));
    if (Math.abs(p) <= 4) oak.push(boxGeo(0.115, 0.046, 1.52, p * 0.13, 0.78, -1.86));
    if (Math.abs(p) <= 2) oak.push(boxGeo(0.112, 0.046, 0.84, p * 0.13, 0.59 + (p % 2 === 0 ? 0.004 : -0.004), 2.14));
  }
  dark.push(boxGeo(0.76, 0.14, 0.06, 0, 0.33, -0.34), boxGeo(0.76, 0.14, 0.06, 0, 0.33, 0.58), boxGeo(0.06, 0.1455, 0.96, -0.38, 0.32725, 0.12), boxGeo(0.06, 0.1455, 0.96, 0.38, 0.32725, 0.12), boxGeo(1.18, 0.08, 0.14, 0, 1.48, hullZ(0) - 0.088, -0.14), boxGeo(1.26, 0.08, 0.14, 0, 0.92, hullZ(0) - 0.058, -0.14));
  for (let g = -3; g <= 3; g += 1) dark.push(boxGeo(0.024, 0.024, 0.90, g * 0.1, 0.36, 0.12), boxGeo(0.76, 0.024, 0.024, 0, 0.38, 0.12 + g * 0.12));
  for (let s = 0; s < 10; s += 1) oak.push(boxGeo(hullHalfBeam(0, 0.06 + (s / 10) * 0.92) * 2.02, 0.145, 0.075, 0, hullKeelY(0) + (hullSheerY(0) - hullKeelY(0)) * (0.06 + (s / 10) * 0.92), hullZ(0) - 0.02, -0.14));
  for (const wx of [-0.34, 0, 0.34]) {
    glass.push(boxGeo(0.216, 0.30, 0.024, wx, 1.18, hullZ(0) - 0.068, -0.14));
    dark.push(boxGeo(0.26, 0.04, 0.07, wx, 1.36, hullZ(0) - 0.086, -0.14), boxGeo(0.26, 0.04, 0.07, wx, 1.0, hullZ(0) - 0.068, -0.14), boxGeo(0.032, 0.33, 0.062, wx - 0.12, 1.18, hullZ(0) - 0.078, -0.14), boxGeo(0.032, 0.33, 0.062, wx + 0.12, 1.18, hullZ(0) - 0.078, -0.14), boxGeo(0.020, 0.35, 0.075, wx, 1.18, hullZ(0) - 0.0875, -0.14));
  }
  for (const side of [-1, 1]) {
    const railPts = [];
    for (let b = 0; b < 7; b += 1) {
      const zB = -2.52 + b * 0.22;
      const uB = (zB + 2.65) / 5.55;
      const xB = side * (hullHalfBeam(uB, 0.96) - 0.05);
      const ySheer = hullSheerY(uB);
      dark.push(boxGeo(0.045, 0.24, 0.045, xB, ySheer + 0.06, zB));
      railPts.push(V3(xB, ySheer + 0.17, zB));
    }
    dark.push(tubeGeo(railPts, 14, 0.026, 8));
  }
  dark.push(new THREE.TorusGeometry(0.24, 0.022, 10, 24).translate(0, 1.12, -1.55), ...Array.from({ length: 8 }, (_, sp) => boxGeo(0.022, 0.56, 0.022, 0, 1.12, -1.55, 0, 0, (sp / 8) * Math.PI * 2)));
  return { oakGeo: mergeSolid(oak), darkGeo: mergeSolid(dark), glassGeo: mergeSolid(glass) };
}

function buildSternLantern(bronzeMat, lanternMat) {
  const pivot = Object.assign(new THREE.Group(), { name: "stern_lantern_pivot" });
  pivot.position.set(0, 1.72, -2.96);
  const cap = [[0.004, -0.05], [0.13, -0.05], [0.18, -0.02], [0.14, 0.04], [0.04, 0.12], [0.004, 0.18]];
  const frame = Object.assign(new THREE.Mesh(mergeSolid([
    latheGeo(cap, 12).translate(0, -0.16, 0), latheGeo(cap, 12).rotateX(Math.PI).scale(0.88, 0.72, 0.88).translate(0, -0.46, 0),
    tubeGeo([V3(0, 0, 0.24), V3(0, 0.12, 0.12), V3(0, 0.02, 0)], 12, 0.022, 8),
    ...Array.from({ length: 6 }, (_, i) => boxGeo(0.018, 0.3, 0.018, Math.cos((i / 6) * Math.PI * 2) * 0.125, -0.32, Math.sin((i / 6) * Math.PI * 2) * 0.125, 0, -(i / 6) * Math.PI * 2, 0)),
  ]), bronzeMat), { name: "stern_lantern_frame" });
  pivot.add(frame, Object.assign(new THREE.Mesh(new THREE.CylinderGeometry(0.105, 0.088, 0.25, 12, 4).translate(0, -0.32, 0), lanternMat), { name: "stern_lantern_core" }));
  return pivot;
}

function buildMastsAndRigging() {
  const [spars, cloth, fBase, fTop] = [[], [], V3(0, 0.24, 1.18), V3(0.08, 3.62, 1.38)];
  const [nestPos, mainBreak, mizTop, bowTip] = [fBase.clone().lerp(fTop, 0.68), V3(-0.04, 1.82, -0.38), V3(-0.04, 2.26, -2.02), V3(0.02, 1.72, 4.18)];
  spars.push(
    tubeGeo([fBase, fBase.clone().lerp(fTop, 0.5), fTop], 22, 0.092, 14),
    new THREE.CylinderGeometry(0.32, 0.24, 0.18, 12, 2).translate(nestPos.x, nestPos.y, nestPos.z),
    new THREE.TorusGeometry(0.31, 0.022, 8, 18).rotateX(Math.PI * 0.5).translate(nestPos.x, nestPos.y + 0.16, nestPos.z),
    tubeGeo([V3(0, 0.22, -0.35), mainBreak], 14, 0.11, 14),
    tubeGeo([V3(-0.08, 1.38, -0.45), V3(0.55, 0.92, -0.68), V3(1.18, 0.44, -0.92)], 14, 0.086, 12),
    tubeGeo([V3(0, 0.78, -1.92), mizTop], 14, 0.066, 10),
    tubeGeo([V3(0, 0.76, 2.28), V3(0.01, 1.24, 3.24), bowTip], 16, 0.062, 10),
    tubeGeo([V3(-0.56, 1.46, 3.55), V3(0.02, 1.48, 3.62), V3(0.56, 1.42, 3.66)], 10, 0.032, 8),
    ...Array.from({ length: 6 }, (_, h) => { const p = fBase.clone().lerp(fTop, 0.14 + h * 0.14); return new THREE.TorusGeometry(0.102, 0.018, 8, 16).rotateX(Math.PI * 0.5).translate(p.x, p.y, p.z); }),
    ...Array.from({ length: 7 }, (_, sp) => new THREE.ConeGeometry(0.032, 0.26 + (sp % 3) * 0.09, 6).translate(mainBreak.x + Math.cos((sp / 7) * Math.PI * 2) * 0.045, mainBreak.y + 0.04 + sp * 0.012, mainBreak.z + Math.sin((sp / 7) * Math.PI * 2) * 0.045)),
  );
  for (const [t, w, yaw, drop] of [[0.54, 2.1, 0.26, 0.85], [0.84, 1.45, -0.18, 0.58]]) {
    const yc = fBase.clone().lerp(fTop, t);
    const [dx, dz, segX, segY, gF, gB, nOff] = [Math.cos(yaw) * w * 0.5, Math.sin(yaw) * w * 0.5, 14, 9, [], [], V3(0, 0, 0.022).applyAxisAngle(V3(0, 1, 0), yaw)];
    spars.push(tubeGeo([V3(yc.x - dx, yc.y - 0.06, yc.z - dz), V3(yc.x, yc.y + 0.02, yc.z + 0.06), V3(yc.x + dx, yc.y + 0.05, yc.z + dz)], 14, 0.044, 10));
    for (let iy = 0; iy <= segY; iy += 1) {
      const [v, rF, rB] = [iy / segY, [], []];
      for (let ix = 0; ix <= segX; ix += 1) {
        const u = ix / segX;
        const fold = V3((u - 0.5) * w * 0.86, yc.y - 0.02 - v * drop * (0.78 + (Math.sin(u * 19) * 0.12 + Math.cos(u * 11) * 0.08) * v), Math.sin(v * Math.PI) * 0.22 + Math.sin(u * Math.PI * 3) * 0.06 * v).applyAxisAngle(V3(0, 1, 0), yaw);
        fold.z += yc.z + 0.06;
        rF.push(fold);
        rB.push(fold.clone().sub(nOff));
      }
      gF.push(rF);
      gB.push(rB);
    }
    cloth.push(sheetSolid(gF, gB, segY, segX));
  }
  for (const [a, b, sag] of [[fTop, bowTip, 0.22], [nestPos, V3(0, 1.24, 3.24), 0.18], [fTop, mizTop, 0.34], [nestPos, mainBreak, 0.26], [mizTop, V3(0, 1.46, -2.62), 0.16], [nestPos, hullPt(-1, 0.68, 0.98), 0.12], [nestPos, hullPt(1, 0.68, 0.98), 0.12], [nestPos, hullPt(-1, 0.58, 0.98), 0.14], [nestPos, hullPt(1, 0.58, 0.98), 0.14], [mizTop, hullPt(-1, 0.14, 0.98), 0.12], [mizTop, hullPt(1, 0.14, 0.98), 0.12]]) {
    cloth.push(tubeGeo([a, a.clone().lerp(b, 0.5).add(V3(0, -sag, 0)), b], 16, 0.013, 6));
  }
  return { sparGeo: mergeSolid(spars), clothGeo: mergeSolid(cloth) };
}

function buildBroadsideCannons() {
  const [bronze, wood] = [[], []];
  const prof = [[0.004, 0], [0.035, 0.02], [0.024, 0.06], [0.095, 0.09], [0.088, 0.28], [0.096, 0.31], [0.078, 0.33], [0.066, 0.64], [0.086, 0.72], [0.056, 0.76], [0.044, 0.74], [0.042, 0.58]];
  for (const side of [-1, 1]) for (const u of [0.34, 0.52, 0.7]) {
    const [x, y, z] = [side * (hullHalfBeam(u, 0.7) - 0.14), 0.452, hullZ(u)];
    bronze.push(latheGeo(prof, 18).rotateZ(side > 0 ? -Math.PI * 0.5 : Math.PI * 0.5).translate(x - side * 0.24, y + 0.08, z), new THREE.CylinderGeometry(0.026, 0.026, 0.28, 10).rotateX(Math.PI * 0.5).translate(x + side * 0.02, y + 0.07, z));
    wood.push(boxGeo(0.42, 0.13, 0.05, x - side * 0.17, y - 0.02, z - 0.095), boxGeo(0.42, 0.13, 0.05, x - side * 0.17, y - 0.02, z + 0.095), boxGeo(0.36, 0.05, 0.19, x - side * 0.17, y - 0.08, z));
    for (const dx of [-0.14, 0.12]) for (const dz of [-0.119, 0.119]) wood.push(new THREE.CylinderGeometry(0.052, 0.052, 0.036, 12).rotateX(Math.PI * 0.5).translate(x - side * 0.17 + dx, y - 0.11, z + dz));
  }
  return { cannonBronzeGeo: mergeSolid(bronze), carriageWoodGeo: mergeSolid(wood) };
}

function buildCoralClusters() {
  const parts = [];
  const sites = [[0.88, 0.84, 0.15, 1.0], [0.96, 0.64, 0.72, 0.85], [-1.05, 0.56, -1.15, 0.92], [0.62, 0.52, 2.38, 0.88], [-0.95, 0.58, 1.24, 0.95], [1.42, 0.48, -1.35, 1.05], [-1.42, 0.46, 0.48, 0.9], [0.18, 0.6, -2.42, 0.86]];
  const spProf = [[0.004, 0], [0.11, 0.02], [0.15, 0.14], [0.12, 0.34], [0.085, 0.38], [0.065, 0.24], [0.004, 0.18]];
  sites.forEach(([x, y, z, s], idx) => {
    for (let b = 0; b < 5; b += 1) {
      const a = (b / 5) * Math.PI * 2 + idx * 0.7;
      const p2 = V3(x + Math.cos(a + 0.3) * 0.28 * s, y + 0.42 * s, z + Math.sin(a + 0.3) * 0.28 * s);
      parts.push(tubeGeo([V3(x, y, z), V3(x + Math.cos(a) * 0.16 * s, y + 0.18 * s, z + Math.sin(a) * 0.16 * s), p2], 10, 0.032 * s, 7), new THREE.IcosahedronGeometry(0.048 * s, 1).translate(p2.x, p2.y, p2.z));
    }
    parts.push(latheGeo(spProf, 14).scale(s, s, s).translate(x + 0.18 * s, y - 0.02, z - 0.12 * s));
  });
  return mergeSolid(parts);
}

function buildKelpStalk(height, phase, kelpMat, idx) {
  const pivot = Object.assign(new THREE.Group(), { name: `kelp_stalk_${idx}` });
  const curve = new THREE.CatmullRomCurve3(Array.from({ length: 11 }, (_, i) => V3(Math.sin((i / 10) * 4.5 + phase) * 0.14 * (i / 10), (i / 10) * height, Math.cos((i / 10) * 3.8 + phase) * 0.12 * (i / 10))));
  const parts = [new THREE.TubeGeometry(curve, 18, 0.022, 6, false)];
  for (let f = 1; f <= 8; f += 1) {
    const [base, yaw, rails] = [curve.getPointAt(f / 9), f * 2.2 + phase, [[], [], [], []]];
    const [cx, sz] = [Math.cos(yaw), Math.sin(yaw)];
    for (let k = 0; k <= 6; k += 1) {
      const [s, w] = [k / 6, 0.068 * Math.sin((k / 6) * Math.PI) + 0.008];
      const [p, sd] = [V3(base.x + cx * s * 0.44, base.y + s * 0.16 - s * s * 0.08, base.z + sz * s * 0.44), V3(-sz * w, Math.sin(s * 5 + f) * 0.035, cx * w)];
      rails[0].push(p.clone().sub(sd));
      rails[1].push(p.clone().add(sd));
      rails[2].push(p.clone().add(sd).add(V3(0, 0.012, 0)));
      rails[3].push(p.clone().sub(sd).add(V3(0, 0.012, 0)));
    }
    parts.push(ribbonSolid(rails));
  }
  pivot.add(Object.assign(new THREE.Mesh(mergeSolid(parts), kelpMat), { name: `kelp_fronds_${idx}` }));
  return pivot;
}

function buildMantaRay(mantaMat) {
  const root = Object.assign(new THREE.Group(), { name: "manta_ray_group" });
  const body = Object.assign(new THREE.Mesh(mergeSolid([new THREE.SphereGeometry(0.28, 22, 16).scale(0.88, 0.36, 1.85), ...[-1, 1].map((s) => tubeGeo([V3(s * 0.16, 0.01, 0.36), V3(s * 0.21, -0.01, 0.56), V3(s * 0.14, -0.03, 0.72)], 10, 0.036, 8))]), mantaMat), { name: "manta_body" });
  const tail = Object.assign(new THREE.Mesh(tubeGeo([V3(0, 0, -0.42), V3(0, -0.04, -0.96), V3(0.03, 0.02, -1.52), V3(0, -0.02, -1.96)], 18, 0.024, 8), mantaMat), { name: "manta_tail" });
  const makeWing = (side) => {
    const [segU, segV, topG, botG] = [18, 12, [], []];
    for (let iu = 0; iu <= segU; iu += 1) {
      const [u, rT, rB] = [iu / segU, [], []];
      const [leadZ, trailZ] = [0.42 - u * 0.50 - Math.pow(u, 2.2) * 0.14, -0.44 + u * 0.14];
      for (let iv = 0; iv <= segV; iv += 1) {
        const [v, env] = [iv / segV, Math.sin((iv / segV) * Math.PI) * Math.pow(1 - u, 0.72)];
        const [thick, cam] = [0.012 + 0.095 * env, 0.045 * Math.sin(u * Math.PI * 0.85) + 0.025 * env];
        rT.push(V3(side * (0.006 + u * 1.174), cam + thick * 0.65, trailZ + (leadZ - trailZ) * v));
        rB.push(V3(side * (0.006 + u * 1.174), cam - thick * 0.45, trailZ + (leadZ - trailZ) * v));
      }
      topG.push(rT);
      botG.push(rB);
    }
    return sheetSolid(topG, botG, segU, segV);
  };
  const [wingL, wingR] = [Object.assign(new THREE.Mesh(makeWing(-1), mantaMat), { name: "manta_wing_left" }), Object.assign(new THREE.Mesh(makeWing(1), mantaMat), { name: "manta_wing_right" })];
  root.add(body, tail, wingL, wingR);
  return { root, wingL, wingR, tailMesh: tail };
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "abyssal_sunken_galleon_scene" });
  const [mats, root, ship] = [createMaterials(), Object.assign(new THREE.Group(), { name: "abyssal_sunken_galleon_root" }), Object.assign(new THREE.Group(), { name: "sunken_galleon_hull_group" })];
  ship.position.set(0, 1.08, 0);
  ship.rotation.set(0.055, 0.04, -0.17);
  const addM = (p, geo, mat, name) => p.add(Object.assign(new THREE.Mesh(geo, mat), { name }));
  const { oakGeo, darkGeo, glassGeo } = buildHullAndStructure();
  const { sparGeo, clothGeo } = buildMastsAndRigging();
  const { cannonBronzeGeo, carriageWoodGeo } = buildBroadsideCannons();
  addM(root, buildReefBaseGeo(), mats.reefMat, "abyssal_reef_mound");
  addM(ship, oakGeo, mats.oakMat, "galleon_oak_planking");
  addM(ship, darkGeo, mats.darkOakMat, "galleon_ribs_and_keel");
  addM(ship, glassGeo, mats.lanternMat, "stern_gallery_windows");
  addM(ship, sparGeo, mats.darkOakMat, "galleon_masts_and_yards");
  addM(ship, clothGeo, mats.sailRopeMat, "galleon_sails_and_rigging");
  addM(ship, cannonBronzeGeo, mats.bronzeMat, "broadside_bronze_cannons");
  addM(ship, carriageWoodGeo, mats.darkOakMat, "broadside_gun_carriages");
  const lanternPivot = buildSternLantern(mats.bronzeMat, mats.lanternMat);
  ship.add(lanternPivot);
  addM(root, buildCoralClusters(), mats.coralMat, "reef_coral_and_sponges");
  const kelpNodes = [[-1.48, 0.38, -1.52, 2.25], [1.45, 0.34, 0.62, 2.55], [1.22, 0.37, -0.45, 2.05], [-1.36, 0.36, 1.12, 2.38], [1.62, 0.32, -1.78, 1.95], [-0.88, 0.4, 2.32, 1.88], [0.92, 0.36, 2.08, 2.18], [-1.52, 0.36, -0.25, 2.42], [0.55, 0.44, -2.52, 2.12]].map(([x, y, z, h], i) => {
    const node = buildKelpStalk(h, i * 0.85, mats.kelpMat, i);
    node.position.set(x, y, z);
    root.add(node);
    return { node, phase: i * 0.78 };
  });
  const manta = buildMantaRay(mats.mantaMat);
  root.add(ship, manta.root);
  scene.add(root);
  const sun = new THREE.DirectionalLight(0x88d4ff, 2.4);
  sun.position.set(4.5, 8.5, 4.0);
  const rim = new THREE.DirectionalLight(0xffb45c, 1.15);
  rim.position.set(-3.5, 3.2, -5.0);
  scene.add(sun, rim, new THREE.HemisphereLight(0x4db8d8, 0x0e2230, 0.9));

  const update = (t) => {
    const orbit = t * 0.42;
    manta.root.position.set(Math.sin(orbit) * 1.15, 3.36 + Math.sin(t * 1.4) * 0.14, -1.42 + Math.cos(orbit) * 0.72);
    manta.root.rotation.set(Math.sin(t * 1.4) * 0.08, Math.atan2(Math.cos(orbit) * 1.15, -Math.sin(orbit) * 0.72), -Math.cos(orbit) * 0.24);
    const flap = Math.sin(t * 2.3) * 0.32;
    manta.wingL.rotation.z = -flap;
    manta.wingR.rotation.z = flap;
    manta.tailMesh.rotation.y = Math.sin(t * 2.3 - 0.8) * 0.16;
    lanternPivot.rotation.z = Math.sin(t * 1.25) * 0.13;
    lanternPivot.rotation.x = Math.cos(t * 0.92) * 0.07;
    for (const item of kelpNodes) {
      item.node.rotation.z = Math.sin(t * 1.1 + item.phase) * 0.14;
      item.node.rotation.x = Math.cos(t * 0.85 + item.phase) * 0.09;
    }
  };
  scene.userData.t2aUpdate = update;
  update(0);
  if (typeof requestAnimationFrame === "function") {
    const tick = (nowMs) => { update(nowMs * 0.001); requestAnimationFrame(tick); };
    requestAnimationFrame(tick);
  }
  return scene;
}

export default createScene;
