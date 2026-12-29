import { THREE } from "./vendor_refs.mjs";

export function prepareMeshChannels(geometry, copy = false) {
  const { position, normal } = geometry.attributes;
  if (!position) return geometry;
  const targets = geometry.morphAttributes ?? {};
  const count = Math.max(targets.position?.length ?? 0, targets.normal?.length ?? 0, targets.color?.length ?? 0);
  const rebuild = normal ? normal.count !== position.count || normal.itemSize < 3 : !!targets.normal?.length;
  if (count) {
    for (const channel of ["position", "normal", "color"]) {
      const list = targets[channel];
      if (!list || (channel === "position" && !list.length)) continue;
      if (list.length !== count || list.some(attr => attr.count !== position.count || attr.itemSize < 3)) {
        throw new Error("Inconsistent morph target dimensions for " + channel);
      }
    }
  }
  const needsPosition = count && !targets.position?.length;
  if (!rebuild && !needsPosition) return geometry;
  const out = copy ? geometry.clone() : geometry;
  if (rebuild) {
    out.deleteAttribute("normal");
    out.computeVertexNormals();
  }
  if (needsPosition) {
    const neutral = out.morphTargetsRelative
      ? new THREE.BufferAttribute(new Float32Array(position.count * 3), 3)
      : out.attributes.position;
    out.morphAttributes.position = Array(count).fill(neutral);
  }
  return out;
}

export function withMeshChannels(scene, draw) {
  const copies = new Map(), changed = [];
  function restore() {
    for (const [mesh, source] of changed) {
      if (mesh.geometry === copies.get(source)) mesh.geometry = source;
    }
    for (const [source, copy] of copies) if (copy !== source) copy.dispose();
  }
  let asyncDraw = false;
  try {
    scene?.traverseVisible?.(mesh => {
      const source = mesh.geometry;
      if (!mesh.isMesh || !source?.isBufferGeometry) return;
      if (!copies.has(source)) copies.set(source, prepareMeshChannels(source, true));
      const copy = copies.get(source);
      if (copy !== source) {
        changed.push([mesh, source]);
        mesh.geometry = copy;
      }
    });
    const result = draw();
    if (typeof result?.then !== "function" || !changed.length) return result;
    asyncDraw = true;
    return Promise.resolve(result).finally(restore);
  } finally {
    if (!asyncDraw) restore();
  }
}

export function meshRenderer(render) {
  return function (scene, ...args) {
    return withMeshChannels(scene, () => render.call(this, scene, ...args));
  };
}
