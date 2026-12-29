const PIPELINE_ATTRIBUTES = new Set(["position", "normal", "uv", "color", "tangent", "skinIndex", "skinWeight"]);
const CLASS_LIMIT = 2 ** 21;

function componentBits(array) {
  const bytes = array.BYTES_PER_ELEMENT;
  if (array instanceof Float32Array) return new Uint32Array(array.buffer, array.byteOffset, array.length);
  if (bytes === 4) return new Uint32Array(array.buffer, array.byteOffset, array.length);
  return array;
}

function denseArray(attr) {
  if (!attr.isInterleavedBufferAttribute) return attr.array.subarray(0, attr.count * attr.itemSize);
  const out = new attr.array.constructor(attr.count * attr.itemSize);
  for (let i = 0; i < attr.count; i += 1) {
    const at = i * attr.data.stride + attr.offset;
    for (let c = 0; c < attr.itemSize; c += 1) out[i * attr.itemSize + c] = attr.array[at + c];
  }
  return out;
}

export function collectCustomAttributes(geometry) {
  const count = geometry.getAttribute("position")?.count ?? 0, out = [];
  for (const [name, attr] of Object.entries(geometry.attributes)) {
    if (PIPELINE_ATTRIBUTES.has(name) || name.startsWith("aT2a") || attr.count !== count) continue;
    out.push({ name, array: denseArray(attr), itemSize: attr.itemSize, normalized: attr.normalized === true });
  }
  return out.sort((a, b) => (a.name < b.name ? -1 : 1));
}

export function computeVertexClasses(attributes, count) {
  if (count > CLASS_LIMIT) return Uint32Array.from({ length: count }, (_, i) => i);
  let classes = new Uint32Array(count);
  for (const { array, itemSize } of attributes) {
    const bits = componentBits(array);
    for (let c = 0; c < itemSize; c += 1) {
      const seen = new Map(), next = new Uint32Array(count);
      for (let i = 0; i < count; i += 1) {
        const key = classes[i] * 4294967296 + (bits[i * itemSize + c] >>> 0);
        let id = seen.get(key);
        if (id === undefined) { id = seen.size; seen.set(key, id); }
        next[i] = id;
      }
      classes = next;
    }
  }
  return classes;
}

export function gatherCustomAttributes(ns, geometry, attributes, sourceVertices) {
  for (const { name, array, itemSize, normalized } of attributes) {
    const out = new array.constructor(sourceVertices.length * itemSize);
    for (let i = 0; i < sourceVertices.length; i += 1) {
      const from = sourceVertices[i] * itemSize;
      for (let c = 0; c < itemSize; c += 1) out[i * itemSize + c] = array[from + c];
    }
    geometry.setAttribute(name, new ns.BufferAttribute(out, itemSize, normalized));
  }
}

export function interleaveFloatAttributes(ns, geometry) {
  const entries = Object.entries(geometry.attributes);
  // WHY(platform): WebGPU guarantees eight vertex buffers. The bake adds UVs and tangents to an already populated source layout.
  if (entries.length <= 8) return;
  const attrs = entries.filter(([, attr]) => attr.array instanceof Float32Array && !attr.isInterleavedBufferAttribute);
  const count = geometry.getAttribute("position").count;
  const stride = attrs.reduce((sum, [, a]) => sum + a.itemSize, 0);
  const packed = new Float32Array(count * stride), buffer = new ns.InterleavedBuffer(packed, stride);
  let offset = 0;
  for (const [name, attr] of attrs) {
    const { array, itemSize } = attr;
    for (let i = 0; i < count; i += 1) {
      for (let c = 0; c < itemSize; c += 1) packed[i * stride + offset + c] = array[i * itemSize + c];
    }
    geometry.setAttribute(name, new ns.InterleavedBufferAttribute(buffer, itemSize, offset, attr.normalized));
    offset += itemSize;
  }
}
