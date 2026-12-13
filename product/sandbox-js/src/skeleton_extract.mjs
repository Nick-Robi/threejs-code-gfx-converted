import { THREE } from "./vendor_refs.mjs";
import { isObjectVisible, sanitizeSceneGeometries } from "./clock.mjs";
import { detectSymmetryPairs, extractPrimitiveSpine, spineToJoints } from "./skeleton_spines.mjs";

const PIVOT_RE = /(?:pivot|joint|hinge|gimbal|turret|yaw|pitch|roll|socket|mount|attach|cradle)/i;
const BONE_RE = /(?:bone|arm|leg|spine|neck|head|tail|wing|finger|claw)/i;

function computeLocalBounds(geo) {
  const pos = geo.getAttribute("position");
  if (!pos || pos.count === 0) return { min: [0, 0, 0], max: [0, 0, 0] };
  let minX = Infinity, minY = Infinity, minZ = Infinity, maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
  for (let i = 0; i < pos.count; i += 1) {
    const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
    if (!Number.isFinite(x + y + z)) continue;
    if (x < minX) minX = x; if (y < minY) minY = y; if (z < minZ) minZ = z;
    if (x > maxX) maxX = x; if (y > maxY) maxY = y; if (z > maxZ) maxZ = z;
  }
  if (!Number.isFinite(minX + minY + minZ + maxX + maxY + maxZ)) return { min: [0, 0, 0], max: [0, 0, 0] };
  return { min: [minX, minY, minZ], max: [maxX, maxY, maxZ] };
}

function unionBoxList(boxes) {
  if (boxes.length === 0) return { min: [0, 0, 0], max: [0, 0, 0] };
  let minX = Infinity, minY = Infinity, minZ = Infinity, maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
  for (const b of boxes) {
    if (b.min[0] < minX) minX = b.min[0]; if (b.min[1] < minY) minY = b.min[1]; if (b.min[2] < minZ) minZ = b.min[2];
    if (b.max[0] > maxX) maxX = b.max[0]; if (b.max[1] > maxY) maxY = b.max[1]; if (b.max[2] > maxZ) maxZ = b.max[2];
  }
  return { min: [minX, minY, minZ], max: [maxX, maxY, maxZ] };
}

function boxToJson(box) {
  if (box.isEmpty() || !Number.isFinite(box.min.x + box.min.y + box.min.z + box.max.x + box.max.y + box.max.z)) return null;
  return { min: [box.min.x, box.min.y, box.min.z], max: [box.max.x, box.max.y, box.max.z] };
}

function decomposeTrs(mat) {
  const p = new THREE.Vector3(), q = new THREE.Quaternion(), s = new THREE.Vector3();
  mat.decompose(p, q, s);
  return { position: [p.x, p.y, p.z], rotation: [q.x, q.y, q.z, q.w], scale: [s.x, s.y, s.z] };
}

function mat4ToArray(mat) {
  const e = mat.elements;
  return [e[0], e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8], e[9], e[10], e[11], e[12], e[13], e[14], e[15]];
}

function classifyNodeKind(obj) {
  if (obj.isBone) return "bone-hint";
  if (obj.isBatchedMesh) return "batched-mesh";
  if (obj.isInstancedMesh) return "instanced-mesh";
  if (obj.isMesh) return "mesh";
  if (PIVOT_RE.test(obj.name || "")) return "pivot";
  if (BONE_RE.test(obj.name || "")) return "bone-hint";
  return "group";
}

function collectRetainedSet(root, assetNodeIds, includeInvisible) {
  const keep = new Set([root]);
  const addWithAncestors = (obj) => {
    let cur = obj;
    while (cur) { keep.add(cur); if (cur === root) break; cur = cur.parent; }
  };
  root.traverse((obj) => {
    if (!includeInvisible && !isObjectVisible(obj, root)) return;
    if (assetNodeIds && !assetNodeIds.has(obj.uuid) && !assetNodeIds.has(obj.name)) return;
    addWithAncestors(obj);
    if (obj.isSkinnedMesh && obj.skeleton && Array.isArray(obj.skeleton.bones)) {
      for (const bone of obj.skeleton.bones) if (bone) addWithAncestors(bone);
    }
  });
  return keep;
}

