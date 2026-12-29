import assert from "node:assert/strict";
import * as THREE from "three";
import { WebGLMorphtargets } from "three/src/renderers/webgl/WebGLMorphtargets.js";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";

const { test, loaded: [{ installHarness }, { renderSceneViews }] } = await sandboxEnvironment({
  __T2A_VENDOR__: { three: THREE, "three/webgpu": THREE },
  window: Object.assign(new EventTarget(), { setTimeout }),
  MutationObserver: class { observe() {} },
  performance: { now: () => 0 },
}, ["harness", "capture", "bridge"]);

function install() {
  const random = Math.random, now = Date.now;
  try { return installHarness({ quietWindowMs: 0 }); }
  finally { Math.random = random; Date.now = now; }
}

function triples(values, count = 4) {
  return new THREE.Float32BufferAttribute(Array(count).fill(values).flat(), 3);
}

function meshWithChannels(channel = "normal", relative = false) {
  const geo = new THREE.PlaneGeometry();
  geo.morphTargetsRelative = relative;
  if (channel === "color") geo.setAttribute("color", triples([0, 0.5, 1]));
  geo.morphAttributes[channel] = [triples([1, 0, 0])];
  const mesh = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ vertexColors: true }));
  mesh.morphTargetInfluences[0] = 0.5;
  return mesh;
}

async function transfer(mesh) {
  globalThis.__T2A_HARNESS__ = { scene: new THREE.Scene().add(mesh), assetNodeIds: [mesh.uuid] };
  return (await globalThis.__T2A_RUST_BRIDGE__.extractRawScene()).parts;
}

function decode(data) {
  return new Float32Array(Uint8Array.from(Buffer.from(data, "base64")).buffer);
}

test("normal-only and color-only morphs transfer without changing base geometry", async () => {
  for (const relative of [true, false]) {
    const mesh = meshWithChannels("normal", relative);
    const [part] = await transfer(mesh);
    const expected = new THREE.Vector3(0.5, 0, relative ? 1 : 0.5).normalize();
    for (const data of [part.normalsB64, part.bakeLocalNormalsB64]) {
      assert.ok(new THREE.Vector3().fromArray(decode(data)).distanceTo(expected) < 1e-6);
    }
    assert.deepEqual(decode(part.positionsB64), mesh.geometry.attributes.position.array);
    assert.equal(mesh.geometry.attributes.normal.getX(0), 0);
    assert.equal(mesh.geometry.morphAttributes.position, undefined);
    const colored = meshWithChannels("color", relative);
    const [color] = await transfer(colored);
    assert.deepEqual([...decode(color.colorsB64).slice(0, 3)], relative ? [0.5, 0.5, 1] : [0.5, 0.25, 0.5]);
  }
});

test("normal-only weights remain independent between instances", async () => {
  const carrier = meshWithChannels();
  const inst = new THREE.InstancedMesh(carrier.geometry, carrier.material, 2);
  for (const index of [0, 1]) {
    carrier.morphTargetInfluences[0] = index;
    inst.setMorphAt(index, carrier);
  }
  assert.deepEqual((await transfer(inst)).map(p => decode(p.normalsB64)[0]), [0, 1]);
  assert.equal(carrier.geometry.attributes.normal.getX(0), 0);
});

test("partial normals are rebuilt before slicing, instancing and bake-local transfer", async () => {
  for (const mode of ["single", "grouped", "instance", "batched"]) {
    const geo = new THREE.PlaneGeometry();
    const partial = triples([1, 0, 0], 2);
    geo.setAttribute("normal", partial);
    const material = new THREE.MeshStandardMaterial();
    let mesh = mode === "instance" ? new THREE.InstancedMesh(geo, material, 1) : new THREE.Mesh(geo, material);
    if (mode === "batched") {
      mesh = new THREE.BatchedMesh(1, 4, 6, material);
      mesh.addInstance(mesh.addGeometry(new THREE.PlaneGeometry()));
      mesh.geometry.setAttribute("normal", partial);
    }
    if (mode === "grouped") {
      geo.addGroup(0, 3, 0);
      geo.addGroup(3, 3, 1);
      mesh.material = [material, material];
    }
    const parts = await transfer(mesh);
    assert.equal(parts.length, mode === "grouped" ? 2 : 1);
    for (const part of parts) {
      for (const data of [part.normalsB64, part.bakeLocalNormalsB64]) {
        const norms = decode(data);
        assert.equal(norms.length, part.vertexCount * 3);
        for (let i = 0; i < norms.length; i++) assert.equal(norms[i], i % 3 === 2 ? 1 : 0);
      }
    }
    assert.equal(mesh.geometry.attributes.normal, partial);
    assert.equal(partial.count, 2);
  }
  const geo = new THREE.PlaneGeometry().setAttribute("normal", triples([1, 0, 0]));
  assert.equal(decode((await transfer(new THREE.Mesh(geo)))[0].normalsB64)[0], 1);
});

