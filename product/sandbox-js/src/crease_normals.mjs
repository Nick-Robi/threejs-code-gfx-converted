import { THREE } from "./vendor_refs.mjs";
import { extractIndices } from "./clock.mjs";

function hasValidNormals(geo) {
  const pos = geo.getAttribute("position"), norm = geo.getAttribute("normal");
  if (!pos || !norm || norm.count !== pos.count || norm.count === 0) return false;
  for (let i = 0; i < norm.count; i += 1) {
    const x = norm.getX(i), y = norm.getY(i), z = norm.getZ(i);
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z) || x * x + y * y + z * z <= 1e-8) return false;
  }
  return true;
}

function weldPositions(pos, eps = 1e-5) {
  const map = new Map(), vToG = new Uint32Array(pos.count);
  let groups = 0;
  for (let i = 0; i < pos.count; i += 1) {
    const k = `${Math.round(pos.getX(i) / eps) || 0},${Math.round(pos.getY(i) / eps) || 0},${Math.round(pos.getZ(i) / eps) || 0}`;
    let g = map.get(k);
    if (g === undefined) { g = groups; groups += 1; map.set(k, g); }
    vToG[i] = g;
  }
  return { vertexToGroup: vToG, groupCount: groups };
}

function cornerAngle(pos, a, b, c) {
  const ax = pos.getX(a), ay = pos.getY(a), az = pos.getZ(a);
  const bx = pos.getX(b) - ax, by = pos.getY(b) - ay, bz = pos.getZ(b) - az;
  const cx = pos.getX(c) - ax, cy = pos.getY(c) - ay, cz = pos.getZ(c) - az;
  const d = Math.hypot(bx, by, bz) * Math.hypot(cx, cy, cz);
  return d <= 1e-12 ? 0 : Math.acos(Math.min(1, Math.max(-1, (bx * cx + by * cy + bz * cz) / d)));
}

function rebuildGeometryAttrs(geo, remap, indices) {
  const out = new THREE.BufferGeometry(), n = remap.length;
  for (const [k, a] of Object.entries(geo.attributes)) {
    if (a instanceof THREE.InterleavedBufferAttribute) {
      const arr = new Float32Array(n * a.itemSize);
      for (let i = 0; i < n; i += 1) for (let m = 0; m < a.itemSize; m += 1) arr[i * a.itemSize + m] = a.getComponent(remap[i], m);
      out.setAttribute(k, new THREE.BufferAttribute(arr, a.itemSize, a.normalized));
    } else if (a instanceof THREE.BufferAttribute) {
      const arr = new a.array.constructor(n * a.itemSize);
      for (let i = 0; i < n; i += 1) {
        const s = remap[i] * a.itemSize, d = i * a.itemSize;
        for (let m = 0; m < a.itemSize; m += 1) arr[d + m] = a.array[s + m] ?? 0;
      }
      out.setAttribute(k, new THREE.BufferAttribute(arr, a.itemSize, a.normalized));
    }
  }
  out.setIndex(new THREE.BufferAttribute(indices, 1));
  return out;
}

