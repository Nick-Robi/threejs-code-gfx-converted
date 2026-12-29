import assert from "node:assert/strict";
import * as THREE from "three";
import * as GPU from "three/webgpu";
import * as TSL from "three/tsl";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";

const { test, loaded: [
  { downsampleRgba, downsampleNormal, WebGlJfa },
  { readWgChannelDownsampled, readWgCoverageDownsampled, readWgRtStriped },
  { WebGpuBaker }, { WebGl2Baker }, { extractPrimitiveSpine }, { computeVertexClasses },
] } = await sandboxEnvironment(
  { __T2A_VENDOR__: { three: THREE, "three/webgpu": GPU, "three/tsl": TSL } },
  ["jfa_ao", "bake_webgpu_jfa", "bake_webgpu", "bake_webgl2", "skeleton_spines", "source_attributes"],
);

test("whole-frame copies, undersized images and masked channel reads preserve their bounds", async () => {
  const rgba = new Float32Array([0.5, 0.5, 1, 1]);
  assert.notEqual(downsampleRgba(rgba, 1, 1, 1), rgba);
  assert.deepEqual([...downsampleRgba(rgba, 1, 1, 2)], [0.125, 0.125, 0.25, 0.25]);
  assert.deepEqual(downsampleNormal(rgba, 1, 1, 2), rgba);
  const values = new Uint8Array([1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
  const renderer = {
    async readRenderTargetPixelsAsync(...args) {
      assert.deepEqual(args, ["target", 0, 0, 2, 2, 3]);
      return values;
    },
  };
  const args = [renderer, "target", 2, 2, 3];
  assert.deepEqual(await readWgRtStriped(...args), Float32Array.from(values));
  const { covMask, coverage } = await readWgCoverageDownsampled(...args, 2);
  assert.deepEqual([...covMask], [1, 0, 0, 0]);
  assert.deepEqual([...coverage], [1, 1, 1, 1]);
  assert.deepEqual(await readWgChannelDownsampled(...args, 2, covMask), coverage);
});

test("JFA restores renderer state after normal returns and interrupted draws", () => {
  const jfa = new WebGlJfa(2, 2);
  const r = {
    toneMapping: 7, autoClear: true, target: "initial",
    setRenderTarget(target) { this.target = target; },
    getRenderTarget() { return this.target; },
    readRenderTargetPixels(_rt, _x, _y, _w, _h, out) { out.fill(1); },
  };
  for (const method of ["computeSeedMap", "resolveAovToFloatArray", "readTextureToFloatArray"]) {
    for (const fail of [false, true]) {
      r.render = () => { if (fail) throw new Error("interrupted"); };
      if (fail) assert.throws(() => jfa[method](r, {}), /interrupted/);
      else assert.ok(jfa[method](r, {}));
      assert.deepEqual([r.toneMapping, r.autoClear, r.target], [7, true, "initial"]);
    }
  }
  jfa.dispose();
});

test("MRT and multipass bake reads preserve ordered attachments on either renderer", async () => {
  for (const forceMultipass of [false, true]) {
    for (const webgpu of [false, true]) {
      const targets = new Set(), reads = [], names = [];
      const renderer = {
        getContext: () => ({ getParameter: () => 5, getExtension: () => true }),
        getClearColor() {}, getClearAlpha() { return 1; }, setClearColor() {},
        getRenderTarget() { return null; }, setRenderTarget() {}, clear() {}, render() {}, async renderAsync() {},
        readRenderTargetPixels(rt, x, y, w, h, out) { out.fill(1); },
        async readRenderTargetPixelsAsync(rt, x, y, w, h, i) {
          if (w === 2) { targets.add(rt); reads.push(i); }
          return new Float32Array(w * h * 4).fill(1);
        },
      };
      const opts = { forceMultipass, resolution: 2, ssaaFactor: 1, skipJfa: true, onChannelReady: key => names.push(key) };
      const mesh = new THREE.Mesh(new THREE.PlaneGeometry());
      const result = webgpu
        ? await new WebGpuBaker({ renderer, isWebGpuBackend: true, maxColorAttachments: 5, maxColorAttachmentBytesPerSample: 80 })
          .bakeNodeMaterialMeshes([mesh], new GPU.MeshBasicNodeMaterial(), opts)
        : await new WebGl2Baker(renderer).bakeMaterialMeshes([mesh], new THREE.MeshStandardMaterial(), opts);
      assert.equal(result.usedMrt, !forceMultipass);
      assert.deepEqual(names, ["baseColor", "normal", "orm", "emissive", "coverage"]);
      if (webgpu) {
        assert.equal(targets.size, forceMultipass ? 5 : 1);
        assert.deepEqual(reads, forceMultipass ? [0, 0, 0, 0, 0] : [0, 1, 2, 3, 4]);
      }
    }
  }
});

test("axial primitives use translated geometry bounds and retain distinct radius profiles", () => {
  for (const [geo, profile] of [
    [new THREE.CylinderGeometry(1, 2, 4), [2, 1]],
    [new THREE.ConeGeometry(2, 4), [2, 0]],
    [new THREE.CapsuleGeometry(1, 2), [0, 1, 1, 1, 0]],
  ]) {
    geo.translate(3, 5, 7);
    const spine = extractPrimitiveSpine(geo, "node", "spine", new THREE.Matrix4(), { unitScale: 1, translationOffset: [0, 0, 0] });
    assert.deepEqual(spine.profileRadii, profile);
    assert.equal(spine.samples[0].position[1], geo.boundingBox.min.y);
    assert.equal(spine.samples.at(-1).position[1], geo.boundingBox.max.y);
  }
});

test("float custom attributes retain distinct bit patterns even if their element size is shadowed", () => {
  class Floats extends Float32Array { get BYTES_PER_ELEMENT() { return 1; } }
  const array = new Floats([0.1, 0.25, 0.5, -0]);
  assert.deepEqual([...computeVertexClasses([{ array, itemSize: 1 }], 4)], [0, 1, 2, 3]);
});
