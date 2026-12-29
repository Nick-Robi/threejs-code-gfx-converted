import { THREE } from "./vendor_refs.mjs";
import { readFloatAttr, readU16Joints } from "./clock.mjs";
import { prepareMeshChannels } from "./geometry_channels.mjs";

export function bakeMorphTargetsInPlace(mesh, geo) {
  prepareMeshChannels(geo);
  const influences = mesh.morphTargetInfluences;
  if (!Array.isArray(influences) || influences.length === 0) return false;
  const posTargets = geo.morphAttributes?.position ?? [];
  const colors = geo.morphAttributes?.color ?? [];
  const base = geo.getAttribute("color");
  if (!influences.some(w => Math.abs(w) > 1e-6)) return false;
  if (base && colors.length) {
    const values = readFloatAttr(base);
    const relative = geo.morphTargetsRelative;
    for (let i = 0; i < base.count; i += 1) {
      for (let c = 0; c < Math.min(3, base.itemSize); c += 1) {
        const initial = base.getComponent(i, c);
        let value = initial;
        for (let t = 0; t < colors.length; t += 1) {
          const weight = influences[t] || 0;
          if (weight) value += weight * (colors[t].getComponent(i, c) - (relative ? 0 : initial));
        }
        values[i * base.itemSize + c] = value;
      }
    }
    geo.setAttribute("color", new THREE.BufferAttribute(values, base.itemSize));
    delete geo.morphAttributes.color;
  }
  if (!posTargets.length) return !!(base && colors.length);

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

function checkMatrix(matrix, label) {
  const e = matrix?.elements;
  if (e?.length !== 16 || !e.every(v => Number.isFinite(Math.fround(v))) ||
      e[3] !== 0 || e[7] !== 0 || e[11] !== 0 || Math.abs(e[15] - 1) > 1e-6 ||
      !Number.isFinite(matrix.determinant()) || matrix.determinant() === 0) {
    throw new Error(`Invalid skin ${label} matrix`);
  }
}

function checkSkin(mesh, geo) {
  const { bones, boneInverses } = mesh.skeleton ?? {};
  if (!Array.isArray(bones) || !bones.length || bones.length > 65536 ||
      !Array.isArray(boneInverses) || bones.length !== boneInverses.length) {
    throw new Error("Skin requires bones and one inverse bind per bone");
  }
  if (mesh.bindMode !== THREE.AttachedBindMode && mesh.bindMode !== THREE.DetachedBindMode) {
    throw new Error("Unknown skin bind mode");
  }
  checkMatrix(mesh.matrixWorld, "world");
  checkMatrix(mesh.bindMatrix, "bind");
  checkMatrix(mesh.bindMatrixInverse, "post-bind");
  const ids = new Set();
  for (const [i, bone] of bones.entries()) {
    if (!bone?.isBone || !bone.uuid || ids.has(bone.uuid)) throw new Error(`Invalid skin bone ${i}`);
    ids.add(bone.uuid);
    checkMatrix(bone.matrixWorld, "bone");
    checkMatrix(boneInverses[i], "inverse bind");
  }
  const { position, skinIndex, skinWeight } = geo?.attributes ?? {};
  const count = position?.count;
  if (!Number.isInteger(count) || count < 1 || position.itemSize !== 3 || skinIndex?.normalized ||
      [skinIndex, skinWeight].some(a => a?.itemSize !== 4 || a.count !== count)) {
    throw new Error("Skin needs four joint indices and weights per vertex");
  }
  for (const attr of Object.values(geo.attributes)) {
    if (!attr.array.every(v => Number.isFinite(Math.fround(v)))) throw new Error("Nonfinite skin attribute");
  }
  for (let i = 0; i < count; i++) {
    let total = 0;
    for (let j = 0; j < 4; j++) {
      const index = skinIndex.getComponent(i, j), weight = skinWeight.getComponent(i, j);
      if (!Number.isInteger(index) || index < 0 || index >= bones.length) throw new Error(`Invalid skin index at vertex ${i}`);
      if (!Number.isFinite(weight) || weight < 0 || weight > 1) throw new Error(`Invalid skin weight at vertex ${i}`);
      for (let k = 0; k < j && weight > 0; k++) {
        if (skinWeight.getComponent(i, k) > 0 && skinIndex.getComponent(i, k) === index) {
          throw new Error(`Duplicate skin influence at vertex ${i}`);
        }
      }
      total += weight;
    }
    if (Math.abs(total - 1) > 1e-5) throw new Error(`Unnormalized skin weights at vertex ${i}`);
  }
}

export function validateSceneSkins(scene) {
  scene.updateMatrixWorld(true);
  scene.traverse(obj => {
    if (obj.isSkinnedMesh) {
      checkSkin(obj, obj.geometry);
      for (const bone of obj.skeleton.bones) {
        let parent = bone;
        while (parent && parent !== scene) parent = parent.parent;
        if (!parent) throw new Error(`Skin bone outside the scene: ${bone.name}`);
      }
    } else if (obj.geometry?.attributes.skinIndex || obj.geometry?.attributes.skinWeight) {
      throw new Error("Skin attributes require a SkinnedMesh");
    }
  });
}

export function skinBoneKey(mesh, bone) {
  return mesh.bindMode === THREE.DetachedBindMode ? `${mesh.uuid}/${bone.uuid}` : bone.uuid;
}

export function bakeSkinnedPoseAndExtractSkin(mesh, geo, uuidToNodeId) {
  if (!mesh.isSkinnedMesh) return null;
  checkSkin(mesh, geo);
  const { bones, boneInverses } = mesh.skeleton;
  const boneNodeIds = bones.map(bone => uuidToNodeId?.get(skinBoneKey(mesh, bone)));
  if (boneNodeIds.some(id => typeof id !== "string" || !id.trim()) || new Set(boneNodeIds).size !== bones.length) {
    throw new Error(`Missing or ambiguous skin bone mapping on ${mesh.name}`);
  }
  // WHY(spec): glTF 2.0 inverse bind matrices map rest positions into joint space before the captured pose is applied.
  const inverseBindMatrices = boneInverses.map(inverse => {
    const local = inverse.clone().multiply(mesh.bindMatrix);
    checkMatrix(local, "mesh-local inverse bind");
    return local.toArray();
  });
  const joints = readU16Joints(geo.getAttribute("skinIndex"));
  const weights = readFloatAttr(geo.getAttribute("skinWeight"));
  geo.setAttribute("aT2aSkinJoints", new THREE.BufferAttribute(joints, 4));
  geo.setAttribute("aT2aSkinWeights", new THREE.BufferAttribute(weights, 4));
  return { boneNodeIds, inverseBindMatrices };
}

export const POINT_MARKER_LIMIT = 4096;

export function selectedElements(geometry) {
  const index = geometry.getIndex();
  const total = index?.count ?? geometry.getAttribute("position")?.count ?? 0;
  const { start, count } = geometry.drawRange;
  const first = Math.max(0, start);
  return {
    count: Math.max(0, Math.min(total, start + count) - first),
    at: i => index ? index.getX(first + i) : first + i,
  };
}

export function buildLineRibbonGeometry(lineObj) {
  const pos = lineObj.geometry?.getAttribute("position");
  if (!pos || pos.count < 2) return null;
  const { count: n, at } = selectedElements(lineObj.geometry);
  const pairs = [], step = lineObj.isLineSegments ? 2 : 1;
  for (let i = 0; i + 1 < n; i += step) pairs.push([at(i), at(i + 1)]);
  if (lineObj.isLineLoop && n > 2) pairs.push([at(n - 1), at(0)]);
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
  const selected = selectedElements(pointsObj.geometry);
  const count = Math.min(selected.count, POINT_MARKER_LIMIT);
  if (!count) return null;
  if (count < selected.count) console.warn("Point proxy truncated from " + selected.count + " to " + count + " markers.");
  const r = Math.max(0.0025, Math.min(0.03, Number(pointsObj.material?.size ?? 0.03) * 0.16));
  const colAttr = pointsObj.geometry.getAttribute("color");
  const ov = [[r, 0, 0], [-r, 0, 0], [0, r, 0], [0, -r, 0], [0, 0, r], [0, 0, -r]];
  const ot = [[0, 2, 4], [4, 2, 1], [1, 2, 5], [5, 2, 0], [4, 3, 0], [1, 3, 4], [5, 3, 1], [0, 3, 5]];
  const verts = [], cols = [], indices = [];
  for (let element = 0; element < count; element += 1) {
    const i = selected.at(element);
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
