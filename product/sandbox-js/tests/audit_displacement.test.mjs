import assert from "node:assert/strict";
import * as THREE from "three";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";

let webgpu = true;
class PixelRenderer {
  backend = { isWebGPUBackend: webgpu };
  setPixelRatio() {}
  setSize() {}
  init() {}
  getRenderTarget() { return null; }
  setRenderTarget(rt) { this.target = rt; }
  getClearColor() {}
  getClearAlpha() { return 1; }
  setClearColor() {}
  getScissorTest() { return false; }
  setScissorTest() {}
  clear() {}
  render() {}
  renderAsync() {}
  readRenderTargetPixels(rt, x, y, w, h, pixels) {
    assert.equal(rt, this.target);
    assert.deepEqual([x, y, w, h], [0, 0, 2, 2]);
    for (let i = 0; i < 4; ++i) pixels.set([i % 2 - 0.5, 0.5 - Math.floor(i / 2), 1, 1], i * 4);
  }
  readRenderTargetPixelsAsync(...args) {
    const pixels = new Float32Array(16);
    this.readRenderTargetPixels(...args, pixels);
    return pixels;
  }
  dispose() { assert.equal(this.target, null); }
}

const { test, loaded: [{ runDisplacementReadback }] } = await sandboxEnvironment({
  document: { createElement: () => ({}) },
  __T2A_VENDOR__: {
    three: THREE,
    "three/webgpu": { ...THREE, PointsNodeMaterial: THREE.PointsMaterial, WebGPURenderer: PixelRenderer },
    "three/tsl": { attribute: () => ({}), varying: x => x, vec3: x => x, vec4: (...v) => v, float: x => x },
  },
}, ["displacement"]);

function part(path) {
  const material = new THREE.MeshStandardMaterial();
  if (path === "node") {
    material.isNodeMaterial = true;
    material.positionNode = {};
  } else {
    material.displacementMap = path === "cpu"
      ? new THREE.DataTexture(new Uint8Array([255]), 1, 1, THREE.RedFormat)
      : new THREE.Texture();
  }
  return { geometry: new THREE.PlaneGeometry(), material };
}

async function stats(paths) {
  const parts = paths.map(part);
  const harness = paths.includes("gl") ? { renderer: new PixelRenderer() } : {};
  const result = await runDisplacementReadback(harness, parts, 45);
  assert.equal(result.displacedVertexCount, parts.length * 4);
  assert.equal(result.displacedMeshCount, parts.length);
  for (const item of parts) assert.equal(item.geometry.attributes.position.getZ(0), 1);
  return result;
}

test("CPU displacement needs no renderer and an idle scene reports none", async () => {
  assert.equal((await stats([])).method, "none");
  assert.equal((await stats(["cpu"])).method, "cpu-displacement-map");
});

test("position nodes report the actual pixel readback backend", async () => {
  for (const gpu of [false, true]) {
    webgpu = gpu;
    assert.equal((await stats(["node"])).method, gpu ? "webgpu-render-target" : "webgl2-vertex-id-rt");
  }
});

test("WebGL fallback stays distinct from homogeneous and mixed CPU work", async () => {
  assert.equal((await stats(["gl"])).method, "webgl2-vertex-id-rt");
  assert.equal((await stats(["cpu", "cpu"])).method, "cpu-displacement-map");
  for (const paths of [["gl", "cpu"], ["cpu", "gl"], ["node", "cpu"]]) {
    assert.equal((await stats(paths)).method, "mixed");
  }
});
