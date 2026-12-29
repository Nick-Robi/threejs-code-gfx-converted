import assert from "node:assert/strict";
import test from "node:test";
import * as THREE from "three";
import Backend from "three/src/renderers/common/Backend.js";
import WebGPUAttributeUtils from "three/src/renderers/webgpu/utils/WebGPUAttributeUtils.js";
import { assertNoGpuErrors, guardGpuDevice } from "../src/gpu_guard.mjs";

globalThis.window = globalThis;
globalThis.HTMLCanvasElement = class {};
globalThis.__T2A_VENDOR__ = { three: THREE };
const { buildBakeSubmesh } = await import("../src/bridge_helpers.mjs");
const { toBase64 } = await import("../src/clock.mjs");

function bakeGeometry(custom, isNodeMaterial = true) {
  const floats = (...values) => toBase64(new Float32Array(values));
  const sub = {
    positionsB64: floats(0, 0, 0, 1, 0, 0, 0, 1, 0),
    normalsB64: floats(0, 0, 1, 0, 0, 1, 0, 0, 1),
    sourceUvsB64: floats(0, 0, 1, 0, 0, 1),
    colorsB64: floats(1, 0, 0, 0, 1, 0, 0, 0, 1),
    bakeUvsB64: floats(0, 0, 0.5, 0, 0, 0.5),
    tangentsB64: floats(1, 0, 0, -1, 0, 1, 0, 1, 1, 0, 0, -1),
    sourceVerticesB64: toBase64(new Uint32Array([1, 0, 1])),
    indicesB64: toBase64(new Uint32Array([0, 1, 2])),
  };
  return buildBakeSubmesh(THREE, sub, { isNodeMaterial }, null, new THREE.Matrix4(), custom).geo;
}

function layouts(geo) {
  const utils = new WebGPUAttributeUtils(new Backend());
  return utils.getVertexBufferLayout({ getAttributes: () => Object.values(geo.attributes) });
}

const ids = Array.from({ length: 4 }, (_, i) => ({
  name: `id${i}`, array: new Uint32Array([i, 16777217 + i]), itemSize: 1, normalized: false,
}));

test("bake UVs and tangents fit a source already using all eight vertex buffers", () => {
  const geo = bakeGeometry(ids);
  const buffers = layouts(geo);
  assert.ok(buffers.length <= 8, `WebGPU needs ${buffers.length} vertex buffers, limit 8`);
  assert.equal(buffers.flatMap((b) => b.attributes).length, 10);
  assert.equal(geo.getAttribute("aBakeUv").getX(1), 0.5);
  assert.equal(geo.getAttribute("uv").getX(1), 1);
  assert.equal(geo.getAttribute("aBakeTangent").getW(2), -1);
  assert.equal(geo.getAttribute("position").getY(2), 1);
  assert.deepEqual([...geo.getAttribute("id0").array], [16777217, 0, 16777217]);
});

test("packed floats follow source remaps without changing normalized integers or WebGL layout", () => {
  const attrs = [
    ...ids.slice(0, 2),
    { name: "phase", array: new Float32Array([1, 2, 3, 4]), itemSize: 2 },
    { name: "mask", array: new Uint8Array([0, 255, 255, 0]), itemSize: 2, normalized: true },
  ];
  const geo = bakeGeometry(attrs);
  assert.ok(layouts(geo).length <= 8);
  assert.equal(geo.getAttribute("phase").getY(2), 4);
  assert.equal(geo.getAttribute("phase").getX(1), 1);
  assert.equal(geo.getAttribute("mask").getY(1), 1);
  assert.ok(geo.getAttribute("mask").array instanceof Uint8Array);
  assert.equal(layouts(bakeGeometry(attrs, false)).length, 10);
  assert.equal(layouts(bakeGeometry(ids.slice(0, 2))).length, 8);
});

class TestDevice extends EventTarget {
  scopes = [];
  pushErrorScope(filter) {
    assert.equal(filter, "validation");
    this.scopes.push(null);
  }
  async popErrorScope() {
    assert.ok(this.scopes.length);
    return this.scopes.pop();
  }
  createRenderPipeline({ error, invalid }) {
    if (invalid) throw new TypeError("bad descriptor");
    if (error) this.scopes[this.scopes.length - 1] = error;
    return "render";
  }
  createComputePipeline(desc) { return this.createRenderPipeline(desc); }
  createRenderPipelineAsync({ result }) { return result; }
  createComputePipelineAsync({ result }) { return result; }
}

for (const kind of ["Render", "Compute"]) {
  test(`${kind} validation reaches both Three.js and the output guard once`, async () => {
    const device = new TestDevice(), error = new Error("bad layout");
    guardGpuDevice(device);
    const name = `create${kind}Pipeline`, guarded = device[name];
    guardGpuDevice(device);
    assert.equal(device[name], guarded);
    device.pushErrorScope("validation");
    assert.equal(device[name]({ error }), "render");
    assert.equal(await device.popErrorScope(), error);
    await assert.rejects(assertNoGpuErrors(device, "bake"), /WebGPU rejected bake: bad layout/);
    assert.throws(() => device[name]({ invalid: true }), /bad descriptor/);
    assert.equal(device.scopes.length, 0);
    device[name]({});
    await assertNoGpuErrors(device, "valid bake");
  });

  test(`async ${kind} failures survive renderer recovery and stay local to the device`, async () => {
    const device = new TestDevice(), other = new TestDevice();
    guardGpuDevice(device);
    guardGpuDevice(other);
    const name = `create${kind}PipelineAsync`;
    const result = Promise.reject(new Error("bad shader"));
    assert.equal(device[name]({ result }), result);
    await result.catch(() => null);
    await assertNoGpuErrors(other, "other");
    await assert.rejects(assertNoGpuErrors(device, "views"), /WebGPU rejected views: bad shader/);
    assert.equal(await device[name]({ result: Promise.resolve("valid") }), "valid");
    await assertNoGpuErrors(device, "valid views");
  });
}

test("uncaptured errors arriving while validation is pending fail the same output", async () => {
  const device = new TestDevice();
  guardGpuDevice(device);
  const { promise, resolve } = Promise.withResolvers();
  device.createRenderPipelineAsync({ result: promise });
  const check = assertNoGpuErrors(device, "views");
  device.dispatchEvent(Object.assign(new Event("uncapturederror"), { error: new Error("late error") }));
  resolve("ok");
  await assert.rejects(check, /WebGPU rejected views: late error/);
  await assertNoGpuErrors(device, "next views");
  guardGpuDevice(null);
  await assertNoGpuErrors(null, "WebGL");
});
