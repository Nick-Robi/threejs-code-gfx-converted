export function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function hash2i(ix: number, iy: number, seed = 1337): number {
  let h = (Math.imul(ix, 374761393) + Math.imul(iy, 668265263) + Math.imul(seed, 1442695041)) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

export function tileNoise2D(u: number, v: number, period: number, seed = 1337): number {
  const x = ((u % 1) + 1) % 1 * period;
  const y = ((v % 1) + 1) % 1 * period;
  const ix = Math.floor(x), iy = Math.floor(y);
  const fx = x - ix, fy = y - iy;
  const ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy);
  const x0 = ix % period, x1 = (ix + 1) % period;
  const y0 = iy % period, y1 = (iy + 1) % period;
  const a = hash2i(x0, y0, seed), b = hash2i(x1, y0, seed);
  const c = hash2i(x0, y1, seed), d = hash2i(x1, y1, seed);
  return a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy;
}

export function tileFbm2D(u: number, v: number, basePeriod: number, octaves = 4, seed = 1337): number {
  let sum = 0, amp = 0.5, norm = 0, p = basePeriod;
  for (let o = 0; o < octaves; o += 1) {
    sum += amp * tileNoise2D(u, v, p, seed + o * 97);
    norm += amp;
    amp *= 0.5;
    p *= 2;
  }
  return sum / Math.max(1e-6, norm);
}

export function tileVoronoi2D(u: number, v: number, cells: number, jitter = 0.82, seed = 1337): [number, number, number] {
  const x = (((u % 1) + 1) % 1) * cells;
  const y = (((v % 1) + 1) % 1) * cells;
  const ix = Math.floor(x), iy = Math.floor(y);
  let f1 = 99, f2 = 99, cellId = 0;
  for (let dy = -1; dy <= 1; dy += 1) {
    const cy = (iy + dy + cells) % cells;
    for (let dx = -1; dx <= 1; dx += 1) {
      const cx = (ix + dx + cells) % cells;
      const px = ix + dx + 0.5 + (hash2i(cx, cy, seed) - 0.5) * jitter;
      const py = iy + dy + 0.5 + (hash2i(cx, cy, seed + 4099) - 0.5) * jitter;
      const d = Math.hypot(x - px, y - py);
      if (d < f1) {
        f2 = f1;
        f1 = d;
        cellId = hash2i(cx, cy, seed + 8191);
      } else if (d < f2) {
        f2 = d;
      }
    }
  }
  return [f1, f2 - f1, cellId];
}

