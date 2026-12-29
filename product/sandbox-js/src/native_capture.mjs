import { THREE, THREE_WEBGPU as W } from "./vendor_refs.mjs";
import { readFloatAttr, toBase64 } from "./clock.mjs";
import { assertNoGpuErrors } from "./gpu_guard.mjs";
import { readRgba, textureBinding } from "./native_capture_textures.mjs";

let active = null;

function blob(frame, bytes) {
  const id = frame.blobs.push(new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength)) - 1;
  return { id, bytes: bytes.byteLength };
}

export function nativeBlob(id, offset, length) {
  const data = active?.frame?.blobs[id];
  if (!Number.isSafeInteger(id) || !data || !Number.isSafeInteger(offset) || !Number.isSafeInteger(length) ||
      offset < 0 || length < 1 || offset + length > data.byteLength) {
    throw new Error("Invalid native buffer range.");
  }
  const slice = data.subarray(offset, offset + length);
  return typeof slice.toBase64 === "function" ? slice.toBase64() : toBase64(slice);
}

export function nativeClose() {
  const previous = active;
  active = null;
  if (!previous) return;
  previous.target.dispose();
  if (previous.restore) previous.restore();
}

function bindings(state, frame, object) {
  const result = [];
  for (const [group, set] of object.getBindings().entries()) {
    for (const [binding, b] of set.bindings.entries()) {
      const entry = { group, binding, name: b.name, visibility: b.visibility & 3 };
      if (b.isUniformBuffer && b.uniforms) {
        const fields = b.uniforms.map(u => ({ name: u.name, offset: u.offset * 4, size: u.itemSize * 4 }));
        const src = b.buffer;
        const data = blob(frame, new Uint8Array(src.buffer, src.byteOffset, src.byteLength).slice());
        result.push({ ...entry, kind: "uniform", fields, data });
      } else if ((b.isSampledTexture || b.isSampler) && !b.store) {
        const texture = textureBinding(state.backend, state.textures, b.texture, !state.next);
        result.push({ ...entry, kind: b.isSampledTexture ? "texture" : "sampler", texture });
      } else {
        throw new Error(`Unsupported native resource ${b.name}.`);
      }
    }
  }
  return result;
}

function attributes(frame, ro, program, vertexCount) {
  const attrs = ro.getAttributes();
  if (program.nodeAttributes.length !== attrs.length) throw new Error("Missing native vertex attributes.");
  return program.nodeAttributes.map(({ name, type }, location) => {
    const attr = attrs[location], width = attr.itemSize;
    if (attr.count !== vertexCount || ![1, 2, 3, 4].includes(width) || type !== (width === 1 ? "float" : "vec" + width) ||
        attr.isInstancedBufferAttribute || attr.isFloat16BufferAttribute) {
      throw new Error(`Unsupported native vertex attribute ${name}: ${type}.`);
    }
    if (!frame.attributes.has(attr)) {
      const data = readFloatAttr(attr);
      if (!data.every(Number.isFinite)) throw new Error(`Nonfinite native vertex attribute ${name}.`);
      frame.attributes.set(attr, blob(frame, data));
    }
    return { name, location, width, data: frame.attributes.get(attr) };
  });
}

function triangles(frame, ro, params, vertexCount) {
  const { vertexCount: count, firstVertex: first } = params;
  if (!Number.isSafeInteger(count) || count % 3 || count <= 0 || !Number.isSafeInteger(first) || first < 0) {
    throw new Error("Native capture requires complete triangle lists.");
  }
  const index = ro.getIndex();
  if (first + count > (index?.count ?? vertexCount)) throw new Error("Native draw range exceeds source geometry.");
  const output = new Uint32Array(count);
  for (let i = 0; i < count; i++) {
    const v = index ? index.getX(first + i) : first + i;
    if (!Number.isInteger(v) || v < 0 || v >= vertexCount) throw new Error("Invalid native triangle index.");
    output[i] = v;
  }
  return blob(frame, output);
}

function identity(state, table, key, prefix) {
  if (!table.has(key)) {
    if (state.next) throw new Error("Native draw set changed during animation.");
    table.set(key, prefix + String(table.size).padStart(3, "0"));
  }
  return table.get(key);
}