test("attached renderer feeds a neutral position channel to the pinned WebGL packer", () => {
  const h = install();
  for (const channel of ["normal", "color"]) for (const relative of [true, false]) {
    const mesh = meshWithChannels(channel, relative), original = mesh.geometry;
    const uniforms = new Map();
    const program = { getUniforms: () => ({ setValue: (_, key, value) => uniforms.set(key, value) }) };
    const packer = WebGLMorphtargets(null, { maxTextureSize: 1024 }, {});
    const renderer = { render() {
      packer.update(mesh, mesh.geometry, program);
      const packed = uniforms.get("morphTargetsTexture").image.data;
      assert.equal(packed[0], relative ? 0 : original.attributes.position.getX(0));
      assert.equal(packed[channel === "normal" ? 4 : 8], 1);
      return "draw";
    } };
    h.attachWebGLRenderer(renderer);
    assert.equal(renderer.render(new THREE.Scene().add(mesh)), "draw");
    assert.equal(mesh.geometry, original);
    assert.equal(original.morphAttributes.position, undefined);
  }
});

test("WebGL prototype draws repair short streams and preserve complete shared geometry", () => {
  const h = install(), geo = new THREE.PlaneGeometry();
  const material = new THREE.MeshStandardMaterial();
  const a = new THREE.Mesh(geo, material), b = new THREE.Mesh(geo, material);
  const scene = new THREE.Scene().add(a, b);
  class Renderer {
    render() {
      assert.equal(a.geometry, b.geometry);
      assert.equal(a.geometry.attributes.normal.count, 4);
      return a.geometry;
    }
  }
  h.registerThree({ WebGLRenderer: Renderer });
  const renderer = new Renderer();
  assert.equal(renderer.render(scene), geo);
  geo.setAttribute("normal", triples([1, 0, 0], 2));
  assert.notEqual(renderer.render(scene), geo);
  assert.equal(a.geometry, geo);
  assert.equal(b.geometry, geo);
  assert.equal(geo.attributes.normal.count, 2);
});

test("WebGPU render and renderAsync keep the channel alive through draws and restore on failure", async () => {
  const h = install(), mesh = meshWithChannels(), original = mesh.geometry;
  const scene = new THREE.Scene().add(mesh);
  let disposed = 0;
  function inspect() {
    const target = mesh.geometry.morphAttributes.position?.[0];
    assert.equal(target?.count, 4);
    assert.equal(target.getX(0), original.attributes.position.getX(0));
    mesh.geometry.addEventListener("dispose", () => { disposed++; });
  }
  class Renderer {
    backend = { isWebGPUBackend: true };
    target = null;
    setRenderTarget(target) { this.target = target; }
    getRenderTarget() { return this.target; }
    render() { inspect(); return "rendered"; }
    async renderAsync() { await Promise.resolve(); inspect(); throw new Error("draw failed"); }
  }
  h.registerWebGpu({ WebGPURenderer: Renderer, RenderTarget: THREE.RenderTarget });
  const renderer = new Renderer();
  assert.equal(renderer.render(scene), "rendered");
  assert.equal(mesh.geometry, original);
  await assert.rejects(renderer.renderAsync(scene), /draw failed/);
  assert.equal(renderer.target, null);
  assert.equal(mesh.geometry, original);
  assert.equal(disposed, 2);
});

test("invalid target dimensions fail before the draw and restore other meshes", () => {
  const h = install(), valid = meshWithChannels(), invalid = meshWithChannels();
  const original = valid.geometry;
  invalid.geometry.morphAttributes.normal = [triples([1, 0, 0], 2)];
  const renderer = { render() { assert.fail("invalid geometry reached renderer"); } };
  h.attachWebGLRenderer(renderer);
  assert.throws(() => renderer.render(new THREE.Scene().add(valid, invalid)), /dimensions for normal/);
  assert.equal(valid.geometry, original);
});

test("factory and freeze draws honor custom renderer identity and restore their source", async () => {
  const mesh = meshWithChannels(), original = mesh.geometry, counts = [];
  const renderer = { render() {
    assert.equal(this, renderer);
    counts.push(mesh.geometry.morphAttributes.position?.[0].count);
  } };
  globalThis.document = { getElementById: () => ({ style: {} }) };
  window.synthetic = { scene: new THREE.Scene().add(mesh), camera: new THREE.PerspectiveCamera(), renderer };
  const random = Math.random, now = Date.now;
  const saved = { log: console.log, error: console.error, warn: console.warn };
  try {
    await globalThis.__T2A_RUST_BRIDGE__.mountUserCode("", {
      entryShape: "factory", moduleUrl: "data:text/javascript,export default window.synthetic", quietWindowMs: 0,
    });
    assert.deepEqual(counts, [4, 4]);
    assert.equal(mesh.geometry, original);
  } finally {
    Math.random = random;
    Date.now = now;
    Object.assign(console, saved);
    delete window.synthetic;
  }
});

test("direct capture restores source geometry when setup fails", async () => {
  const mesh = meshWithChannels("color", true), original = mesh.geometry;
  const renderer = { getClearColor() {
    assert.equal(mesh.geometry.morphAttributes.position?.[0].count, 4);
    throw new Error("capture interrupted");
  } };
  await assert.rejects(renderSceneViews(new THREE.Scene().add(mesh), renderer, false, {}), /capture interrupted/);
  assert.equal(mesh.geometry, original);
});
