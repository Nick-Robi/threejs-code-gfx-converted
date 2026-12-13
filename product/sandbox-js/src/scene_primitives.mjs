import { THREE } from "./vendor_refs.mjs";
import { readF32Weights, readU16Joints } from "./clock.mjs";

export function bakeMorphTargetsInPlace(mesh, geo) {
  const influences = mesh.morphTargetInfluences;
  if (!Array.isArray(influences) || influences.length === 0) return false;
  const posTargets = geo.morphAttributes?.position;
  if (!Array.isArray(posTargets) || posTargets.length === 0) return false;
  let anyActive = false;
  for (let i = 0; i < Math.min(influences.length, posTargets.length); i += 1) {
    if (Math.abs(influences[i] || 0) > 1e-6) { anyActive = true; break; }
  }
  if (!anyActive) return false;

  const pos = geo.getAttribute("position"), norm = geo.getAttribute("normal");
  const normTargets = geo.morphAttributes?.normal, relative = geo.morphTargetsRelative !== false;
  const hasNormTargets = !!(norm && Array.isArray(normTargets) && normTargets.length > 0);
  const newPos = new Float32Array(pos.count * 3);
  const newNorm = hasNormTargets ? new Float32Array(norm.count * 3) : null;
  let sumW = 0;
  for (let t = 0; t < Math.min(influences.length, posTargets.length); t += 1) sumW += influences[t] || 0;
  const baseWeight = relative ? 1 : 1 - sumW;

  for (let i = 0; i < pos.count; i += 1) {
    let x = pos.getX(i) * baseWeight, y = pos.getY(i) * baseWeight, z = pos.getZ(i) * baseWeight;
    for (let t = 0; t < Math.min(influences.length, posTargets.length); t += 1) {
      const w = influences[t] || 0;
      if (Math.abs(w) <= 1e-6) continue;
      const a = posTargets[t]; x += a.getX(i) * w; y += a.getY(i) * w; z += a.getZ(i) * w;
    }
    newPos[i * 3] = x; newPos[i * 3 + 1] = y; newPos[i * 3 + 2] = z;
    if (newNorm) {
      // WHY(compat): Three.js only scales base normals by `baseWeight` morphTargetBaseInfluence when morphAttributes.normal exists.
      let nx = norm.getX(i) * baseWeight, ny = norm.getY(i) * baseWeight, nz = norm.getZ(i) * baseWeight;
      for (let t = 0; t < Math.min(influences.length, normTargets.length); t += 1) {
        const w = influences[t] || 0;
        if (Math.abs(w) <= 1e-6) continue;
        const a = normTargets[t]; nx += a.getX(i) * w; ny += a.getY(i) * w; nz += a.getZ(i) * w;
      }
      const len = Math.hypot(nx, ny, nz);
      if (len > 1e-6) { nx /= len; ny /= len; nz /= len; }
      else { nx = norm.getX(i); ny = norm.getY(i); nz = norm.getZ(i); }
      newNorm[i * 3] = nx; newNorm[i * 3 + 1] = ny; newNorm[i * 3 + 2] = nz;
    }
  }
  geo.setAttribute("position", new THREE.BufferAttribute(newPos, 3));
  if (newNorm) geo.setAttribute("normal", new THREE.BufferAttribute(newNorm, 3));
  geo.morphAttributes = {};
  geo.computeBoundingBox(); geo.computeBoundingSphere();
  return true;
}