function captureDraw(state, frame, ro) {
  const { object, material, geometry } = ro;
  const params = ro.getDrawParameters();
  if (!params) return;
  if (!object.isMesh || object.isBatchedMesh || object.isInstancedMesh || object.isSkinnedMesh || params.instanceCount !== 1 ||
      material.wireframe || geometry.indirect || geometry.isInstancedBufferGeometry) {
    throw new Error("Native capture requires non-instanced triangle meshes.");
  }
  if (!params.vertexCount) return;
  const hook = material.onBeforeCompile;
  if (material.isShaderMaterial || material.isRawShaderMaterial ||
      (hook && hook !== W.Material.prototype.onBeforeCompile && hook !== THREE.Material.prototype.onBeforeCompile)) {
    throw new Error("Custom WebGL GLSL requires the standard convert baker. Use a Three.js node material for native compilation.");
  }
  if (![W.NormalBlending, W.NoBlending].includes(material.blending) || material.premultipliedAlpha || material.stencilWrite ||
      material.polygonOffset || !material.colorWrite || material.depthFunc !== W.LessEqualDepth) {
    throw new Error("Unsupported native blend, stencil, or depth state.");
  }
  const program = ro.getNodeBuilderState();
  const component = identity(state, state.components, object, "m");
  const vertexCount = geometry.attributes.position.count;
  const key = [component, material.uuid, material.side, params.firstVertex, params.vertexCount].join("/");
  const id = identity(state, state.passes, key, "d");
  if (frame.draws.has(id)) throw new Error("Ambiguous duplicate native draw.");
  const mirrored = object.matrixWorld.determinant() < 0;
  frame.draws.set(id, {
    id, component, name: object.name || material.name || component, vs: program.vertexShader, fs: program.fragmentShader,
    vertexCount, indices: triangles(frame, ro, params, vertexCount),
    attributes: attributes(frame, ro, program, vertexCount), bindings: bindings(state, frame, ro),
    transparent: material.transparent && material.blending === W.NormalBlending,
    depthWrite: material.depthWrite, depthTest: material.depthTest,
    cull: material.side === W.DoubleSide ? "none" : "back",
    frontFace: mirrored !== (material.side === W.BackSide) ? "cw" : "ccw",
    world: object.matrixWorld.toArray(),
  });
}

function renderDraws(state, frame, harness) {
  const { renderer, camera, scene } = harness;
  const { backend, target } = state;
  const original = backend.draw, previous = renderer.getRenderTarget(), capture = renderer.__t2aCaptureRenderer;
  const ownDraw = Object.hasOwn(backend, "draw"), ownCapture = Object.hasOwn(renderer, "__t2aCaptureRenderer");
  const cube = renderer.getActiveCubeFace(), mip = renderer.getActiveMipmapLevel();
  let failure;
  try {
    backend.draw = function (ro, ...args) {
      if (!failure && ro.context.renderTarget === target && ro.camera === camera) {
        // WHY(invariant): Three.js restores `material.side` after both transparent passes return.
        try { captureDraw(state, frame, ro); } catch (err) { failure = err; }
      }
      return original.call(this, ro, ...args);
    };
    renderer.__t2aCaptureRenderer = true;
    renderer.setRenderTarget(target);
    renderer.render(scene, camera);
    if (failure) throw failure;
  } finally {
    if (ownDraw) backend.draw = original;
    else delete backend.draw;
    if (ownCapture) renderer.__t2aCaptureRenderer = capture;
    else delete renderer.__t2aCaptureRenderer;
    renderer.setRenderTarget(previous, cube, mip);
  }
}

export async function captureNative(harness, index) {
  const { renderer, scene, camera, motionInfo } = harness;
  if (!renderer?.backend?.isWebGPUBackend || !scene || !camera) throw new Error("Native capture requires a WebGPU renderer, camera and scene.");
  const times = motionInfo?.times ?? [0];
  if (index === 0) {
    nativeClose();
    const size = renderer.getDrawingBufferSize(new W.Vector2());
    const target = new W.RenderTarget(size.x, size.y, { type: W.HalfFloatType });
    active = { target, backend: renderer.backend, next: 0, passes: new Map(), components: new Map(), textures: new Map() };
  }
  const state = active;
  if (!state || state.backend !== renderer.backend || index !== state.next || index >= times.length) {
    throw new Error("Native capture requires consecutive frame indices.");
  }
  const frame = { blobs: [], attributes: new Map(), draws: new Map() };
  state.frame = null;
  try {
    const time = times[index];
    if (motionInfo) {
      const t = index === times.length - 1 && motionInfo.looped ? 0 : time;
      const frozen = harness === globalThis.__T2A_HARNESS__ ? performance.now() / 1000 : 0;
      const result = harness.userUpdateFn(t, t === 0 ? 0 : t - times[index - 1]);
      if (typeof result?.then === "function") throw new Error("Native capture requires synchronous absolute-time updates.");
      state.restore = t === frozen ? null : () => {
        harness.userUpdateFn(frozen, 0);
        scene.updateMatrixWorld(true);
        camera.updateMatrixWorld(true);
      };
    }
    renderDraws(state, frame, harness);
    if (!frame.draws.size || frame.draws.size !== state.passes.size) throw new Error("Empty or incomplete native draw list.");
    const textures = [];
    if (!index) {
      for (const [texture, { info }] of state.textures) {
        const bytes = await readRgba(state.backend.device, state.backend.get(texture).texture);
        textures.push({ ...info, data: blob(frame, bytes) });
      }
    }
    await assertNoGpuErrors(state.backend.device, "native material capture");
    const draws = Array.from(state.passes.values(), id => frame.draws.get(id));
    const indexById = new Map(draws.map((d, i) => [d.id, i]));
    const order = Array.from(frame.draws.keys(), id => indexById.get(id));
    state.next++;
    state.frame = frame;
    return { time, draws, textures, order };
  } catch (error) {
    nativeClose();
    throw error;
  }
}
