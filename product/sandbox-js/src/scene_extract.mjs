import { THREE } from "./vendor_refs.mjs";
import { isObjectVisible, sanitizeGeometryAttributes, sanitizeSceneGeometries } from "./clock.mjs";
import { isWorldSpaceShader } from "./material_meta.mjs";
import { prepareMeshChannels } from "./geometry_channels.mjs";
import {
  bakeMorphTargetsInPlace,
  bakeSkinnedPoseAndExtractSkin,
  buildLineRibbonGeometry,
  buildPointsMarkerGeometry,
  convertUnlitProxyMaterial,
  validateSceneSkins,
} from "./scene_primitives.mjs";

function bakeVertexColorMultiply(geo, color, hadVertexColors) {
  const pos = geo.getAttribute("position");
  if (!pos) return;
  const prev = hadVertexColors ? geo.getAttribute("color") : null;
  const out = new Float32Array(pos.count * 3);
  for (let i = 0; i < pos.count; i += 1) {
    out[i * 3] = (prev ? prev.getX(i) : 1) * color.r;
    out[i * 3 + 1] = (prev ? prev.getY(i) : 1) * color.g;
    out[i * 3 + 2] = (prev ? prev.getZ(i) : 1) * color.b;
  }
  geo.setAttribute("color", new THREE.BufferAttribute(out, 3));
}

function cloneWithVertexColors(mat, cache) {
  if (mat.vertexColors) return mat;
  if (cache && cache.has(mat)) return cache.get(mat);
  const cloned = mat.clone(); cloned.vertexColors = true; cloned.needsUpdate = true;
  if (cache) cache.set(mat, cloned);
  return cloned;
}

function sliceGeometryByRange(geo, start, count) {
  const pos = geo.getAttribute("position");
  if (!pos || count <= 0) return null;
  const idx = geo.getIndex(), total = idx ? idx.count : pos.count;
  const s = Math.max(0, Math.min(total, start)), e = Math.max(s, Math.min(total, s + count));
  const elemCount = Math.floor((e - s) / 3) * 3;
  if (elemCount <= 0) return null;

  const oldToNew = new Map(), remap = [], newIndices = new Uint32Array(elemCount);
  for (let i = 0; i < elemCount; i += 1) {
    const ov = idx ? idx.getX(s + i) >>> 0 : s + i;
    let nv = oldToNew.get(ov);
    if (nv === undefined) { nv = remap.length; oldToNew.set(ov, nv); remap.push(ov); }
    newIndices[i] = nv;
  }
  const out = new THREE.BufferGeometry(), n = remap.length;
  for (const [name, attr] of Object.entries(geo.attributes)) {
    if (attr instanceof THREE.InterleavedBufferAttribute) {
      const arr = new Float32Array(n * attr.itemSize);
      for (let i = 0; i < n; i += 1) for (let k = 0; k < attr.itemSize; k += 1) arr[i * attr.itemSize + k] = attr.getComponent(remap[i], k);
      out.setAttribute(name, new THREE.BufferAttribute(arr, attr.itemSize, attr.normalized));
    } else if (attr instanceof THREE.BufferAttribute) {
      const arr = new attr.array.constructor(n * attr.itemSize);
      for (let i = 0; i < n; i += 1) {
        const sb = remap[i] * attr.itemSize, db = i * attr.itemSize;
        for (let k = 0; k < attr.itemSize; k += 1) arr[db + k] = attr.array[sb + k] ?? 0;
      }
      out.setAttribute(name, new THREE.BufferAttribute(arr, attr.itemSize, attr.normalized));
    }
  }
  out.setIndex(new THREE.BufferAttribute(newIndices, 1));
  out.computeBoundingBox(); out.computeBoundingSphere();
  return out;
}