export function bakeSkinnedPoseAndExtractSkin(mesh, geo, uuidToNodeId) {
  if (!mesh.isSkinnedMesh || !mesh.skeleton) return null;
  mesh.skeleton.update();
  const pos = geo.getAttribute("position"), norm = geo.getAttribute("normal");
  const skinIdx = geo.getAttribute("skinIndex"), skinWt = geo.getAttribute("skinWeight");
  if (!pos || !skinIdx || !skinWt) return null;

  const joints = readU16Joints(skinIdx), weights = readF32Weights(skinWt);
  const bones = mesh.skeleton.bones || [], boneInvs = mesh.skeleton.boneInverses || [];
  const boneMats = bones.map((b, i) => {
    const m = new THREE.Matrix4();
    if (b && boneInvs[i]) m.multiplyMatrices(b.matrixWorld, boneInvs[i]);
    return m;
  });
  const boneNormMats = boneMats.map((bm) => new THREE.Matrix3().getNormalMatrix(bm));

  const posedPos = new Float32Array(pos.count * 3);
  const posedNorm = norm ? new Float32Array(norm.count * 3) : null;
  const v = new THREE.Vector3(), n = new THREE.Vector3(), acc = new THREE.Vector3(), tmp = new THREE.Vector3();
  const bindMat = mesh.bindMatrix;
  const postInv = mesh.bindMode === "detached" && Math.abs(mesh.matrixWorld.determinant()) > 1e-10
    ? mesh.matrixWorld.clone().invert()
    : mesh.bindMatrixInverse;
  const bindNormMat = new THREE.Matrix3().getNormalMatrix(bindMat);
  const postNormMat = new THREE.Matrix3().getNormalMatrix(postInv);

  for (let i = 0; i < pos.count; i += 1) {
    v.fromBufferAttribute(pos, i).applyMatrix4(bindMat); acc.set(0, 0, 0);
    let wSum = 0;
    for (let k = 0; k < 4; k += 1) {
      const w = weights[i * 4 + k]; if (w <= 1e-6) continue;
      const bm = boneMats[joints[i * 4 + k]]; if (!bm) continue;
      acc.add(tmp.copy(v).applyMatrix4(bm).multiplyScalar(w));
      wSum += w;
    }
    if (wSum <= 1e-6) acc.copy(v);
    acc.applyMatrix4(postInv);
    posedPos[i * 3] = acc.x; posedPos[i * 3 + 1] = acc.y; posedPos[i * 3 + 2] = acc.z;

    if (posedNorm && norm) {
      n.fromBufferAttribute(norm, i).applyMatrix3(bindNormMat); acc.set(0, 0, 0);
      let nwSum = 0;
      for (let k = 0; k < 4; k += 1) {
        const w = weights[i * 4 + k]; if (w <= 1e-6) continue;
        const nm = boneNormMats[joints[i * 4 + k]]; if (!nm) continue;
        acc.add(tmp.copy(n).applyMatrix3(nm).multiplyScalar(w));
        nwSum += w;
      }
      if (nwSum <= 1e-6) acc.copy(n);
      acc.applyMatrix3(postNormMat);
      const len = acc.length(); if (len > 1e-6) acc.divideScalar(len);
      posedNorm[i * 3] = acc.x; posedNorm[i * 3 + 1] = acc.y; posedNorm[i * 3 + 2] = acc.z;
    }
  }
  geo.setAttribute("position", new THREE.BufferAttribute(posedPos, 3));
  if (posedNorm) geo.setAttribute("normal", new THREE.BufferAttribute(posedNorm, 3));
  geo.setAttribute("aT2aSkinJoints", new THREE.BufferAttribute(joints, 4));
  geo.setAttribute("aT2aSkinWeights", new THREE.BufferAttribute(weights, 4));
  geo.computeBoundingBox(); geo.computeBoundingSphere();
  const boneNodeIds = bones.map((b) => (b && uuidToNodeId?.get(b.uuid)) || "");
  return { boneNodeIds: boneNodeIds.every((id) => id.length > 0) ? boneNodeIds : [] };
}