export function computeCreaseNormals(geo, creaseDeg = 45, eps = 1e-5) {
  const pos = geo.getAttribute("position"), idx = extractIndices(geo), triCount = Math.floor(idx.length / 3);
  if (!pos || triCount === 0) { const out = geo.clone(); out.computeVertexNormals(); return out; }
  const { vertexToGroup: v2g, groupCount } = weldPositions(pos, eps);
  const faceN = new Float32Array(triCount * 3), edgeToTris = new Map();
  const gTris = Array.from({ length: groupCount }, () => []);

  for (let t = 0; t < triCount; t += 1) {
    const i0 = idx[t * 3], i1 = idx[t * 3 + 1], i2 = idx[t * 3 + 2];
    const ax = pos.getX(i0), ay = pos.getY(i0), az = pos.getZ(i0);
    const ex = pos.getX(i1) - ax, ey = pos.getY(i1) - ay, ez = pos.getZ(i1) - az;
    const fx = pos.getX(i2) - ax, fy = pos.getY(i2) - ay, fz = pos.getZ(i2) - az;
    const nx = ey * fz - ez * fy, ny = ez * fx - ex * fz, nz = ex * fy - ey * fx, len = Math.hypot(nx, ny, nz);
    if (len > 1e-12) { faceN[t * 3] = nx / len; faceN[t * 3 + 1] = ny / len; faceN[t * 3 + 2] = nz / len; } else faceN[t * 3 + 1] = 1;
    const g0 = v2g[i0], g1 = v2g[i1], g2 = v2g[i2];
    gTris[g0].push(t); gTris[g1].push(t); gTris[g2].push(t);
    for (const [u, v] of [[g0, g1], [g1, g2], [g2, g0]]) {
      const k = u < v ? `${u}:${v}` : `${v}:${u}`;
      let list = edgeToTris.get(k); if (!list) { list = []; edgeToTris.set(k, list); }
      list.push(t);
    }
  }

  const cosThresh = Math.cos((Math.min(180, Math.max(0, creaseDeg)) * Math.PI) / 180) - 1e-5;
  const cornerSmooth = new Int32Array(triCount * 3).fill(-1), smoothNormals = [];
  let nextSmooth = 0;

  for (let g = 0; g < groupCount; g += 1) {
    const tris = gTris[g]; if (tris.length === 0) continue;
    const visited = new Uint8Array(tris.length), triToLocal = new Map();
    for (let i = 0; i < tris.length; i += 1) triToLocal.set(tris[i], i);
    for (let i = 0; i < tris.length; i += 1) {
      if (visited[i]) continue;
      const sid = nextSmooth++, stack = [i]; visited[i] = 1;
      let sx = 0, sy = 0, sz = 0;
      while (stack.length > 0) {
        const t = tris[stack.pop()], i0 = idx[t * 3], i1 = idx[t * 3 + 1], i2 = idx[t * 3 + 2];
        const fnx = faceN[t * 3], fny = faceN[t * 3 + 1], fnz = faceN[t * 3 + 2];
        let w = 0;
        if (v2g[i0] === g) { cornerSmooth[t * 3] = sid; w += cornerAngle(pos, i0, i1, i2); }
        if (v2g[i1] === g) { cornerSmooth[t * 3 + 1] = sid; w += cornerAngle(pos, i1, i2, i0); }
        if (v2g[i2] === g) { cornerSmooth[t * 3 + 2] = sid; w += cornerAngle(pos, i2, i0, i1); }
        sx += fnx * w; sy += fny * w; sz += fnz * w;
        const g0 = v2g[i0], g1 = v2g[i1], g2 = v2g[i2];
        for (const og of g0 === g ? [g1, g2] : g1 === g ? [g0, g2] : [g0, g1]) {
          const adj = edgeToTris.get(g < og ? `${g}:${og}` : `${og}:${g}`);
          if (!adj) continue;
          for (const nt of adj) {
            const nli = triToLocal.get(nt);
            if (nli === undefined || visited[nli]) continue;
            if (fnx * faceN[nt * 3] + fny * faceN[nt * 3 + 1] + fnz * faceN[nt * 3 + 2] >= cosThresh) { visited[nli] = 1; stack.push(nli); }
          }
        }
      }
      const len = Math.hypot(sx, sy, sz);
      if (len > 1e-12) smoothNormals.push(sx / len, sy / len, sz / len); else smoothNormals.push(0, 1, 0);
    }
  }

  const origCount = pos.count, remap = Array.from({ length: origCount }, (_, i) => i), splitMap = new Map();
  const assigned = new Int32Array(origCount).fill(-1), newIdx = new Uint32Array(idx.length);
  for (let i = 0; i < idx.length; i += 1) {
    const v = idx[i], sid = cornerSmooth[i];
    if (assigned[v] === -1 || assigned[v] === sid) { assigned[v] = sid; newIdx[i] = v; }
    else {
      const k = `${v}:${sid}`;
      let nv = splitMap.get(k); if (nv === undefined) { nv = remap.length; remap.push(v); splitMap.set(k, nv); }
      newIdx[i] = nv;
    }
  }
  const out = remap.length === origCount ? geo.clone() : rebuildGeometryAttrs(geo, new Uint32Array(remap), newIdx);
  if (remap.length === origCount) out.setIndex(new THREE.BufferAttribute(newIdx, 1));
  const outNorm = new Float32Array(remap.length * 3);
  for (let i = 0; i < newIdx.length; i += 1) {
    const v = newIdx[i], sid = cornerSmooth[i];
    if (sid >= 0) { outNorm[v * 3] = smoothNormals[sid * 3]; outNorm[v * 3 + 1] = smoothNormals[sid * 3 + 1]; outNorm[v * 3 + 2] = smoothNormals[sid * 3 + 2]; }
    else outNorm[v * 3 + 1] = 1;
  }
  out.setAttribute("normal", new THREE.BufferAttribute(outNorm, 3));
  out.computeBoundingBox(); out.computeBoundingSphere();
  return out;
}

export function applyDisplacedPositions(geo, nextPos, creaseDeg, eps, recomputeNormals) {
  const cloned = geo.clone(), pos = cloned.getAttribute("position");
  let count = 0, maxD = 0;
  if (pos) {
    for (let i = 0; i < pos.count; i += 1) {
      const ox = pos.getX(i), oy = pos.getY(i), oz = pos.getZ(i);
      const nx = nextPos[i * 3], ny = nextPos[i * 3 + 1], nz = nextPos[i * 3 + 2];
      if (!Number.isFinite(nx) || !Number.isFinite(ny) || !Number.isFinite(nz)) continue;
      const d = Math.hypot(nx - ox, ny - oy, nz - oz);
      if (d > eps) count += 1;
      if (d > maxD) maxD = d;
      pos.setXYZ(i, nx, ny, nz);
    }
    pos.needsUpdate = true;
  }
  const out = recomputeNormals || !hasValidNormals(cloned) ? computeCreaseNormals(cloned, creaseDeg) : cloned;
  out.computeBoundingBox(); out.computeBoundingSphere();
  return { geometry: out, displacedVertexCount: count, maxDisplacementMeters: maxD };
}
