import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import * as THREE from "three";

globalThis.window = globalThis;
globalThis.HTMLCanvasElement = class {};
globalThis.__T2A_VENDOR__ = {
  three: THREE,
  "three/examples/jsm/loaders/GLTFLoader.js": {},
  "three/examples/jsm/environments/RoomEnvironment.js": {},
};
const { assertBinaryCoverage, createWebGlMaskTarget, encodeCoverageMaskToPng, renderWebGlCoverageMask } = await import("../src/capture_webgl_mask.mjs");
const { downsampleAlbedoSsaa2 } = await import("../src/capture_helpers.mjs");

function mockRenderer(fill) {
  const calls = [];
  return {
    calls,
    setRenderTarget: (rt) => calls.push(["target", rt]),
    render: () => calls.push(["render"]),
    readRenderTargetPixels: (rt, x, y, w, h, out) => { calls.push(["read", rt, w, h]); out.set(fill); },
  };
}

test("WebGL coverage masks render into a single-sample target and stay binary", () => {
  const rt = createWebGlMaskTarget(2, 1);
  assert.equal(rt.samples, 0);
  assert.equal(rt.texture.type, THREE.UnsignedByteType);
  const renderer = mockRenderer([255, 255, 255, 255, 0, 0, 0, 255]);
  const out = renderWebGlCoverageMask(renderer, {}, {}, rt, new Uint8Array(8), "alpha pass");
  assert.deepEqual([...out], [255, 255, 255, 255, 0, 0, 0, 255]);
  assert.deepEqual(renderer.calls.map((c) => c[0]), ["target", "render", "read", "target"]);
  assert.equal(renderer.calls[0][1], rt);
  assert.equal(renderer.calls[3][1], null);
});

test("a multisampled coverage target or a half-covered edge value is rejected, never thresholded", () => {
  const msaa = new THREE.WebGLRenderTarget(2, 1, { samples: 4 });
  assert.throws(() => renderWebGlCoverageMask(mockRenderer([255, 255, 255, 255, 0, 0, 0, 255]), {}, {}, msaa, new Uint8Array(8), "alpha pass"), /must not be multisampled/);
  for (const edge of [127, 128, 64, 191]) {
    assert.throws(() => assertBinaryCoverage(new Uint8Array([255, 255, 255, 255, edge, edge, edge, 255]), "alpha pass"), /not binary/);
  }
  const rt = createWebGlMaskTarget(2, 1);
  assert.throws(() => renderWebGlCoverageMask(mockRenderer([128, 128, 128, 255, 0, 0, 0, 255]), {}, {}, rt, new Uint8Array(8), "alpha pass"), /not binary/);
});

test("coverage mask PNG rows are flipped to top-down and written as opaque grey", () => {
  let written = null;
  const ctx = { createImageData: (w, h) => ({ data: new Uint8ClampedArray(w * h * 4) }), putImageData: (img) => { written = img.data; } };
  const canvas = { toDataURL: () => "data:image/png;base64," };
  encodeCoverageMaskToPng(canvas, ctx, new Uint8Array([255, 0, 0, 255, 0, 0, 0, 0]), 1, 2);
  assert.deepEqual([...written], [0, 0, 0, 255, 255, 255, 255, 255]);
});

test("8-bit albedo SSAA takes coverage from the binary mask, so a 127 vs 128 MSAA alpha cannot drop the edge sample", () => {
  const mask = new Uint8Array([255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
  const frame = (edgeAlpha) => new Uint8Array([
    200, 100, 50, 255, Math.round(200 * edgeAlpha / 255), Math.round(100 * edgeAlpha / 255), Math.round(50 * edgeAlpha / 255), edgeAlpha,
    0, 0, 0, 0, 90, 90, 90, 64,
  ]);
  const lo = downsampleAlbedoSsaa2(frame(127), 1, 1, { isFloat: false, flipY: false, useAlpha: true, coverageMask: mask });
  const hi = downsampleAlbedoSsaa2(frame(128), 1, 1, { isFloat: false, flipY: false, useAlpha: true, coverageMask: mask });
  for (const out of [lo, hi]) {
    for (let c = 0; c < 3; c += 1) assert.ok(Math.abs(out[c] - [200, 100, 50][c]) <= 1, `channel ${c} = ${out[c]}`);
  }
  assert.throws(() => downsampleAlbedoSsaa2(frame(128), 1, 1, { isFloat: false, flipY: false, useAlpha: true }), /binary coverage mask/);
});

test("the WebGL2 capture routes the alpha pass and albedo SSAA coverage through the single-sample mask target", () => {
  const src = fs.readFileSync(new URL("../src/capture.mjs", import.meta.url), "utf8");
  assert.match(src, /pass === "alpha"\) \{\s*dataUrl = encodeCoverageMaskToPng\(outCanvas, outCtx, renderWebGlCoverageMask\(renderer, scene, cam, maskRt,/);
  assert.match(src, /renderWebGlCoverageMask\(renderer, scene, cam, maskRt2, maskScratch2, "albedo SSAA"\)/);
  const helpers = fs.readFileSync(new URL("../src/capture_helpers.mjs", import.meta.url), "utf8");
  assert.doesNotMatch(helpers, /sa >= 128/);
});
