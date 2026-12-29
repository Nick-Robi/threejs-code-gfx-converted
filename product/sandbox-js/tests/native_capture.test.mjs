import assert from "node:assert/strict";
import * as W from "three/webgpu";
import { test as run } from "node:test";

const env = {
  window: { setTimeout }, HTMLCanvasElement: class {},
  __T2A_VENDOR__: { three: W, "three/webgpu": W },
  GPUTextureUsage: { COPY_SRC: 1 }, GPUBufferUsage: { COPY_DST: 1, MAP_READ: 2 }, GPUMapMode: { READ: 1 },
};
let captureNative, nativeBlob, nativeClose, readRgba, textureBinding;

function test(name, fn) {
  run(name, async t => {
    const original = new Map(Object.keys(env).map(k => [k, Object.getOwnPropertyDescriptor(globalThis, k)]));
    t.after(() => {
      for (const [k, descriptor] of original) {
        if (descriptor) Object.defineProperty(globalThis, k, descriptor);
        else delete globalThis[k];
      }
    });
    Object.assign(globalThis, env);
    ({ captureNative, nativeBlob, nativeClose } = await import("../src/native_capture.mjs"));
    ({ readRgba, textureBinding } = await import("../src/native_capture_textures.mjs"));
    await fn(t);
  });
}

function bytes({ id, bytes: length }) {
  return Uint8Array.from(Buffer.from(nativeBlob(id, 0, length), "base64"));
}

function device(pixels) {
  const staging = new Uint8Array(256);
  const state = {
    limits: { maxBufferSize: staging.byteLength }, queue: { submit() {} }, destroyed: 0,
    createBuffer({ size }) {
      assert.equal(size, staging.byteLength);
      return { mapAsync() {}, unmap() {}, getMappedRange: () => staging.buffer, destroy() { state.destroyed++; } };
    },
    createCommandEncoder() {
      return {
        finish() {},
        copyTextureToBuffer({ origin }, { bytesPerRow }, [width, rows]) {
          assert.equal(bytesPerRow, 256);
          assert.equal(rows, 1);
          const start = origin[1] * width * 4;
          staging.fill(255);
          staging.set(pixels.subarray(start, start + width * 4));
        },
      };
    },
  };
  return state;
}

function fixture(t) {
  t.after(nativeClose);
  const geometry = new W.PlaneGeometry();
  const packed = new W.InterleavedBuffer(new Uint8Array([5, 0, 255, 8, 255, 0, 11, 255, 255, 13, 0, 0]), 3);
  geometry.setAttribute("uv", new W.InterleavedBufferAttribute(packed, 2, 1, true));
  const material = new W.MeshBasicNodeMaterial({ transparent: true, side: W.DoubleSide });
  const mesh = new W.Mesh(geometry, material);
  mesh.scale.x = -1;
  const uniforms = new Float32Array(8);
  const bindings = [{
    name: "object", isUniformBuffer: true, visibility: 7, buffer: uniforms,
    uniforms: [{ name: "branch", offset: 4, itemSize: 1 }],
  }];
  const previous = {};
  let target = previous;
  const backend = Object.create({ draw() { uniforms[4]++; } });
  backend.isWebGPUBackend = true;
  const renderer = {
    backend, getDrawingBufferSize: v => v.set(19, 29), getActiveCubeFace: () => 2, getActiveMipmapLevel: () => 3,
    getRenderTarget: () => target,
    setRenderTarget(next, face, mip) {
      if (next === previous) assert.deepEqual([face, mip], [2, 3]);
      else assert.deepEqual([next.width, next.height, next.texture.type], [19, 29, W.HalfFloatType]);
      target = next;
    },
    render(scene, camera) {
      scene.updateMatrixWorld();
      for (const object of scene.children) {
        const { geometry, material } = object;
        const pass = {
          context: { renderTarget: target }, camera, object, geometry, material,
          getDrawParameters: () => ({ instanceCount: 1, firstVertex: 3, vertexCount: object.isBatchedMesh ? 0 : 3 }),
          getIndex: () => geometry.index, getAttributes: () => [geometry.attributes.position, geometry.attributes.uv],
          getNodeBuilderState: () => ({
            nodeAttributes: [{ name: "position", type: "vec3" }, { name: "uv", type: "vec2" }],
            vertexShader: "vertex", fragmentShader: "fragment",
          }),
          getBindings: () => [{ bindings }],
        };
        for (const side of [W.BackSide, W.FrontSide]) {
          material.side = side;
          backend.draw(pass);
        }
        material.side = W.DoubleSide;
      }
    },
  };
  const h = { renderer, scene: new W.Scene().add(mesh), camera: new W.PerspectiveCamera() };
  function restored() {
    assert.equal(renderer.getRenderTarget(), previous);
    assert.equal(material.side, W.DoubleSide);
    assert.equal(Object.hasOwn(backend, "draw"), false);
    assert.equal(Object.hasOwn(renderer, "__t2aCaptureRenderer"), false);
  }
  return { h, mesh, geometry, material, backend, bindings, restored };
}

