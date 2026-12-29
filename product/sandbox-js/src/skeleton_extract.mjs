import { THREE } from "./vendor_refs.mjs";
import { isObjectVisible, sanitizeSceneGeometries } from "./clock.mjs";
import { skinBoneKey, validateSceneSkins } from "./scene_primitives.mjs";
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

function placementBounds(obj) {
  if (obj.isInstancedMesh) {
    obj.geometry.computeBoundingBox();
    obj.computeBoundingBox();
    return obj.boundingBox;
  }
  const bounds = new THREE.Box3(), part = new THREE.Box3(), matrix = new THREE.Matrix4();
  for (let i = 0; i < obj.maxInstanceCount; i += 1) {
    try { if (!obj.getVisibleAt(i)) continue; } catch { continue; }
    if (!obj.getBoundingBoxAt(obj.getGeometryIdAt(i), part)) continue;
    obj.getMatrixAt(i, matrix);
    bounds.union(part.applyMatrix4(matrix));
  }
  return bounds;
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

function computePivotNormalization(retained, unitScale, normalizePivot, placements) {
  const boxes = [], tmp = new THREE.Box3();
  for (const obj of retained) {
    if (placements.has(obj)) {
      const bounds = boxToJson(tmp.copy(placements.get(obj)).applyMatrix4(obj.matrixWorld));
      if (bounds) boxes.push(bounds);
      continue;
    }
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

function sameTransform(a, b) {
  return a.elements.every((v, i) => Math.abs(v - b.elements[i]) < 1e-8);
}

function registerDetachedRigs(scene, ordered, nodes, uuidToNodeId) {
  const spaces = [{ offset: new THREE.Matrix4(), copies: new Map(ordered.map((obj, i) => [obj, nodes[i]])) }];
  function attach(parent, local, name, nodeKind) {
    const id = `node_${String(nodes.length).padStart(3, "0")}`;
    const world = new THREE.Matrix4().fromArray(parent.worldMatrix).multiply(local);
    const worldTransform = decomposeTrs(world), determinant = world.determinant();
    const node = {
      id, name, parentId: parent.id, childIds: [], nodeKind, localTransform: decomposeTrs(local),
      worldTransform, worldMatrix: world.toArray(), localBounds: null, worldBounds: null,
      pivotOrigin: [...worldTransform.position], meshIds: [], primitiveSpineId: null, determinant, negativeScale: determinant < 0,
    };
    parent.childIds.push(id);
    nodes.push(node);
    return node;
  }
  function copyChain(obj, copies) {
    if (!copies.has(obj)) {
      const parent = copyChain(obj.parent, copies);
      copies.set(obj, attach(parent, obj.matrix, obj.name || obj.type, obj.isBone ? "bone-hint" : "group"));
    }
    return copies.get(obj);
  }
  for (const mesh of ordered) {
    if (!mesh.isSkinnedMesh || mesh.bindMode !== THREE.DetachedBindMode) continue;
    // WHY(spec): glTF 2.0 ignores the mesh node transform for skinning. Three.js detached meshes apply it after joint blending.
    const offset = mesh.matrixWorld.clone().multiply(mesh.bindMatrixInverse);
    let space = spaces.find(s => sameTransform(s.offset, offset));
    if (!space) {
      const local = scene.matrixWorld.clone().invert().multiply(offset).multiply(scene.matrixWorld);
      const pos = new THREE.Vector3(), rot = new THREE.Quaternion(), scale = new THREE.Vector3();
      local.decompose(pos, rot, scale);
      if (!sameTransform(local, new THREE.Matrix4().compose(pos, rot, scale))) {
        throw new Error("Detached skin offset cannot be represented by a joint TRS");
      }
      const root = attach(nodes[0], local, `${mesh.name || "Skin"}_Space`, "group");
      space = { offset, copies: new Map([[scene, root]]) };
      spaces.push(space);
    }
    for (const bone of mesh.skeleton.bones) uuidToNodeId.set(skinBoneKey(mesh, bone), copyChain(bone, space.copies).id);
  }
}

export function extractSkeletonFromScene(scene, opts = {}) {
  validateSceneSkins(scene);
  sanitizeSceneGeometries(scene);
  const unitScale = opts.unitScale ?? 1, normalizePivot = opts.normalizePivot ?? true, includeInvisible = opts.includeInvisible ?? false;
  const retained = collectRetainedSet(scene, opts.assetNodeIds, includeInvisible);
  const placements = new Map();
  for (const obj of retained) {
    if (obj.isInstancedMesh || obj.isBatchedMesh) placements.set(obj, placementBounds(obj));
  }
  const pivot = opts.pivotNormalization ?? computePivotNormalization(retained, unitScale, normalizePivot, placements);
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
    if (uuidToNodeId.has(obj.uuid)) throw new Error("Ambiguous skeleton node UUID");
    uuidToNodeId.set(obj.uuid, id);
    const parentId = obj === scene || !obj.parent ? null : objToId.get(obj.parent) ?? null;
    const childIds = obj.children.filter((c) => objToId.has(c)).map((c) => objToId.get(c));
    const worldNormMat = new THREE.Matrix4().multiplyMatrices(normMat, obj.matrixWorld);
    const worldTransform = decomposeTrs(worldNormMat), localTransform = decomposeTrs(obj.matrix);
    const det = obj.matrixWorld.determinant();
    let localBounds = null, worldBounds = null, primitiveSpineId = null;
    const meshIds = [];
    if (placements.has(obj)) {
      meshIds.push(obj.uuid);
      localBounds = boxToJson(placements.get(obj));
      worldBounds = boxToJson(tmpBox.copy(placements.get(obj)).applyMatrix4(worldNormMat));
    } else if (obj.isMesh && obj.geometry) {
      meshIds.push(obj.uuid); localBounds = computeLocalBounds(obj.geometry);
      obj.geometry.computeBoundingBox();
      if (obj.geometry.boundingBox) { tmpBox.copy(obj.geometry.boundingBox).applyMatrix4(worldNormMat); worldBounds = boxToJson(tmpBox); }
    }
    if (obj.isMesh && obj.geometry && !obj.isBatchedMesh && (!obj.isInstancedMesh || obj.count === 1)) {
      let spineWorld = obj.matrixWorld;
      if (obj.isInstancedMesh) {
        const instance = new THREE.Matrix4();
        obj.getMatrixAt(0, instance);
        spineWorld = obj.matrixWorld.clone().multiply(instance);
      }
      const spine = extractPrimitiveSpine(obj.geometry, id, `spine_${String(primitiveSpines.length).padStart(3, "0")}`, spineWorld, pivot);
      if (spine) {
        primitiveSpines.push(spine); primitiveSpineId = spine.id;
        if (opts.synthesizeSpineJoints !== false) curveSkeletonJoints.push(...spineToJoints(spine, null, obj.name || id, meshIds));
      }
    }
    nodes.push({
      id, name: obj.name || obj.type || id, parentId, childIds, nodeKind: classifyNodeKind(obj),
      localTransform, worldTransform, worldMatrix: worldNormMat.toArray(), localBounds, worldBounds,
      pivotOrigin: [...worldTransform.position], meshIds, primitiveSpineId, determinant: det, negativeScale: det < 0,
    });
  }
  registerDetachedRigs(scene, ordered, nodes, uuidToNodeId);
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
