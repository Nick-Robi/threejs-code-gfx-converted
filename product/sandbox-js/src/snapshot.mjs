import { POINT_MARKER_LIMIT, selectedElements } from "./scene_primitives.mjs";
import { sanitizeSceneGeometries } from "./clock.mjs";

function countObjectTriangles(obj) {
  const geo = obj && obj.geometry;
  if (!geo || !geo.attributes || !geo.attributes.position) return 0;
  if (obj.isLine || obj.isPoints) {
    const n = selectedElements(geo).count;
    if (obj.isPoints) return Math.min(n, POINT_MARKER_LIMIT) * 8;
    return (obj.isLineSegments ? Math.floor(n / 2) : obj.isLineLoop && n > 2 ? n : Math.max(0, n - 1)) * 8;
  }
  const tris = geo.index ? Math.floor(geo.index.count / 3) : Math.floor(geo.attributes.position.count / 3);
  return obj.isInstancedMesh && typeof obj.count === "number" ? tris * obj.count : tris;
}

function sideToString(threeNs, side) {
  if (side === threeNs.BackSide) return "BackSide";
  if (side === threeNs.DoubleSide) return "DoubleSide";
  return "FrontSide";
}

function primaryMaterial(obj) {
  if (!obj || !obj.material) return null;
  return Array.isArray(obj.material) ? obj.material[0] || null : obj.material;
}

export function extractHarnessSceneSnapshot(h, virtualMs) {
  const ns = h.THREE, sc = h.scene;
  if (!ns || !sc) throw new Error("Sandbox did not produce or render a Three.js Scene.");
  sanitizeSceneGeometries(sc);
  sc.updateMatrixWorld(true);
  h.nodeMap.clear();
  const nodes = [];
  let totalTris = 0, meshCount = 0;
  const tmpBox = new ns.Box3(), totalBox = new ns.Box3();

  const walk = (obj, parentId, idx) => {
    const clean = (obj.name || obj.type || "node").replace(/[^A-Za-z0-9_.-]/g, "_");
    const id = parentId === null ? "root" : `${parentId}/${clean}#${idx}`;
    h.nodeMap.set(id, obj);
    let wb = null, tris = 0;
    const isRend = !!(obj.isMesh || obj.isInstancedMesh || obj.isBatchedMesh || obj.isLine || obj.isPoints || obj.isSprite);
    if (isRend) {
      meshCount += 1;
      tris = countObjectTriangles(obj);
      totalTris += tris;
      if (obj.isInstancedMesh && typeof obj.computeBoundingBox === "function") obj.computeBoundingBox();
      if (obj.isSkinnedMesh && obj.skeleton) obj.skeleton.update();
      tmpBox.setFromObject(obj, true);
      if (!tmpBox.isEmpty() && Number.isFinite(tmpBox.min.x) && Number.isFinite(tmpBox.max.x)) {
        wb = { min: [tmpBox.min.x, tmpBox.min.y, tmpBox.min.z], max: [tmpBox.max.x, tmpBox.max.y, tmpBox.max.z] };
        totalBox.union(tmpBox);
      }
    }
    const mat = primaryMaterial(obj);
    const rawTag = obj.userData && (obj.userData.three2assetStudio || obj.userData.three2assetRole || obj.userData.studioTag);
    const tag = rawTag === "asset" || rawTag === "studio" ? rawTag : null;
    const isHelper = !!(obj.isHelper || (obj.type && obj.type.endsWith("Helper")));
    const objType = obj.isInstancedMesh ? "InstancedMesh" : obj.isBatchedMesh ? "BatchedMesh" : obj.type || "Object3D";
    nodes.push({
      id, name: obj.name || "", objectType: objType, parentId, visible: !!obj.visible,
      isLight: !!obj.isLight, isCamera: !!obj.isCamera, isHelper, isMesh: isRend,
      materialType: mat?.type || undefined, materialSide: mat ? sideToString(ns, mat.side) : undefined,
      geometryType: obj.geometry?.type || undefined, worldBounds: wb, triangleCount: tris, userDataStudioTag: tag,
    });
    const ch = obj.children || [];
    for (let i = 0; i < ch.length; i += 1) walk(ch[i], id, i);
  };
  walk(sc, null, 0);
  return {
    rendererBackend: h.isWebGpu ? "webgpu" : h.renderer ? "webgl2" : "unknown",
    isWebGpu: !!h.isWebGpu, width: h.config.width, height: h.config.height,
    totalTriangles: totalTris, totalDrawCalls: Math.max(h.lastDrawCalls, meshCount), meshCount,
    bounds: totalBox.isEmpty() ? null : { min: [totalBox.min.x, totalBox.min.y, totalBox.min.z], max: [totalBox.max.x, totalBox.max.y, totalBox.max.z] },
    nodes, elapsedVirtualMs: virtualMs, steppedFrames: h.steppedFrames,
  };
}

export function refreshSceneTextures(sc) {
  if (!sc || typeof sc.traverse !== "function") return;
  const slots = ["map", "normalMap", "roughnessMap", "metalnessMap", "emissiveMap", "alphaMap", "bumpMap", "aoMap"];
  sc.traverse((o) => {
    const list = Array.isArray(o.material) ? o.material : o.material ? [o.material] : [];
    for (const m of list) for (const s of slots) if (m && m[s]) m[s].needsUpdate = true;
  });
}
