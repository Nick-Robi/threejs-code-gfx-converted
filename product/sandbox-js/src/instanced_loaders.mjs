import { BufferGeometryLoader, InstancedInterleavedBuffer, ObjectLoader } from "three";

function restoreInstancing(geometry, json) {
  if (geometry.isInstancedBufferGeometry && Number.isSafeInteger(json.instanceCount) && json.instanceCount >= 0) {
    geometry.instanceCount = json.instanceCount;
  }
  const shared = new Map();
  for (const [name, attribute] of Object.entries(geometry.attributes)) {
    const source = json.data.attributes[name];
    if (attribute.isInstancedBufferAttribute && source.meshPerAttribute !== undefined) {
      attribute.meshPerAttribute = source.meshPerAttribute;
    }
    if (!attribute.isInterleavedBufferAttribute) continue;
    const info = json.data.interleavedBuffers[source.data];
    if (!info.isInstancedInterleavedBuffer) continue;
    const original = attribute.data;
    if (!shared.has(original)) {
      const buffer = new InstancedInterleavedBuffer(original.array, original.stride, info.meshPerAttribute);
      buffer.uuid = original.uuid;
      buffer.setUsage(original.usage);
      shared.set(original, buffer);
    }
    attribute.data = shared.get(original);
  }
  return geometry;
}

export class InstancingGeometryLoader extends BufferGeometryLoader {
  parse(json) {
    return restoreInstancing(super.parse(json), json);
  }
}

export class InstancingObjectLoader extends ObjectLoader {
  #pending;

  parse(json, onLoad) {
    const hasCubeUrls = json.images?.some(({ url }) => Array.isArray(url) && url.some(face => typeof face === "string"));
    if (!hasCubeUrls || typeof onLoad !== "function") return super.parse(json, onLoad);
    const previous = this.#pending;
    const pending = new Set();
    let scene;
    this.#pending = pending;
    try { scene = super.parse(json); }
    finally { this.#pending = previous; }
    function finish({ target }) {
      target.removeEventListener("load", finish);
      target.removeEventListener("error", finish);
      if (pending.delete(target) && pending.size === 0) onLoad(scene);
    }
    for (const image of pending) {
      image.addEventListener("load", finish);
      image.addEventListener("error", finish);
    }
    if (!pending.size) queueMicrotask(() => onLoad(scene));
    return scene;
  }

  parseImages(json, onLoad) {
    const images = super.parseImages(json, onLoad);
    if (this.#pending) {
      for (const { data } of Object.values(images)) {
        for (const image of Array.isArray(data) ? data : [data]) {
          if (image instanceof HTMLImageElement && !image.complete) this.#pending.add(image);
        }
      }
    }
    return images;
  }

  parseGeometries(json, shapes) {
    const geometries = super.parseGeometries(json, shapes);
    for (const source of json ?? []) {
      if (source.type === "BufferGeometry" || source.type === "InstancedBufferGeometry") {
        restoreInstancing(geometries[source.uuid], source);
      }
    }
    return geometries;
  }
}