function mergeSlicedGeometries(geos) {
  let totalV = 0, totalI = 0;
  for (const g of geos) {
    const p = g.getAttribute("position"); if (!p) return null;
    totalV += p.count; totalI += g.getIndex() ? g.getIndex().count : p.count;
  }
  const merged = new THREE.BufferGeometry();
  for (const name of Object.keys(geos[0].attributes)) {
    const first = geos[0].getAttribute(name);
    if (!first || !geos.every((g) => g.getAttribute(name))) continue;
    const buf = new first.array.constructor(totalV * first.itemSize);
    let off = 0;
    for (const g of geos) { const a = g.getAttribute(name); buf.set(a.array.subarray(0, a.count * a.itemSize), off); off += a.count * a.itemSize; }
    merged.setAttribute(name, new THREE.BufferAttribute(buf, first.itemSize, first.normalized));
  }
  const indices = new Uint32Array(totalI);
  let vOff = 0, iOff = 0;
  for (const g of geos) {
    const p = g.getAttribute("position"), idx = g.getIndex();
    if (idx) { for (let i = 0; i < idx.count; i += 1) indices[iOff + i] = idx.getX(i) + vOff; iOff += idx.count; }
    else { for (let i = 0; i < p.count; i += 1) indices[iOff + i] = i + vOff; iOff += p.count; }
    vOff += p.count;
  }
  merged.setIndex(new THREE.BufferAttribute(indices, 1));
  merged.computeBoundingBox(); merged.computeBoundingSphere();
  return merged;
}

function splitMultiMaterialGeometry(geo, materialProp) {
  const { start, count } = geo.drawRange;
  const total = geo.index?.count ?? geo.attributes.position?.count ?? 0;
  const end = Math.min(total, start + count);
  if (!Array.isArray(materialProp)) {
    if (!materialProp?.visible || end <= start) return [];
    const geometry = start === 0 && end === total ? geo : sliceGeometryByRange(geo, start, end - start);
    return geometry ? [{ geometry, material: materialProp, suffix: "" }] : [];
  }
  const byMat = new Map();
  for (const group of geo.groups) {
    const mi = group.materialIndex ?? 0;
    const first = Math.max(start, group.start);
    const last = Math.min(end, group.start + group.count);
    if (!materialProp[mi]?.visible || last <= first) continue;
    let list = byMat.get(mi); if (!list) { list = []; byMat.set(mi, list); }
    list.push({ start: first, count: last - first });
  }
  const out = [];
  for (const [mi, gList] of byMat.entries()) {
    const mat = materialProp[mi];
    const parts = gList.map((g) => sliceGeometryByRange(geo, g.start, g.count)).filter(Boolean);
    if (parts.length === 0) continue;
    if (parts.length === 1) { out.push({ geometry: parts[0], material: mat, suffix: `_mat${mi}` }); continue; }
    const merged = mergeSlicedGeometries(parts);
    for (const p of parts) p.dispose();
    if (merged) out.push({ geometry: merged, material: mat, suffix: `_mat${mi}` });
  }
  return out;
}

function extractBatchedRange(mesh, geoId) {
  const range = mesh.getGeometryRangeAt(geoId);
  if (!range || range.vertexCount <= 0) return null;
  const src = mesh.geometry, geo = new THREE.BufferGeometry();
  for (const [name, attr] of Object.entries(src.attributes)) {
    if (attr instanceof THREE.BufferAttribute) {
      geo.setAttribute(name, new THREE.BufferAttribute(attr.array.slice(range.vertexStart * attr.itemSize, (range.vertexStart + range.vertexCount) * attr.itemSize), attr.itemSize, attr.normalized));
    }
  }
  const idx = src.getIndex();
  if (idx && range.indexCount > 0) {
    const out = new Uint32Array(range.indexCount);
    for (let i = 0; i < range.indexCount; i += 1) out[i] = (idx.getX(range.indexStart + i) - range.vertexStart) >>> 0;
    geo.setIndex(new THREE.BufferAttribute(out, 1));
  }
  return prepareMeshChannels(geo);
}

function instanceBuffer(attribute) {
  if (attribute.isInstancedBufferAttribute) return attribute;
  if (attribute.data?.isInstancedInterleavedBuffer) return attribute.data;
}

function expandInstancedAttributes(geo, idx) {
  const pos = geo.getAttribute("position"); if (!pos) return;
  for (const [name, attr] of Object.entries(geo.attributes)) {
    const stream = instanceBuffer(attr);
    if (stream) {
      const arr = new Float32Array(pos.count * attr.itemSize);
      const source = Math.floor(idx / stream.meshPerAttribute);
      for (let component = 0; component < attr.itemSize; component += 1) arr[component] = attr.getComponent(source, component);
      for (let offset = attr.itemSize; offset < arr.length; offset += attr.itemSize) arr.copyWithin(offset, 0, attr.itemSize);
      geo.setAttribute(name, new THREE.BufferAttribute(arr, attr.itemSize));
    }
  }
}