test("native pass captures exact draw ranges, packed attributes, binding bytes and mirrored face order", async t => {
  const { h, geometry, restored } = fixture(t);
  const { draws: [back, front] } = await captureNative(h, 0);
  restored();
  assert.deepEqual([back.vs, back.fs], ["vertex", "fragment"]);
  assert.equal(back.component, front.component);
  assert.notEqual(back.id, front.id);
  assert.deepEqual([back.frontFace, front.frontFace], ["ccw", "cw"]);
  assert.deepEqual([...new Uint32Array(bytes(back.indices).buffer)], [...geometry.index.array.slice(3)]);
  assert.deepEqual([...new Float32Array(bytes(front.attributes[1].data).buffer)], [0, 1, 1, 0, 1, 1, 0, 0]);
  assert.equal(back.attributes[1].data.id, front.attributes[1].data.id);
  assert.deepEqual(back.bindings[0].fields, [{ name: "branch", offset: 16, size: 4 }]);
  assert.equal(back.bindings[0].visibility, 3);
  assert.equal(new Float32Array(bytes(back.bindings[0].data).buffer)[4], 0);
  assert.equal(new Float32Array(bytes(front.bindings[0].data).buffer)[4], 1);
  assert.throws(() => nativeBlob(0, -1, 2), /range/);
  assert.throws(() => nativeBlob(0, 0, 19), /range/);
  nativeClose();
  assert.throws(() => bytes(back.indices), /range/);
});

test("stable object and pass identities survive draw sorting and loop sampling", async t => {
  const { h, mesh } = fixture(t);
  const twin = mesh.clone();
  h.scene.add(twin);
  h.motionInfo = { times: [0, 0.5, 1], looped: true };
  h.userUpdateFn = (time, dt) => mesh.position.set(time, dt, 0);
  const first = await captureNative(h, 0);
  await assert.rejects(captureNative(h, 2), /consecutive/);
  h.scene.children.reverse();
  const middle = await captureNative(h, 1);
  const end = await captureNative(h, 2);
  assert.equal(new Set(first.draws.map(x => x.component)).size, 2);
  assert.deepEqual(first.draws.map(x => x.id), middle.draws.map(x => x.id));
  assert.deepEqual(first.order, [0, 1, 2, 3]);
  assert.deepEqual(middle.order, [2, 3, 0, 1]);
  assert.deepEqual(middle.draws[0].world.slice(12, 15), [0.5, 0.5, 0]);
  assert.equal(end.time, 1);
  assert.deepEqual(end.draws[0].world, first.draws[0].world);
});

test("capture refuses unsupported or changing scene state and restores the renderer and pose", async t => {
  const { h, material, geometry, mesh, restored } = fixture(t);
  material.blending = W.AdditiveBlending;
  await assert.rejects(captureNative(h, 0), /blend/);
  restored();
  material.blending = W.NormalBlending;
  mesh.isBatchedMesh = true;
  await assert.rejects(captureNative(h, 0), /triangle meshes/);
  delete mesh.isBatchedMesh;
  geometry.index.setX(3, 99);
  await assert.rejects(captureNative(h, 0), /index/);
  geometry.index.setX(3, 2);
  h.motionInfo = { times: [0, 1] };
  h.userUpdateFn = time => { mesh.position.x = time; };
  await captureNative(h, 0);
  h.scene.add(mesh.clone());
  await assert.rejects(captureNative(h, 1), /draw set changed/);
  restored();
  assert.equal(mesh.position.x, 0);
  assert.throws(() => nativeBlob(0, 0, 1), /range/);
});

test("sampled textures inherit sampler flags but bind distinct resources to the same GPU bytes", async t => {
  const { h, bindings, backend } = fixture(t);
  const pixels = new Uint8Array([13, 31, 22, 0, 4, 1, 2, 255, 231, 65, 111, 72, 91, 132, 0, 255]);
  const texture = new W.Texture();
  texture.wrapS = W.RepeatWrapping;
  texture.wrapT = W.MirroredRepeatWrapping;
  texture.minFilter = W.NearestMipmapLinearFilter;
  const gpu = { dimension: "2d", width: 2, height: 2, depthOrArrayLayers: 1, sampleCount: 1, usage: 1, format: "rgba8unorm-srgb", mipLevelCount: 2 };
  backend.device = device(pixels);
  backend.get = () => ({ texture: gpu });
  const sampler = { name: "paint_sampler", isSampler: true, texture, visibility: 2 };
  bindings.push(sampler, { ...sampler, name: "paint", isSampledTexture: true });
  const { draws, textures } = await captureNative(h, 0);
  assert.deepEqual(draws[0].bindings.slice(1).map(b => [b.kind, b.texture]), [["sampler", 0], ["texture", 0]]);
  assert.equal(textures.length, 1);
  const [info] = textures;
  assert.deepEqual([info.srgb, info.min, info.mipmap, info.wrapS, info.wrapT], [true, "nearest", "linear", "repeat", "mirror-repeat"]);
  assert.deepEqual(bytes(info.data), pixels);
  assert.equal(backend.device.destroyed, 1);
  const seen = new Map();
  assert.equal(textureBinding(backend, seen, texture, true), 0);
  assert.equal(textureBinding(backend, seen, texture.clone(), true), 1);
  texture.needsUpdate = true;
  assert.throws(() => textureBinding(backend, seen, texture, false), /Animated/);
  await assert.rejects(readRgba(backend.device, { ...gpu, usage: 0 }), /readback/);
  gpu.format = "rg16float";
  const half = await captureNative(h, 0);
  assert.equal(half.textures[0].format, "rg16float");
  assert.deepEqual(bytes(half.textures[0].data), pixels);
  bindings[2].store = true;
  await assert.rejects(captureNative(h, 0), /resource/);
});

test("WebGL hooks and GLSL must never become WebGPU fallback materials", async t => {
  const { h, mesh, material } = fixture(t);
  for (const glsl of [new W.ShaderMaterial(), new W.RawShaderMaterial(), Object.assign(new W.MeshStandardMaterial(), { onBeforeCompile() {} })]) {
    mesh.material = glsl;
    await assert.rejects(captureNative(h, 0), /WebGL/);
  }
  mesh.material = material;
  assert.equal((await captureNative(h, 0)).draws.length, 2);
});
