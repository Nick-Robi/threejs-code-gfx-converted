export const realPerformanceNow = performance.now.bind(performance);
export const realSetTimeout = window.setTimeout.bind(window);
export const realFetch = typeof window.fetch === "function" ? window.fetch.bind(window) : null;
export const realGetContext = HTMLCanvasElement.prototype.getContext;
export const realConsoleError = console.error.bind(console);
export const realConsoleWarn = console.warn.bind(console);
export const realConsoleLog = console.log.bind(console);
export const realImageSrcDesc =
  typeof window.Image === "function"
    ? Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "src")
    : null;
export const realRequestAdapter =
  typeof navigator !== "undefined" &&
  navigator.gpu &&
  typeof navigator.gpu.requestAdapter === "function"
    ? navigator.gpu.requestAdapter.bind(navigator.gpu)
    : null;

export function toBase64(typedArray) {
  const bytes = new Uint8Array(typedArray.buffer, typedArray.byteOffset, typedArray.byteLength);
  const chunks = [];
  const step = 32768;
  for (let i = 0; i < bytes.length; i += step) {
    chunks.push(String.fromCharCode(...bytes.subarray(i, i + step)));
  }
  return btoa(chunks.join(""));
}

export function fromBase64(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) out[i] = bin.charCodeAt(i);
  return out;
}

export function readFloatAttr(attr) {
  const out = new Float32Array(attr.count * attr.itemSize);
  for (let i = 0; i < attr.count; i += 1) {
    for (let j = 0; j < attr.itemSize; j += 1) {
      out[i * attr.itemSize + j] = attr.getComponent(i, j);
    }
  }
  return out;
}

export function readColorRgb(attr) {
  const out = new Float32Array(attr.count * 3);
  for (let i = 0; i < attr.count; i += 1) {
    out[i * 3] = attr.getComponent(i, 0);
    out[i * 3 + 1] = attr.itemSize > 1 ? attr.getComponent(i, 1) : 0;
    out[i * 3 + 2] = attr.itemSize > 2 ? attr.getComponent(i, 2) : 0;
  }
  return out;
}

export function readU16Joints(attr) {
  const out = new Uint16Array(attr.count * 4);
  for (let i = 0; i < attr.count; i += 1) {
    for (let j = 0; j < 4; j += 1) {
      const v = j < attr.itemSize ? attr.getComponent(i, j) : 0;
      out[i * 4 + j] = Math.max(0, Math.min(65535, Math.round(v)));
    }
  }
  return out;
}

export function readF32Weights(attr) {
  const out = new Float32Array(attr.count * 4);
  for (let i = 0; i < attr.count; i += 1) {
    let w0 = attr.getComponent(i, 0);
    let w1 = attr.itemSize > 1 ? attr.getComponent(i, 1) : 0;
    let w2 = attr.itemSize > 2 ? attr.getComponent(i, 2) : 0;
    let w3 = attr.itemSize > 3 ? attr.getComponent(i, 3) : 0;
    const sum = w0 + w1 + w2 + w3;
    if (sum > 1e-6) {
      w0 /= sum;
      w1 /= sum;
      w2 /= sum;
      w3 /= sum;
    } else {
      w0 = 1;
      w1 = 0;
      w2 = 0;
      w3 = 0;
    }
    out[i * 4] = w0;
    out[i * 4 + 1] = w1;
    out[i * 4 + 2] = w2;
    out[i * 4 + 3] = w3;
  }
  return out;
}

export function extractIndices(geometry) {
  const pos = geometry.getAttribute("position");
  if (!pos) return new Uint32Array(0);
  const idx = geometry.getIndex();
  if (idx) {
    const count = Math.floor(idx.count / 3) * 3;
    const out = new Uint32Array(count);
    for (let i = 0; i < count; i += 1) out[i] = idx.getX(i) >>> 0;
    return out;
  }
  const count = Math.floor(pos.count / 3) * 3;
  const out = new Uint32Array(count);
  for (let i = 0; i < count; i += 1) out[i] = i;
  return out;
}

export function isObjectVisible(obj, root) {
  let cur = obj;
  while (cur) {
    if (!cur.visible) return false;
    if (root && cur === root) break;
    cur = cur.parent;
  }
  return true;
}

export function sanitizeGeometryAttributes(geometry) {
  if (!geometry || !geometry.attributes) return 0;
  let fixed = 0;
  let posFixed = false;
  for (const [name, attr] of Object.entries(geometry.attributes)) {
    const arr = attr && attr.array;
    if (!(arr instanceof Float32Array || arr instanceof Float64Array)) continue;
    let touched = false;
    for (let i = 0; i < arr.length; i += 1) {
      if (!Number.isFinite(arr[i])) {
        arr[i] = 0;
        fixed += 1;
        touched = true;
      }
    }
    if (touched) {
      attr.needsUpdate = true;
      if (name === "position") posFixed = true;
    }
  }
  if (posFixed) {
    geometry.boundingBox = null;
    geometry.boundingSphere = null;
  }
  return fixed;
}

export function sanitizeSceneGeometries(scene) {
  if (!scene || typeof scene.traverse !== "function") return 0;
  const seen = new Set();
  let fixed = 0;
  scene.traverse((obj) => {
    if (obj && obj.geometry && !seen.has(obj.geometry)) {
      seen.add(obj.geometry);
      fixed += sanitizeGeometryAttributes(obj.geometry);
    }
  });
  return fixed;
}