export function buildLineRibbonGeometry(lineObj) {
  const pos = lineObj.geometry?.getAttribute("position");
  if (!pos || pos.count < 2) return null;
  const idx = lineObj.geometry.getIndex(), n = idx ? idx.count : pos.count, pairs = [];
  if (lineObj.isLineSegments) {
    for (let i = 0; i + 1 < n; i += 2) pairs.push([idx ? idx.getX(i) : i, idx ? idx.getX(i + 1) : i + 1]);
  } else {
    for (let i = 0; i + 1 < n; i += 1) pairs.push([idx ? idx.getX(i) : i, idx ? idx.getX(i + 1) : i + 1]);
    if (lineObj.isLineLoop && n > 2) pairs.push([idx ? idx.getX(n - 1) : n - 1, idx ? idx.getX(0) : 0]);
  }
  if (pairs.length === 0) return null;
  lineObj.geometry.computeBoundingBox();
  const box = lineObj.geometry.boundingBox, diag = box ? box.min.distanceTo(box.max) : 1;
  const radius = Math.max(0.001, Math.min(0.008, diag * 0.0014));
  const colAttr = lineObj.geometry.getAttribute("color");
  const verts = [], norms = [], cols = [], indices = [];
  const a = new THREE.Vector3(), b = new THREE.Vector3(), d = new THREE.Vector3(), u = new THREE.Vector3(), v = new THREE.Vector3(), up = new THREE.Vector3();
  const angles = [0, Math.PI * 0.5, Math.PI, Math.PI * 1.5];

  for (const [ia, ib] of pairs) {
    a.fromBufferAttribute(pos, ia); b.fromBufferAttribute(pos, ib); d.subVectors(b, a);
    if (d.lengthSq() < 1e-10) continue;
    d.normalize();
    up.set(Math.abs(d.y) < 0.9 ? 0 : 1, Math.abs(d.y) < 0.9 ? 1 : 0, 0);
    u.crossVectors(up, d).normalize(); v.crossVectors(d, u).normalize();
    const base = verts.length / 3;
    for (let end = 0; end < 2; end += 1) {
      const p = end === 0 ? a : b, vi = end === 0 ? ia : ib;
      for (const ang of angles) {
        const nx = u.x * Math.cos(ang) + v.x * Math.sin(ang);
        const ny = u.y * Math.cos(ang) + v.y * Math.sin(ang);
        const nz = u.z * Math.cos(ang) + v.z * Math.sin(ang);
        verts.push(p.x + nx * radius, p.y + ny * radius, p.z + nz * radius);
        norms.push(nx, ny, nz);
        if (colAttr) cols.push(colAttr.getX(vi), colAttr.getY(vi), colAttr.getZ(vi));
      }
    }
    for (let s = 0; s < 4; s += 1) {
      const sn = (s + 1) % 4;
      // WHY(invariant): Outward CCW `indices` winding for right-handed (u, v, d) frame so DoubleSide does not flip normals inward.
      indices.push(base + s, base + 4 + sn, base + 4 + s, base + s, base + sn, base + 4 + sn);
    }
  }
  if (indices.length === 0) return null;
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute(verts, 3));
  geo.setAttribute("normal", new THREE.Float32BufferAttribute(norms, 3));
  if (colAttr) geo.setAttribute("color", new THREE.Float32BufferAttribute(cols, 3));
  geo.setIndex(indices);
  return geo;
}

export function buildPointsMarkerGeometry(pointsObj) {
  const pos = pointsObj.geometry?.getAttribute("position");
  if (!pos || pos.count === 0) return null;
  const count = Math.min(pos.count, 4096);
  const r = Math.max(0.0025, Math.min(0.03, Number(pointsObj.material?.size ?? 0.03) * 0.16));
  const colAttr = pointsObj.geometry.getAttribute("color");
  const ov = [[r, 0, 0], [-r, 0, 0], [0, r, 0], [0, -r, 0], [0, 0, r], [0, 0, -r]];
  const ot = [[0, 2, 4], [4, 2, 1], [1, 2, 5], [5, 2, 0], [4, 3, 0], [1, 3, 4], [5, 3, 1], [0, 3, 5]];
  const verts = [], cols = [], indices = [];
  for (let i = 0; i < count; i += 1) {
    const px = pos.getX(i), py = pos.getY(i), pz = pos.getZ(i), base = verts.length / 3;
    for (const v of ov) {
      verts.push(px + v[0], py + v[1], pz + v[2]);
      if (colAttr) cols.push(colAttr.getX(i), colAttr.getY(i), colAttr.getZ(i));
    }
    for (const t of ot) indices.push(base + t[0], base + t[1], base + t[2]);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute(verts, 3));
  if (colAttr) geo.setAttribute("color", new THREE.Float32BufferAttribute(cols, 3));
  geo.setIndex(indices); geo.computeVertexNormals();
  return geo;
}

export function convertUnlitProxyMaterial(srcMat, forceDoubleSided) {
  const mat = new THREE.MeshBasicMaterial({
    color: srcMat?.color ? srcMat.color.clone() : new THREE.Color(0xffffff),
    map: srcMat?.map || null, alphaMap: srcMat?.alphaMap || null,
    opacity: srcMat?.opacity ?? 1, transparent: !!srcMat?.transparent, alphaTest: srcMat?.alphaTest ?? 0,
    vertexColors: !!srcMat?.vertexColors, side: forceDoubleSided ? THREE.DoubleSide : (srcMat?.side ?? THREE.DoubleSide),
  });
  mat.name = srcMat?.name || srcMat?.type || "UnlitProxy";
  if (srcMat?.type) mat.userData.sourceMaterialType = srcMat.type;
  return mat;
}
