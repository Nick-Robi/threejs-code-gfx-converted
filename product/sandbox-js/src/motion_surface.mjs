import { THREE_TSL as T, THREE_WEBGPU as W } from "./vendor_refs.mjs";
import { assertNoGpuErrors } from "./gpu_guard.mjs";
import { makeWgRt, readWgRtStriped } from "./bake_webgpu_jfa.mjs";
import { toBase64 } from "./clock.mjs";

const WIDTH = 1024;
const COVERAGE = 0.375;

function eligible(part) {
  const m = part.material;
  return !!m.colorNode && (m.isMeshBasicNodeMaterial || m.type === "MeshBasicNodeMaterial");
}

function probe(part) {
  const geometry = part.geometry.clone();
  const shader = part.material.colorNode;
  const inputs = Object.keys(geometry.attributes).filter(k => k !== "aT2aBakeLocalPos" && k !== "aT2aBakeLocalNorm");
  geometry.setIndex(null);
  geometry.clearGroups();
  geometry.setDrawRange(0, geometry.attributes.position.count);
  const count = geometry.attributes.position.count;
  const height = Math.ceil(count / WIDTH);
  const target = makeWgRt(WIDTH, height);
  const mat = part.material.clone();
  Object.assign(mat, {
    depthTest: false, depthWrite: false, transparent: false, blending: W.NoBlending,
    alphaTest: 0, alphaTestNode: null, alphaHash: false, toneMapped: false, lights: false,
    side: W.DoubleSide, positionNode: null, fragmentNode: null, mrtNode: null,
  });
  // WHY(spec): WebGPU's first attachment row is at positive clip-space Y. Non-indexed points give one pixel per original vertex.
  const id = T.float(T.vertexIndex);
  const x = id.mod(WIDTH).add(0.5).mul(2 / WIDTH).sub(1);
  const y = T.float(1).sub(id.div(WIDTH).floor().add(0.5).mul(2 / height));
  mat.vertexNode = T.vec4(x, y, 0, 1);
  mat.outputNode = T.vec4(T.diffuseColor.rgb, COVERAGE);
  const object = new W.Points(geometry, mat);
  object.frustumCulled = false;
  object.matrixAutoUpdate = false;
  const scene = new W.Scene().add(object);
  return {
    async read(renderer, camera, current) {
      if (current.material.colorNode !== shader || inputs.some(k => !current.geometry.attributes[k])) {
        throw new Error("Animation replaced the surface shader or removed one of its attributes.");
      }
      object.matrix.copy(current.worldMatrix);
      object.matrixWorldNeedsUpdate = true;
      for (const [key, input] of Object.entries(current.geometry.attributes)) {
        const attr = geometry.attributes[key];
        if (!attr || attr.itemSize !== input.itemSize || attr.count !== input.count || attr.normalized !== input.normalized ||
            attr.array.constructor !== input.array.constructor) throw new Error("Animation changed shader attributes.");
        attr.array.set(input.array);
        attr.needsUpdate = true;
      }
      renderer.setRenderTarget(target);
      renderer.render(scene, camera);
      const rgba = await readWgRtStriped(renderer, target, WIDTH, height);
      await assertNoGpuErrors(renderer.backend.device, "animation surface samples");
      const rgb = new Float32Array(count * 3);
      for (let i = 0; i < count; i++) {
        if (rgba[4 * i + 3] !== COVERAGE) throw new Error(`Missing surface sample for ${current.name} vertex ${i}.`);
        for (let c = 0; c < 3; c++) {
          const value = rgba[4 * i + c];
          if (!Number.isFinite(value)) throw new Error("Nonfinite animation surface sample.");
          rgb[3 * i + c] = Math.max(0, value);
        }
      }
      return toBase64(rgb);
    },
    dispose() { geometry.dispose(); mat.dispose(); target.dispose(); },
  };
}

export function createSurfaceSampler(harness, frozen, ids, pose) {
  const { renderer, camera, motionInfo: { looped, times } } = harness;
  if (!renderer?.backend?.isWebGPUBackend || !camera || !frozen.some(eligible)) {
    throw new Error("Surface animation requires WebGPU and a MeshBasicNodeMaterial with a colorNode.");
  }
  const frozenAtZero = !harness.config?.freezeTimeSec && !harness.config?.freezeFrameIndex;
  const probes = new Map();
  return async index => {
    const previous = renderer.getRenderTarget(), capture = renderer.__t2aCaptureRenderer;
    let finished = false;
    try {
      renderer.__t2aCaptureRenderer = true;
      const rest = new Map();
      for (const [i, part] of frozen.entries()) {
        if (!eligible(part)) continue;
        if (!probes.has(i)) probes.set(i, probe(part));
        if (!index && !frozenAtZero) rest.set(i, await probes.get(i).read(renderer, camera, part));
      }
      const { parts, frame } = pose(index);
      const entries = new Map(frame.map(entry => [entry.id, entry]));
      for (const [i, sample] of probes) {
        const id = ids[i], entry = entries.get(id) ?? { id };
        entry.colorsB64 = await sample.read(renderer, camera, parts[i]);
        if (!index && parts[i].material.transparent && parts[i].material.depthWrite) entry.surfaceDepthWrite = true;
        if (!index) entry.restColorsB64 = rest.get(i) ?? entry.colorsB64;
        entries.set(id, entry);
      }
      finished = true;
      return [...entries.values()];
    } finally {
      renderer.setRenderTarget(previous);
      renderer.__t2aCaptureRenderer = capture;
      if (!finished || index === times.length - 1 - Number(looped)) {
        for (const sample of probes.values()) sample.dispose();
        probes.clear();
      }
    }
  };
}