function computePivotNormalization(retained, unitScale, normalizePivot) {
  const boxes = [], tmp = new THREE.Box3();
  for (const obj of retained) {
    if (obj.isSkinnedMesh && obj.skeleton) {
      obj.skeleton.update();
      if (typeof obj.computeBoundingBox === "function") obj.computeBoundingBox();
      if (obj.boundingBox && !obj.boundingBox.isEmpty()) {
        tmp.copy(obj.boundingBox).applyMatrix4(obj.matrixWorld);
        const b = boxToJson(tmp); if (b) boxes.push(b);
        continue;
      }
    }
    if ((obj.isMesh || obj.isLine || obj.isPoints) && obj.geometry) {
      obj.geometry.computeBoundingBox();
      if (obj.geometry.boundingBox) {
        tmp.copy(obj.geometry.boundingBox).applyMatrix4(obj.matrixWorld);
        const b = boxToJson(tmp); if (b) boxes.push(b);
      }
    } else if (obj.isSprite) {
      tmp.setFromObject(obj);
      const b = boxToJson(tmp); if (b) boxes.push(b);
    }
  }
  const merged = unionBoxList(boxes);
  const [tx, ty, tz] = normalizePivot
    ? [-((merged.min[0] + merged.max[0]) * 0.5) * unitScale, -merged.min[1] * unitScale, -((merged.min[2] + merged.max[2]) * 0.5) * unitScale]
    : [0, 0, 0];
  return {
    originalMinY: merged.min[1], translationOffset: [tx, ty, tz], unitScale, upAxis: "+Y", forwardAxis: "-Z",
    normalizedBounds: {
      min: [merged.min[0] * unitScale + tx, merged.min[1] * unitScale + ty, merged.min[2] * unitScale + tz],
      max: [merged.max[0] * unitScale + tx, merged.max[1] * unitScale + ty, merged.max[2] * unitScale + tz],
    },
  };
}

export function extractSkeletonFromScene(scene, opts = {}) {
  sanitizeSceneGeometries(scene);
  scene.updateMatrixWorld(true);
  const unitScale = opts.unitScale ?? 1, normalizePivot = opts.normalizePivot ?? true, includeInvisible = opts.includeInvisible ?? false;
  const retained = collectRetainedSet(scene, opts.assetNodeIds, includeInvisible);
  const pivot = opts.pivotNormalization ?? computePivotNormalization(retained, unitScale, normalizePivot);
  const normMat = new THREE.Matrix4()
    .makeTranslation(pivot.translationOffset[0], pivot.translationOffset[1], pivot.translationOffset[2])
    .multiply(new THREE.Matrix4().makeScale(pivot.unitScale, pivot.unitScale, pivot.unitScale));

  const objToId = new Map(), ordered = [];
  scene.traverse((obj) => {
    if (!retained.has(obj)) return;
    objToId.set(obj, `node_${String(ordered.length).padStart(3, "0")}`);
    ordered.push(obj);
  });

  const nodes = [], primitiveSpines = [], curveSkeletonJoints = [], tmpBox = new THREE.Box3(), uuidToNodeId = new Map();
  for (const obj of ordered) {
    const id = objToId.get(obj);
    uuidToNodeId.set(obj.uuid, id);
    const parentId = obj === scene || !obj.parent ? null : objToId.get(obj.parent) ?? null;
    const childIds = obj.children.filter((c) => objToId.has(c)).map((c) => objToId.get(c));
    const worldNormMat = new THREE.Matrix4().multiplyMatrices(normMat, obj.matrixWorld);
    const worldTransform = decomposeTrs(worldNormMat), localTransform = decomposeTrs(obj.matrix);
    const det = obj.matrixWorld.determinant();
    let localBounds = null, worldBounds = null, primitiveSpineId = null;
    const meshIds = [];
    if (obj.isMesh && obj.geometry) {
      meshIds.push(obj.uuid); localBounds = computeLocalBounds(obj.geometry);
      obj.geometry.computeBoundingBox();
      if (obj.geometry.boundingBox) { tmpBox.copy(obj.geometry.boundingBox).applyMatrix4(worldNormMat); worldBounds = boxToJson(tmpBox); }
      const spine = extractPrimitiveSpine(obj.geometry, id, `spine_${String(primitiveSpines.length).padStart(3, "0")}`, obj.matrixWorld, pivot);
      if (spine) {
        primitiveSpines.push(spine); primitiveSpineId = spine.id;
        if (opts.synthesizeSpineJoints !== false) curveSkeletonJoints.push(...spineToJoints(spine, null, obj.name || id, meshIds));
      }
    }
    nodes.push({
      id, name: obj.name || obj.type || id, parentId, childIds, nodeKind: classifyNodeKind(obj),
      localTransform, worldTransform, worldMatrix: mat4ToArray(worldNormMat), localBounds, worldBounds,
      pivotOrigin: [...worldTransform.position], meshIds, primitiveSpineId, determinant: det, negativeScale: det < 0,
    });
  }
  const nb = pivot.normalizedBounds;
  const diag = Math.hypot(nb.max[0] - nb.min[0], nb.max[1] - nb.min[1], nb.max[2] - nb.min[2]);
  return {
    skeleton: {
      schemaVersion: "1.0.0", rootNodeId: objToId.get(scene), extractionMethod: "analytical",
      pivotNormalization: pivot, nodes, primitiveSpines, curveSkeletonJoints,
      symmetryPairs: detectSymmetryPairs(nodes, diag),
    },
    uuidToNodeId,
  };
}
