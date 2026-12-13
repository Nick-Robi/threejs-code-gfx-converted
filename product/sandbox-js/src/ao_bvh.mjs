import { MESH_BVH, THREE } from "./vendor_refs.mjs";
import { realPerformanceNow } from "./clock.mjs";
import { BAKE_DEFAULTS } from "./material_meta.mjs";

function halton(idx, base) {
  let r = 0, f = 1 / base, i = idx;
  while (i > 0) { r += f * (i % base); i = Math.floor(i / base); f /= base; }
  return r;
}

function hash2d(x, y, seed) {
  let h = Math.imul(x + 374761393, 668265263) ^ Math.imul(y + 1274126177, 2246822519) ^ seed;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

export function applyOptionalAoToOrm(bakeMeshes, ormBuf, w, h, originBottomLeft, opts) {
  if (!opts.bakeAo) return { orm: ormBuf, aoDurationMs: 0 };
  const t0 = realPerformanceNow();
  const occluders = opts.occluderMeshes ?? bakeMeshes;
  let totalV = 0, totalI = 0;
  for (const m of occluders) {
    const p = m.geometry.getAttribute("position");
    if (!p) continue;
    totalV += p.count;
    const idx = m.geometry.getIndex();
    totalI += idx ? idx.count : p.count;
  }
  const mergedPos = new Float32Array(totalV * 3);
  const mergedIdx = new Uint32Array(totalI);
  const v = new THREE.Vector3();
  let vOff = 0, iOff = 0;
  for (const m of occluders) {
    m.updateMatrixWorld(true);
    const p = m.geometry.getAttribute("position");
    if (!p) continue;
    for (let i = 0; i < p.count; i += 1) {
      v.fromBufferAttribute(p, i).applyMatrix4(m.matrixWorld);
      const o = (vOff + i) * 3;
      mergedPos[o] = v.x; mergedPos[o + 1] = v.y; mergedPos[o + 2] = v.z;
    }
    const idx = m.geometry.getIndex();
    if (idx) {
      for (let i = 0; i < idx.count; i += 1) mergedIdx[iOff + i] = (idx.getX(i) ?? 0) + vOff;
      iOff += idx.count;
    } else {
      for (let i = 0; i < p.count; i += 1) mergedIdx[iOff + i] = vOff + i;
      iOff += p.count;
    }
    vOff += p.count;
  }
  const mergedGeo = new THREE.BufferGeometry();
  mergedGeo.setAttribute("position", new THREE.BufferAttribute(mergedPos, 3));
  mergedGeo.setIndex(new THREE.BufferAttribute(mergedIdx, 1));
  const bvh = new MESH_BVH.MeshBVH(mergedGeo, { strategy: MESH_BVH.SAH });

  const rays = Math.max(1, opts.aoRayCount ?? BAKE_DEFAULTS.aoRayCount);
  const radius = Math.max(0.001, opts.aoRadius ?? BAKE_DEFAULTS.aoRadius);
  const bias = Math.max(1e-5, opts.aoBias ?? BAKE_DEFAULTS.aoBias);
  const u1 = Float32Array.from({ length: rays }, (_, i) => halton(i + 1, 2));
  const u2 = Float32Array.from({ length: rays }, (_, i) => halton(i + 1, 3));
  const out = new Float32Array(ormBuf);
  const ray = new THREE.Ray(), nMat = new THREE.Matrix3();
  const p0 = new THREE.Vector3(), p1 = new THREE.Vector3(), p2 = new THREE.Vector3();
  const n0 = new THREE.Vector3(), n1 = new THREE.Vector3(), n2 = new THREE.Vector3();
  const e1 = new THREE.Vector3(), e2 = new THREE.Vector3(), fn = new THREE.Vector3();
  const done = new Uint8Array(w * h);

  for (const m of bakeMeshes) {
    m.updateMatrixWorld(true);
    nMat.getNormalMatrix(m.matrixWorld);
    const pos = m.geometry.getAttribute("position");
    const uv = m.geometry.getAttribute("aBakeUv") ?? m.geometry.getAttribute("uv");
    if (!pos || !uv) continue;
    const norm = m.geometry.getAttribute("normal");
    const idx = m.geometry.getIndex();
    const tris = Math.floor((idx ? idx.count : pos.count) / 3);
    for (let t = 0; t < tris; t += 1) {
      const a = idx ? idx.getX(t * 3) : t * 3, b = idx ? idx.getX(t * 3 + 1) : t * 3 + 1, c = idx ? idx.getX(t * 3 + 2) : t * 3 + 2;
      const ax = uv.getX(a) * w, ay = (originBottomLeft ? uv.getY(a) : 1 - uv.getY(a)) * h;
      const bx = uv.getX(b) * w, by = (originBottomLeft ? uv.getY(b) : 1 - uv.getY(b)) * h;
      const cx = uv.getX(c) * w, cy = (originBottomLeft ? uv.getY(c) : 1 - uv.getY(c)) * h;
      const area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
      if (Math.abs(area) < 1e-8) continue;
      const invA = 1 / area;
      p0.fromBufferAttribute(pos, a).applyMatrix4(m.matrixWorld);
      p1.fromBufferAttribute(pos, b).applyMatrix4(m.matrixWorld);
      p2.fromBufferAttribute(pos, c).applyMatrix4(m.matrixWorld);
      if (norm) {
        n0.fromBufferAttribute(norm, a).applyMatrix3(nMat).normalize();
        n1.fromBufferAttribute(norm, b).applyMatrix3(nMat).normalize();
        n2.fromBufferAttribute(norm, c).applyMatrix3(nMat).normalize();
      } else {
        e1.subVectors(p1, p0); e2.subVectors(p2, p0); fn.crossVectors(e1, e2).normalize();
        n0.copy(fn); n1.copy(fn); n2.copy(fn);
      }
      const x0 = Math.max(0, Math.floor(Math.min(ax, bx, cx))), x1 = Math.min(w - 1, Math.ceil(Math.max(ax, bx, cx)));
      const y0 = Math.max(0, Math.floor(Math.min(ay, by, cy))), y1 = Math.min(h - 1, Math.ceil(Math.max(ay, by, cy)));
      for (let py = y0; py <= y1; py += 1) {
        const cyf = py + 0.5;
        for (let px = x0; px <= x1; px += 1) {
          const cxf = px + 0.5;
          const wa = ((bx - cxf) * (cy - cyf) - (cx - cxf) * (by - cyf)) * invA;
          const wb = ((cx - cxf) * (ay - cyf) - (ax - cxf) * (cy - cyf)) * invA;
          const wc = 1 - wa - wb;
          if (wa < -1e-4 || wb < -1e-4 || wc < -1e-4) continue;
          const pi = py * w + px;
          if (done[pi]) continue;
          done[pi] = 1;
          const ox = wa * p0.x + wb * p1.x + wc * p2.x, oy = wa * p0.y + wb * p1.y + wc * p2.y, oz = wa * p0.z + wb * p1.z + wc * p2.z;
          let nx = wa * n0.x + wb * n1.x + wc * n2.x, ny = wa * n0.y + wb * n1.y + wc * n2.y, nz = wa * n0.z + wb * n1.z + wc * n2.z;
          const nl = Math.hypot(nx, ny, nz);
          if (nl > 1e-6) { nx /= nl; ny /= nl; nz /= nl; } else { nx = 0; ny = 1; nz = 0; }
          const sg = nz >= 0 ? 1 : -1, av = -1 / (sg + nz), bv = nx * ny * av;
          const t1x = 1 + sg * nx * nx * av, t1y = sg * bv, t1z = -sg * nx;
          const t2x = bv, t2y = sg + ny * ny * av, t2z = -ny;
          ray.origin.set(ox + nx * bias, oy + ny * bias, oz + nz * bias);
          const j1 = hash2d(px, py, 2654435769), j2 = hash2d(px, py, 2246822507);
          let hits = 0;
          for (let r = 0; r < rays; r += 1) {
            const r1 = (u1[r] + j1) % 1, r2 = (u2[r] + j2) % 1;
            const sr = Math.sqrt(r1), phi = 2 * Math.PI * r2;
            const dx = sr * Math.cos(phi), dy = sr * Math.sin(phi), dz = Math.sqrt(Math.max(0, 1 - r1));
            ray.direction.set(dx * t1x + dy * t2x + dz * nx, dx * t1y + dy * t2y + dz * ny, dx * t1z + dy * t2z + dz * nz);
            const hit = bvh.raycastFirst(ray, THREE.DoubleSide, 0, radius);
            if (hit !== null && hit.distance <= radius) hits += 1;
          }
          const ao = Math.min(1, Math.max(0, 1 - hits / rays));
          out[pi * 4] = Math.min(1, Math.max(0, (out[pi * 4] ?? 1) * ao));
        }
      }
    }
  }
  mergedGeo.dispose();
  return { orm: out, aoDurationMs: Math.max(0, realPerformanceNow() - t0) };
}