export function makeGeomKit(THREE: any, mergeGeometries: (geos: any[], useGroups?: boolean) => any) {
  const v3 = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);

  const xform = (geo: any, pos = [0, 0, 0], rot = [0, 0, 0], scl = [1, 1, 1]) => {
    const m = new THREE.Matrix4().compose(
      v3(pos[0], pos[1], pos[2]),
      new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])),
      v3(scl[0], scl[1], scl[2]),
    );
    geo.applyMatrix4(m);
    if (m.determinant() < 0) {
      const idx = geo.getIndex();
      if (idx) {
        for (let i = 0; i + 2 < idx.count; i += 3) {
          const tmp = idx.getX(i + 1);
          idx.setX(i + 1, idx.getX(i + 2));
          idx.setX(i + 2, tmp);
        }
      }
    }
    return geo;
  };

  const ensurePlanarUvs = (geo: any, scale = 1.6) => {
    if (geo.getAttribute("uv")) return geo;
    const pos = geo.getAttribute("position");
    const nrm = geo.getAttribute("normal");
    const uvs = new Float32Array(pos.count * 2);
    for (let i = 0; i < pos.count; i += 1) {
      const px = pos.getX(i), py = pos.getY(i), pz = pos.getZ(i);
      const nx = Math.abs(nrm ? nrm.getX(i) : 0);
      const ny = Math.abs(nrm ? nrm.getY(i) : 1);
      const nz = Math.abs(nrm ? nrm.getZ(i) : 0);
      if (ny >= nx && ny >= nz) { uvs[i * 2] = px * scale; uvs[i * 2 + 1] = pz * scale; }
      else if (nx >= nz) { uvs[i * 2] = pz * scale; uvs[i * 2 + 1] = py * scale; }
      else { uvs[i * 2] = px * scale; uvs[i * 2 + 1] = py * scale; }
    }
    geo.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
    return geo;
  };

  const weld = (parts: any[]) => {
    const clean: any[] = [];
    for (const raw of parts) {
      if (!raw) continue;
      const g = raw.index ? raw.toNonIndexed() : raw.clone();
      if (!g.getAttribute("normal")) g.computeVertexNormals();
      ensurePlanarUvs(g);
      for (const k of Object.keys(g.attributes)) {
        if (k !== "position" && k !== "normal" && k !== "uv") g.deleteAttribute(k);
      }
      clean.push(g);
    }
    const out = mergeGeometries(clean, false);
    for (const g of clean) g.dispose();
    out.computeBoundingBox();
    out.computeBoundingSphere();
    return out;
  };

  const box = (w: number, h: number, d: number, pos = [0, 0, 0], rot = [0, 0, 0], segs = [1, 1, 1]) =>
    xform(new THREE.BoxGeometry(w, h, d, segs[0], segs[1], segs[2]), pos, rot);

  const cyl = (rt: number, rb: number, h: number, segs = 32, pos = [0, 0, 0], rot = [0, 0, 0], hSegs = 1) =>
    xform(new THREE.CylinderGeometry(rt, rb, h, segs, hSegs), pos, rot);

  const lathe = (pts: [number, number][], segs = 72, pos = [0, 0, 0], rot = [0, 0, 0]) =>
    xform(new THREE.LatheGeometry(pts.map(([r, y]) => new THREE.Vector2(Math.max(0, r), y)), segs), pos, rot);

  const tube = (pts: number[][], segs = 48, rad = 0.018, rSegs = 14, closed = false) => {
    const curve = new THREE.CatmullRomCurve3(pts.map((p) => v3(p[0], p[1], p[2])), closed);
    const geo = new THREE.TubeGeometry(curve, segs, rad, rSegs, closed);
    if (closed) return geo;
    const frames = curve.computeFrenetFrames(segs, false);
    const makeCap = (idx: number, t: number, sign: number) => {
      const center = curve.getPointAt(t);
      const nrm = frames.normals[idx];
      const bin = frames.binormals[idx];
      const tan = frames.tangents[idx].clone().multiplyScalar(sign);
      const capPos: number[] = [];
      const capNrm: number[] = [];
      const capUv: number[] = [];
      const ring: [number, number, number][] = [];
      for (let j = 0; j < rSegs; j += 1) {
        const ang = (j / rSegs) * Math.PI * 2;
        const sinA = Math.sin(ang);
        const cosA = -Math.cos(ang);
        ring.push([
          center.x + rad * (cosA * nrm.x + sinA * bin.x),
          center.y + rad * (cosA * nrm.y + sinA * bin.y),
          center.z + rad * (cosA * nrm.z + sinA * bin.z),
        ]);
      }
      for (let j = 0; j < rSegs; j += 1) {
        const a = ring[j];
        const b = ring[(j + 1) % rSegs];
        const tri = sign < 0 ? [center.x, center.y, center.z, a[0], a[1], a[2], b[0], b[1], b[2]] : [center.x, center.y, center.z, b[0], b[1], b[2], a[0], a[1], a[2]];
        capPos.push(...tri);
        for (let k = 0; k < 3; k += 1) {
          capNrm.push(tan.x, tan.y, tan.z);
          capUv.push(t, j / rSegs);
        }
      }
      const cg = new THREE.BufferGeometry();
      cg.setAttribute("position", new THREE.Float32BufferAttribute(capPos, 3));
      cg.setAttribute("normal", new THREE.Float32BufferAttribute(capNrm, 3));
      cg.setAttribute("uv", new THREE.Float32BufferAttribute(capUv, 2));
      return cg;
    };
    const startCap = makeCap(0, 0, -1);
    const endCap = makeCap(segs, 1, 1);
    const merged = weld([geo, startCap, endCap]);
    geo.dispose();
    startCap.dispose();
    endCap.dispose();
    return merged;
  };

  const ringBand = (radius: number, width: number, thick: number, segs = 96, pos = [0, 0, 0], rot = [0, 0, 0]) => {
    const hw = width * 0.5, ht = thick * 0.5, ch = Math.min(width, thick) * 0.2;
    return lathe([
      [radius - ht, -hw + ch], [radius - ht + ch, -hw], [radius + ht - ch, -hw],
      [radius + ht, -hw + ch], [radius + ht, hw - ch], [radius + ht - ch, hw],
      [radius - ht + ch, hw], [radius - ht, hw - ch], [radius - ht, -hw + ch],
    ], segs, pos, rot);
  };

  const extrudePoly = (outer: [number, number][], holes: [number, number][][], depth: number, bevel = 0.005, curveSegs = 6) => {
    const sh = new THREE.Shape();
    sh.moveTo(outer[0][0], outer[0][1]);
    for (let i = 1; i < outer.length; i += 1) sh.lineTo(outer[i][0], outer[i][1]);
    sh.closePath();
    for (const hPts of holes) {
      if (hPts.length < 3) continue;
      const hp = new THREE.Path();
      hp.moveTo(hPts[0][0], hPts[0][1]);
      for (let i = 1; i < hPts.length; i += 1) hp.lineTo(hPts[i][0], hPts[i][1]);
      hp.closePath();
      sh.holes.push(hp);
    }
    return new THREE.ExtrudeGeometry(sh, {
      depth, bevelEnabled: bevel > 0, bevelSize: bevel, bevelThickness: bevel,
      bevelSegments: 2, curveSegments: curveSegs, steps: 1,
    }).translate(0, 0, -depth * 0.5);
  };

  const involuteGear = (teeth: number, pitchR: number, thick: number, hubR: number, spokes = 5) => {
    const outer: [number, number][] = [];
    const step = (Math.PI * 2) / teeth;
    const rootR = pitchR - Math.min(0.026, pitchR * 0.115);
    const tipR = pitchR + Math.min(0.024, pitchR * 0.105);
    for (let i = 0; i < teeth; i += 1) {
      const a = i * step;
      outer.push(
        [Math.cos(a) * rootR, Math.sin(a) * rootR],
        [Math.cos(a + step * 0.15) * rootR, Math.sin(a + step * 0.15) * rootR],
        [Math.cos(a + step * 0.25) * pitchR, Math.sin(a + step * 0.25) * pitchR],
        [Math.cos(a + step * 0.34) * tipR, Math.sin(a + step * 0.34) * tipR],
        [Math.cos(a + step * 0.50) * tipR, Math.sin(a + step * 0.50) * tipR],
        [Math.cos(a + step * 0.59) * pitchR, Math.sin(a + step * 0.59) * pitchR],
        [Math.cos(a + step * 0.70) * rootR, Math.sin(a + step * 0.70) * rootR],
      );
    }
    const holes: [number, number][][] = [];
    const bore: [number, number][] = [];
    for (let k = 0; k < 24; k += 1) {
      const a = (k / 24) * Math.PI * 2;
      bore.push([Math.cos(a) * hubR * 0.44, Math.sin(a) * hubR * 0.44]);
    }
    holes.push(bore);
    const wOut = rootR * 0.80, wIn = hubR * 1.14;
    if (spokes >= 3 && wOut > wIn + 0.02) {
      const ws = (Math.PI * 2) / spokes;
      for (let s = 0; s < spokes; s += 1) {
        const a0 = s * ws + ws * 0.15, a1 = (s + 1) * ws - ws * 0.15;
        if (a1 <= a0 + 0.1) continue;
        const win: [number, number][] = [];
        for (let q = 0; q <= 7; q += 1) {
          const ang = a0 + ((a1 - a0) * q) / 7;
          win.push([Math.cos(ang) * wOut, Math.sin(ang) * wOut]);
        }
        for (let q = 7; q >= 0; q -= 1) {
          const ang = a0 + ((a1 - a0) * q) / 7;
          win.push([Math.cos(ang) * wIn, Math.sin(ang) * wIn]);
        }
        holes.push(win);
      }
    }
    return extrudePoly(outer, holes, thick, Math.min(0.0045, thick * 0.17), 4);
  };

  const helicalCoil = (p0: number[], p1: number[], turns: number, radius: number, wireR: number, segs = 96) => {
    const a = v3(p0[0], p0[1], p0[2]), b = v3(p1[0], p1[1], p1[2]);
    const delta = b.clone().sub(a);
    const len = delta.length(), dir = delta.clone().normalize();
    const u = new THREE.Vector3().crossVectors(dir, Math.abs(dir.y) < 0.9 ? v3(0, 1, 0) : v3(1, 0, 0)).normalize();
    const w = new THREE.Vector3().crossVectors(dir, u).normalize();
    const pts: number[][] = [];
    for (let i = 0; i <= segs; i += 1) {
      const t = i / segs, ang = t * turns * Math.PI * 2;
      const p = a.clone().addScaledVector(dir, t * len).addScaledVector(u, Math.cos(ang) * radius).addScaledVector(w, Math.sin(ang) * radius);
      pts.push([p.x, p.y, p.z]);
    }
    return tube(pts, segs, wireR, 10, false);
  };

  const saddleStitchRun = (pts: number[][], stitchCount: number, threadR = 0.0028, archH = 0.0038, normalHint = [0, 1, 0]) => {
    const curve = new THREE.CatmullRomCurve3(pts.map((p) => v3(p[0], p[1], p[2])));
    const nh = v3(normalHint[0], normalHint[1], normalHint[2]).normalize();
    const loops: any[] = [];
    for (let i = 0; i < stitchCount; i += 1) {
      const t0 = (i + 0.14) / stitchCount, t1 = (i + 0.80) / stitchCount;
      const p0 = curve.getPoint(t0), pm = curve.getPoint((t0 + t1) * 0.5), p1 = curve.getPoint(t1);
      const tan = curve.getTangent((t0 + t1) * 0.5);
      const side = new THREE.Vector3().crossVectors(tan, nh);
      const up = side.lengthSq() > 1e-6 ? new THREE.Vector3().crossVectors(side.normalize(), tan).normalize() : nh;
      loops.push(tube([
        [p0.x - up.x * threadR * 1.35, p0.y - up.y * threadR * 1.35, p0.z - up.z * threadR * 1.35],
        [pm.x + up.x * archH, pm.y + up.y * archH, pm.z + up.z * archH],
        [p1.x - up.x * threadR * 1.35, p1.y - up.y * threadR * 1.35, p1.z - up.z * threadR * 1.35],
      ], 8, threadR, 7, false));
    }
    return weld(loops);
  };

  const sculptGeometry = (geo: any, fn: (x: number, y: number, z: number, u: number, v: number, nx: number, ny: number, nz: number) => [number, number, number]) => {
    const pos = geo.getAttribute("position");
    const nrm = geo.getAttribute("normal");
    const uv = geo.getAttribute("uv");
    for (let i = 0; i < pos.count; i += 1) {
      const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
      const u = uv ? uv.getX(i) : 0, v = uv ? uv.getY(i) : 0;
      const nx = nrm ? nrm.getX(i) : 0, ny = nrm ? nrm.getY(i) : 1, nz = nrm ? nrm.getZ(i) : 0;
      const [ox, oy, oz] = fn(x, y, z, u, v, nx, ny, nz);
      pos.setXYZ(i, ox, oy, oz);
    }
    pos.needsUpdate = true;
    geo.computeVertexNormals();
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    return geo;
  };

  return { v3, xform, weld, box, cyl, lathe, tube, ringBand, extrudePoly, involuteGear, helicalCoil, saddleStitchRun, sculptGeometry };
}
