import { THREE } from "./vendor_refs.mjs";

function v3Arr(v) { return [v.x, v.y, v.z]; }

function worldPointNorm(v, worldMat, pivot) {
  const p = v.clone().applyMatrix4(worldMat);
  const [tx, ty, tz] = pivot.translationOffset;
  return new THREE.Vector3(p.x * pivot.unitScale + tx, p.y * pivot.unitScale + ty, p.z * pivot.unitScale + tz);
}

function worldDir(v, worldMat) {
  const d = v.clone().transformDirection(worldMat);
  return d.lengthSq() < 1e-12 ? new THREE.Vector3(0, 1, 0) : d.normalize();
}

function meanScale(worldMat, unitScale) {
  const s = new THREE.Vector3();
  worldMat.decompose(new THREE.Vector3(), new THREE.Quaternion(), s);
  return Math.max(1e-6, ((Math.abs(s.x) + Math.abs(s.y) + Math.abs(s.z)) / 3) * unitScale);
}

function polylineLength(samples) {
  let len = 0;
  for (let i = 1; i < samples.length; i += 1) {
    const a = samples[i - 1].position, b = samples[i].position;
    len += Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
  }
  return len;
}

function sampleLinearSpine(start, end, radii, worldMat, pivot) {
  const count = Math.max(2, radii.length), delta = end.clone().sub(start);
  const tang = worldDir(delta.lengthSq() > 1e-12 ? delta : new THREE.Vector3(0, 1, 0), worldMat);
  const up = Math.abs(tang.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
  const norm = new THREE.Vector3().crossVectors(up, tang).normalize();
  const binorm = new THREE.Vector3().crossVectors(tang, norm).normalize();
  const scale = meanScale(worldMat, pivot.unitScale), out = [];
  for (let i = 0; i < count; i += 1) {
    const t = i / (count - 1);
    const pos = worldPointNorm(start.clone().lerp(end, t), worldMat, pivot);
    const r = Math.max(0, (radii[i] ?? radii[radii.length - 1] ?? 0) * scale);
    out.push({ t, position: v3Arr(pos), tangent: v3Arr(tang), normal: v3Arr(norm), binormal: v3Arr(binorm), radius: r });
  }
  return out;
}

function sampleCurveSpine(id, kind, nodeId, curve, segs, radius, closed, worldMat, pivot, extrudeDepth) {
  const steps = Math.max(2, Math.min(32, segs)), frames = curve.computeFrenetFrames(steps, closed);
  const r = Math.max(0, radius * meanScale(worldMat, pivot.unitScale)), samples = [], profileRadii = [];
  for (let i = 0; i <= steps; i += 1) {
    const t = i / steps, pos = worldPointNorm(curve.getPointAt(t), worldMat, pivot);
    samples.push({
      t, position: v3Arr(pos),
      tangent: v3Arr(worldDir(frames.tangents[i] ?? new THREE.Vector3(0, 1, 0), worldMat)),
      normal: v3Arr(worldDir(frames.normals[i] ?? new THREE.Vector3(1, 0, 0), worldMat)),
      binormal: v3Arr(worldDir(frames.binormals[i] ?? new THREE.Vector3(0, 0, 1), worldMat)),
      radius: r,
    });
    profileRadii.push(r);
  }
  const p0 = samples[0].position, p1 = samples[samples.length - 1].position;
  const chord = new THREE.Vector3(p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
  return {
    id, kind, sourceNodeId: nodeId, axis: chord.lengthSq() > 1e-12 ? v3Arr(chord.normalize()) : samples[0].tangent,
    length: polylineLength(samples), closed, extrudeDepth, profileRadii, samples,
  };
}

function geoBox(geo) {
  if (!geo.boundingBox) geo.computeBoundingBox();
  const bb = geo.boundingBox;
  if (!bb || bb.isEmpty() || !Number.isFinite(bb.min.x) || !Number.isFinite(bb.max.x)) return null;
  return bb;
}

export function extractPrimitiveSpine(geo, nodeId, spineId, worldMat, pivot) {
  const p = geo.parameters;
  if (!p) return null;
  const bb = geoBox(geo);
  if (geo.type === "TubeGeometry" && p.path instanceof THREE.Curve) {
    return sampleCurveSpine(spineId, "tube", nodeId, p.path, Number(p.tubularSegments ?? 16), Number(p.radius ?? 0.05), !!p.closed, worldMat, pivot);
  }
  if (geo.type === "LatheGeometry" && Array.isArray(p.points) && p.points.length >= 2) {
    const scale = meanScale(worldMat, pivot.unitScale), tang = worldDir(new THREE.Vector3(0, 1, 0), worldMat);
    const up = Math.abs(tang.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
    const norm = new THREE.Vector3().crossVectors(up, tang).normalize(), binorm = new THREE.Vector3().crossVectors(tang, norm).normalize();
    const sorted = [...p.points].sort((a, b) => a.y - b.y), minY = sorted[0].y, span = Math.max(1e-6, sorted[sorted.length - 1].y - minY);
    const cx = bb ? 0.5 * (bb.min.x + bb.max.x) : 0, cz = bb ? 0.5 * (bb.min.z + bb.max.z) : 0;
    const yOff = bb ? bb.min.y - minY : 0;
    const yScale = bb && span > 1e-6 ? Math.max(1e-4, (bb.max.y - bb.min.y) / span) : 1;
    const samples = [], profileRadii = [];
    for (let i = 0; i < sorted.length; i += 1) {
      const pt = sorted[i], r = Math.abs(pt.x) * scale;
      const py = minY + yOff + (pt.y - minY) * yScale;
      profileRadii.push(r);
      samples.push({
        t: i === 0 ? 0 : i === sorted.length - 1 ? 1 : Math.min(1, Math.max(0, (pt.y - minY) / span)),
        position: v3Arr(worldPointNorm(new THREE.Vector3(cx, py, cz), worldMat, pivot)),
        tangent: v3Arr(tang), normal: v3Arr(norm), binormal: v3Arr(binorm), radius: r,
      });
    }
    return { id: spineId, kind: "lathe", sourceNodeId: nodeId, axis: v3Arr(tang), length: polylineLength(samples), closed: false, profileRadii, samples };
  }
  if (geo.type === "CylinderGeometry") {
    const rt = Number(p.radiusTop ?? 1), rb = Number(p.radiusBottom ?? 1), h = Number(p.height ?? 1);
    const cnt = Math.max(2, Math.min(12, Number(p.heightSegments ?? 1) + 1));
    // WHY(invariant): Geometries translated or scaled after construction must run `sampleLinearSpine` along actual boundingBox extents.
    const cx = bb ? 0.5 * (bb.min.x + bb.max.x) : 0, cz = bb ? 0.5 * (bb.min.z + bb.max.z) : 0;
    const y0 = bb ? bb.min.y : -h * 0.5, y1 = bb ? bb.max.y : h * 0.5;
    const samples = sampleLinearSpine(new THREE.Vector3(cx, y0, cz), new THREE.Vector3(cx, y1, cz), Array.from({ length: cnt }, (_, i) => rb + ((rt - rb) * i) / (cnt - 1)), worldMat, pivot);
    return { id: spineId, kind: "cylinder", sourceNodeId: nodeId, axis: samples[0].tangent, length: polylineLength(samples), closed: false, profileRadii: samples.map((s) => s.radius), samples };
  }
  if (geo.type === "ConeGeometry") {
    const r = Number(p.radius ?? 1), h = Number(p.height ?? 1), cnt = Math.max(2, Math.min(10, Number(p.heightSegments ?? 1) + 1));
    const cx = bb ? 0.5 * (bb.min.x + bb.max.x) : 0, cz = bb ? 0.5 * (bb.min.z + bb.max.z) : 0;
    const y0 = bb ? bb.min.y : -h * 0.5, y1 = bb ? bb.max.y : h * 0.5;
    const samples = sampleLinearSpine(new THREE.Vector3(cx, y0, cz), new THREE.Vector3(cx, y1, cz), Array.from({ length: cnt }, (_, i) => r * (1 - i / (cnt - 1))), worldMat, pivot);
    return { id: spineId, kind: "cone", sourceNodeId: nodeId, axis: samples[0].tangent, length: polylineLength(samples), closed: false, profileRadii: samples.map((s) => s.radius), samples };
  }
  if (geo.type === "CapsuleGeometry") {
    const r = Number(p.radius ?? 1), half = Number(p.length ?? 1) * 0.5 + r;
    const cx = bb ? 0.5 * (bb.min.x + bb.max.x) : 0, cz = bb ? 0.5 * (bb.min.z + bb.max.z) : 0;
    const y0 = bb ? bb.min.y : -half, y1 = bb ? bb.max.y : half;
    const samples = sampleLinearSpine(new THREE.Vector3(cx, y0, cz), new THREE.Vector3(cx, y1, cz), [0, r, r, r, 0], worldMat, pivot);
    return { id: spineId, kind: "capsule", sourceNodeId: nodeId, axis: samples[0].tangent, length: polylineLength(samples), closed: false, profileRadii: samples.map((s) => s.radius), samples };
  }
  if (geo.type === "ExtrudeGeometry" && p.shapes) {
    const opts = p.options ?? {}, shapes = Array.isArray(p.shapes) ? p.shapes : [p.shapes];
    let sx = 0, sy = 0, cnt = 0; const pts = [];
    for (const sh of shapes) for (const pt of sh.getPoints(12)) { sx += pt.x; sy += pt.y; cnt += 1; pts.push(pt); }
    const cx = cnt ? sx / cnt : 0, cy = cnt ? sy / cnt : 0;
    let radSum = 0; for (const pt of pts) radSum += Math.hypot(pt.x - cx, pt.y - cy);
    const avgR = cnt ? radSum / cnt : 0.1;
    if (opts.extrudePath instanceof THREE.Curve) return sampleCurveSpine(spineId, "extrude", nodeId, opts.extrudePath, Number(opts.steps ?? 8), avgR, false, worldMat, pivot, Number(opts.depth ?? 0));
    const depth = Number(opts.depth ?? 1), steps = Math.max(2, Math.min(8, Number(opts.steps ?? 1) + 1));
    const samples = sampleLinearSpine(new THREE.Vector3(cx, cy, 0), new THREE.Vector3(cx, cy, depth), Array(steps).fill(avgR), worldMat, pivot);
    return { id: spineId, kind: "extrude", sourceNodeId: nodeId, axis: samples[0].tangent, length: polylineLength(samples), closed: false, extrudeDepth: Math.max(0, depth * meanScale(worldMat, pivot.unitScale)), profileRadii: samples.map((s) => s.radius), samples };
  }
  return null;
}

export function spineToJoints(spine, parentId, baseName, meshIds, maxJoints = 8) {
  const count = Math.min(maxJoints, spine.samples.length), joints = [];
  let prev = parentId;
  for (let i = 0; i < count; i += 1) {
    const s = spine.samples[count === 1 ? 0 : Math.round((i * (spine.samples.length - 1)) / (count - 1))];
    const id = `${spine.id}_j${String(i).padStart(2, "0")}`;
    joints.push({ id, name: `${baseName}_spine_${i}`, parentId: prev, position: [...s.position], radius: s.radius, sourceMeshIds: [...meshIds], symmetryPairId: null });
    prev = id;
  }
  return joints;
}

function parseSideName(name) {
  const lower = name.toLowerCase().replace(/(?:_mirrored|_mirror|\.mirrored)$/i, "");
  let m = lower.match(/^(.*?)(?:[._\-\s]left|[._\-]l)$/);
  if (m) return { base: m[1], side: "left" };
  m = lower.match(/^(.*?)(?:[._\-\s]right|[._\-]r)$/);
  if (m) return { base: m[1], side: "right" };
  if (lower.startsWith("left_") || lower.startsWith("l_")) return { base: lower.replace(/^(?:left_|l_)/, ""), side: "left" };
  if (lower.startsWith("right_") || lower.startsWith("r_")) return { base: lower.replace(/^(?:right_|r_)/, ""), side: "right" };
  return { base: lower, side: null };
}

export function detectSymmetryPairs(nodes, diag) {
  const pairs = [], used = new Set(), tol = Math.max(0.08 * diag, 0.05);
  for (let i = 0; i < nodes.length; i += 1) {
    const a = nodes[i]; if (used.has(a.id) || a.parentId === null) continue;
    const sa = parseSideName(a.name); let bestIdx = -1, bestScore = -1;
    for (let j = i + 1; j < nodes.length; j += 1) {
      const b = nodes[j]; if (used.has(b.id) || b.parentId === null) continue;
      const sb = parseSideName(b.name);
      const nameMatch = sa.side !== null && sb.side !== null && sa.side !== sb.side && sa.base === sb.base;
      const wDist = Math.hypot(a.pivotOrigin[0] + b.pivotOrigin[0], a.pivotOrigin[1] - b.pivotOrigin[1], a.pivotOrigin[2] - b.pivotOrigin[2]);
      const sameParent = a.parentId === b.parentId;
      const lDist = sameParent ? Math.hypot(a.localTransform.position[0] + b.localTransform.position[0], a.localTransform.position[1] - b.localTransform.position[1], a.localTransform.position[2] - b.localTransform.position[2]) : Infinity;
      const offCenter = Math.abs(a.pivotOrigin[0]) > 0.001 || Math.abs(b.pivotOrigin[0]) > 0.001 || (sameParent && (Math.abs(a.localTransform.position[0]) > 0.001 || Math.abs(b.localTransform.position[0]) > 0.001));
      const d = Math.min(wDist, lDist), geomMatch = offCenter && d <= tol;
      if (!nameMatch && !geomMatch) continue;
      const score = Math.min(1, Math.max(0.1, (geomMatch ? Math.max(0, 1 - d / tol) : 0.4) * 0.65 + (nameMatch ? 0.35 : 0) + (a.negativeScale !== b.negativeScale ? 0.15 : 0)));
      if (score > bestScore) { bestScore = score; bestIdx = j; }
    }
    if (bestIdx >= 0) {
      const b = nodes[bestIdx]; used.add(a.id); used.add(b.id);
      const sb = parseSideName(b.name);
      const aIsLeft = sa.side === "left" || (sb.side !== "left" && a.localTransform.position[0] <= b.localTransform.position[0]);
      pairs.push({ leftId: aIsLeft ? a.id : b.id, rightId: aIsLeft ? b.id : a.id, axis: "x", planeOffset: 0, confidence: Number(bestScore.toFixed(4)), kind: "node" });
    }
  }
  return pairs;
}
