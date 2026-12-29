import assert from "node:assert/strict";
import * as THREE from "three/webgpu";
import * as T from "three/tsl";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";

const { test, loaded: [{ configureMotion, createMotionSampler }, { extractRawPartsFromScene }] } = await sandboxEnvironment({
  __T2A_VENDOR__: { three: THREE, "three/webgpu": THREE, "three/tsl": T },
}, ["motion_capture", "scene_extract"]);

function floats(value) {
  return Array.from(new Float32Array(Uint8Array.from(Buffer.from(value, "base64")).buffer));
}

function setup({ surface = true, frozen = 0.25, corrupt, unlit = true, change } = {}) {
  const geometry = new THREE.PlaneGeometry();
  geometry.setAttribute("shade", new THREE.Float32BufferAttribute([0, 0.125, 0.25, 0.375], 1));
  const source = unlit ? new THREE.MeshBasicNodeMaterial() : new THREE.MeshStandardMaterial();
  if (unlit) source.colorNode = T.vec3(T.attribute("shade", "float"), 0.125, 0.25);
  const scene = new THREE.Scene().add(new THREE.Mesh(geometry, source));
  const camera = new THREE.PerspectiveCamera();
  const previous = {};
  let target = previous, values, disposed = 0;
  const renderer = {
    backend: { isWebGPUBackend: true },
    getRenderTarget() { return target; },
    setRenderTarget(t) { target = t; },
    render(raster, view) {
      assert.equal(view, camera);
      assert.equal(this.__t2aCaptureRenderer, true);
      assert.equal(target.texture.type, THREE.FloatType);
      const [points] = raster.children;
      assert(points.isPoints);
      assert.equal(points.geometry.index, null);
      assert.equal(points.material.blending, THREE.NoBlending);
      assert(points.material.vertexNode && points.material.outputNode);
      values = points.geometry.attributes.shade.array;
      assert.notEqual(values, geometry.attributes.shade.array);
      target.addEventListener("dispose", onDispose);
      points.material.addEventListener("dispose", onDispose);
      points.geometry.addEventListener("dispose", onDispose);
    },
    async readRenderTargetPixelsAsync(rt, x, y, w, h) {
      const rgba = new Float32Array(w * h * 4);
      values.forEach((value, i) => rgba.set([value, 0.125, 0.25, 0.375], 4 * i));
      corrupt?.(rgba);
      return rgba;
    },
  };
  function onDispose() { disposed++; }
  function update(t) {
    geometry.attributes.shade.setX(0, t);
    if (t === 0.5) change?.(geometry, source);
  }
  const harness = { scene, renderer, camera, config: { freezeTimeSec: frozen } };
  configureMotion(harness, { scene, animation: { duration: 1, loop: true, keys: 2, surface }, update });
  update(frozen);
  const { parts } = extractRawPartsFromScene(scene, {});
  const sample = createMotionSampler(harness, parts, [{ id: "part" }], {}, { sourceFeatures: [] });
  function restored() {
    assert.equal(disposed, 3);
    assert.equal(target, previous);
    assert.equal(renderer.__t2aCaptureRenderer, undefined);
    assert.equal(geometry.index.count, 6);
  }
  return { sample, restored };
}

test("shader changes on static geometry preserve frozen colors, raw vertex order, and loop closure", async () => {
  const { sample, restored } = setup();
  const [first] = await sample(0);
  assert.equal(first.id, "part");
  assert.equal(first.positionsB64, undefined);
  assert.equal(floats(first.restColorsB64)[0], 0.25);
  assert.deepEqual(floats(first.colorsB64), [0, 0.125, 0.25, 0.125, 0.125, 0.25, 0.25, 0.125, 0.25, 0.375, 0.125, 0.25]);
  const [mid] = await sample(1);
  assert.equal(mid.restColorsB64, undefined);
  assert.equal(floats(mid.colorsB64)[0], 0.5);
  assert.deepEqual(await sample(2), [{ id: "part", colorsB64: first.colorsB64 }]);
  restored();
});

test("surface sampling fails closed and restores the renderer after bad readback", async () => {
  for (const [offset, value, error] of [[3, 0, /Missing surface sample/], [0, NaN, /Nonfinite/]]) {
    const { sample, restored } = setup({ corrupt: rgba => { rgba[offset] = value; } });
    await assert.rejects(sample(0), error);
    restored();
  }
});

test("surface sampling requires explicit opt-in and a supported shader", () => {
  assert.throws(() => setup({ surface: "true" }), /must be boolean/);
  assert.throws(() => setup({ unlit: false }), /MeshBasicNodeMaterial/);
  assert.deepEqual(setup({ surface: false }).sample(0), []);
});

test("cached probes reject shader replacements and stale attribute layouts", async () => {
  for (const change of [
    (g, m) => { m.colorNode = T.vec3(0.8); },
    g => g.deleteAttribute("shade"),
    g => { g.attributes.shade.normalized = true; },
  ]) {
    const { sample, restored } = setup({ change });
    await sample(0);
    await assert.rejects(sample(1), /shader/);
    restored();
  }
});