function normalizeWebGpuNarrowIntAttributes(parts) {
  for (const p of parts) {
    if (!p.geometry?.attributes) continue;
    sanitizeGeometryAttributes(p.geometry);
    for (const [name, attr] of Object.entries(p.geometry.attributes)) {
      if (!(attr instanceof THREE.BufferAttribute)) continue;
      const isNarrowInt =
        attr.array instanceof Uint8Array ||
        attr.array instanceof Int8Array ||
        attr.array instanceof Uint16Array ||
        attr.array instanceof Int16Array;
      // WHY(spec): WebGPU `GPUVertexFormat` lacks 1- and 3-component 8/16-bit vertex formats so promote to float32.
      if (isNarrowInt && (attr.itemSize === 1 || attr.itemSize === 3)) {
        const out = new Float32Array(attr.count * attr.itemSize);
        for (let i = 0; i < attr.count; i += 1) {
          for (let c = 0; c < attr.itemSize; c += 1) out[i * attr.itemSize + c] = attr.getComponent(i, c);
        }
        p.geometry.setAttribute(name, new THREE.BufferAttribute(out, attr.itemSize));
      }
    }
  }
}

export function extractRawPartsFromScene(scene, opts = {}, uuidToNodeId = null) {
  validateSceneSkins(scene);
  sanitizeSceneGeometries(scene);
  const parts = [], reasons = new Set();
  const vcClones = new Map();
  let instancedMeshCount = 0, batchedMeshCount = 0, expandedInstanceCount = 0, preservedInstancingCount = 0;
  const tmpMat = new THREE.Matrix4(), tmpColor = new THREE.Color();

  scene.traverse((obj) => {
    if (!opts.includeInvisible && !isObjectVisible(obj, scene)) return;
    if (opts.assetNodeIds && !opts.assetNodeIds.has(obj.uuid) && !opts.assetNodeIds.has(obj.name)) return;

    if (obj.isBatchedMesh) {
      batchedMeshCount += 1;
      const primaryMat = Array.isArray(obj.material) ? obj.material[0] || new THREE.MeshStandardMaterial() : obj.material;
      const hasColors = !!obj._colorsTexture;
      let count = 0;
      for (let i = 0; i < obj.maxInstanceCount; i += 1) {
        let vis = false, gid = -1;
        try { vis = obj.getVisibleAt(i); gid = obj.getGeometryIdAt(i); } catch { continue; }
        if (!vis || gid < 0) continue;
        const geo = extractBatchedRange(obj, gid); if (!geo) continue;
        obj.getMatrixAt(i, tmpMat);
        const wm = new THREE.Matrix4().multiplyMatrices(obj.matrixWorld, tmpMat);
        let mat = primaryMat, bakedColor = false;
        if (hasColors) { obj.getColorAt(i, tmpColor); bakeVertexColorMultiply(geo, tmpColor, primaryMat.vertexColors); mat = cloneWithVertexColors(primaryMat, vcClones); bakedColor = true; }
        parts.push({ name: `${obj.name || "batched"}_inst_${i}`, sourceNodeId: obj.uuid, geometry: geo, material: mat, worldMatrix: wm, bakedInstanceColor: bakedColor, sourceMesh: obj });
        count += 1;
      }
      if (count > 0) { reasons.add("batched-mesh-unpack"); expandedInstanceCount += count; }
      return;
    }

    if (obj.isInstancedMesh) {
      instancedMeshCount += 1;
      const baseMat = Array.isArray(obj.material) ? obj.material[0] || new THREE.MeshStandardMaterial() : obj.material;
      const instReasons = [];
      if (obj.instanceColor !== null) instReasons.push("instance-color");
      if (Object.values(obj.geometry.attributes).some(instanceBuffer)) instReasons.push("custom-instanced-attribute");
      if (isWorldSpaceShader(baseMat)) instReasons.push("world-space-shader");
      if (opts.expandAllInstances || opts.targetRequiresUnpackedInstances) instReasons.push("engine-preset-requires-unpacked");
      if (opts.preserveInstancing && instReasons.length === 0) instReasons.push("transfer-requires-unpacked");
      if (instReasons.length === 0) instReasons.push("engine-preset-requires-unpacked");
      for (const r of instReasons) reasons.add(r);
      const hasInstColor = obj.instanceColor !== null;
      const carrier = obj.morphTexture ? new THREE.Mesh(obj.geometry, obj.material) : null;
      for (let i = 0; i < obj.count; i += 1) {
        obj.getMatrixAt(i, tmpMat);
        const wm = new THREE.Matrix4().multiplyMatrices(obj.matrixWorld, tmpMat);
        const geo = obj.geometry.clone(); expandInstancedAttributes(geo, i);
        if (carrier) {
          obj.getMorphAt(i, carrier);
          bakeMorphTargetsInPlace(carrier, geo);
        } else prepareMeshChannels(geo);
        if (hasInstColor) obj.getColorAt(i, tmpColor);
        for (const sp of splitMultiMaterialGeometry(geo, obj.material)) {
          const partGeo = sp.geometry;
          if (hasInstColor) bakeVertexColorMultiply(partGeo, tmpColor, sp.material.vertexColors);
          let partWm = wm;
          // WHY(spec): Three.js WebGPU InstancedMesh applies instanceMatrix before material.positionNode.
          if (sp.material?.isNodeMaterial && sp.material?.positionNode) {
            partGeo.applyMatrix4(tmpMat);
            if (tmpMat.determinant() < 0) {
              const ix = partGeo.getIndex();
              if (ix) {
                for (let k = 0; k + 2 < ix.count; k += 3) {
                  const b = ix.getX(k + 1);
                  ix.setX(k + 1, ix.getX(k + 2));
                  ix.setX(k + 2, b);
                }
                ix.needsUpdate = true;
              }
              const nm = partGeo.getAttribute("normal");
              if (nm) {
                for (let k = 0; k < nm.count; k += 1) nm.setXYZ(k, -nm.getX(k), -nm.getY(k), -nm.getZ(k));
                nm.needsUpdate = true;
              }
            }
            partWm = obj.matrixWorld.clone();
          }
          parts.push({ name: `${obj.name || "instanced"}_${i}${sp.suffix}`, sourceNodeId: obj.uuid, geometry: partGeo, material: hasInstColor ? cloneWithVertexColors(sp.material, vcClones) : sp.material, worldMatrix: partWm, bakedInstanceColor: hasInstColor, sourceMesh: obj });
        }
        expandedInstanceCount += 1;
      }
      return;
    }

    if (obj.isMesh && obj.geometry) {
      const cloned = obj.geometry.clone();
      bakeMorphTargetsInPlace(obj, cloned);
      const skinInfo = bakeSkinnedPoseAndExtractSkin(obj, cloned, uuidToNodeId);
      for (const sp of splitMultiMaterialGeometry(cloned, obj.material)) {
        parts.push({
          name: `${obj.name || `mesh_${parts.length}`}${sp.suffix}`, sourceNodeId: obj.uuid,
          geometry: sp.geometry, material: sp.material, worldMatrix: obj.matrixWorld.clone(),
          bakedInstanceColor: false, sourceMesh: obj, skinBoneNodeIds: skinInfo?.boneNodeIds ?? [],
          skinInverseBindMatrices: skinInfo?.inverseBindMatrices,
        });
      }
      return;
    }
    if (obj.isLine && obj.geometry) {
      const geo = buildLineRibbonGeometry(obj);
      if (geo) parts.push({ name: obj.name || `line_${parts.length}`, sourceNodeId: obj.uuid, geometry: geo, material: convertUnlitProxyMaterial(obj.material, true), worldMatrix: obj.matrixWorld.clone(), bakedInstanceColor: false, sourceMesh: obj });
      return;
    }
    if (obj.isPoints && obj.geometry) {
      const geo = buildPointsMarkerGeometry(obj);
      if (geo) parts.push({ name: obj.name || `points_${parts.length}`, sourceNodeId: obj.uuid, geometry: geo, material: convertUnlitProxyMaterial(obj.material, false), worldMatrix: obj.matrixWorld.clone(), bakedInstanceColor: false, sourceMesh: obj });
      return;
    }
    if (obj.isSprite) {
      parts.push({ name: obj.name || `sprite_${parts.length}`, sourceNodeId: obj.uuid, geometry: new THREE.PlaneGeometry(1, 1), material: convertUnlitProxyMaterial(obj.material, true), worldMatrix: obj.matrixWorld.clone(), bakedInstanceColor: false, sourceMesh: obj });
    }
  });

  normalizeWebGpuNarrowIntAttributes(parts);
  return { parts, instanceStats: { instancedMeshCount, batchedMeshCount, expandedInstanceCount, preservedInstancingCount, reasons: Array.from(reasons) } };
}
