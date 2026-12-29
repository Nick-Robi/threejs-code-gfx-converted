import assert from "node:assert/strict";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";
import * as THREE from "three";

const { test, loaded: [
  { applyOptionalAoToOrm }, { finalizeBakePayload },
  { buildBakeSubmesh, finalizeBakeResult, probeCurrentGpuSummary, probeHostGpu },
  { createPatchedBakeMaterial }, { applyViewRimToMaterial, readViewRim, VIEW_RIM_VERTEX_MAIN },
  { runDisplacementReadback }, { toBase64 },
] } = await sandboxEnvironment(
  { __T2A_VENDOR__: { three: THREE, "three/webgpu": THREE, "three-mesh-bvh": await import("three-mesh-bvh") } },
  ["ao_bvh", "bake_webgl2", "bridge_helpers", "bake_webgl2_shaders", "view_rim_material", "displacement", "clock"],
);

test("lit AO metadata survives geometry AO and either transport", async () => {
  const rgba = new Float32Array([0.5, 0.5, 0.5, 1]);
  for (const hasAo of [false, true]) {
    const sourceMaterial = new THREE.MeshStandardMaterial({ aoMap: hasAo ? new THREE.Texture() : null });
    const mesh = new THREE.Mesh(new THREE.PlaneGeometry(), sourceMaterial);
    const options = { bakeAo: true, aoRayCount: 1 };
    const { orm, aoDurationMs } = applyOptionalAoToOrm([mesh], rgba, 1, 1, false, options);
    const result = finalizeBakePayload({
      sourceMaterial, resolution: 1, ssaaFactor: 1, options, orm, aoDurationMs,
      baseColor: rgba, normal: rgba, emissive: rgba, coverage: rgba,
    });
    assert.equal(result.hasSourceAo, hasAo);
    const embedded = await finalizeBakeResult(result, {});
    const streamed = await finalizeBakeResult({ ...result, streamedChannels: true }, { uploadBase: "memory" });
    assert.deepEqual([embedded.hasSourceAo, streamed.hasSourceAo], [hasAo, hasAo]);
  }
});

test("normal and tangent conversion preserves inverse scaling and handedness", () => {
  const encode = values => toBase64(new Float32Array(values));
  const { geo } = buildBakeSubmesh(THREE, {
    bakeUvsB64: encode([0, 0]), bakeLocalPositionsB64: encode([0, 1, 2]), indicesB64: "",
    normalsB64: encode([1, 1, 0]), tangentsB64: encode([1, -1, 0, -1]),
  }, new THREE.MeshStandardMaterial(), new THREE.Matrix4().makeScale(2, 1, 1));
  assert.ok(Math.abs(geo.attributes.normal.getX(0) - 2 / Math.sqrt(5)) < 1e-6);
  assert.ok(Math.abs(geo.attributes.aBakeTangent.getX(0) - 1 / Math.sqrt(5)) < 1e-6);
  assert.equal(geo.attributes.aBakeTangent.getW(0), -1);
});

test("active GPU and host adapter limits are independent of unrelated software WebGL", async () => {
  const limits = { maxTextureDimension2D: 8192, maxColorAttachments: 4 };
  const info = { vendor: "vendor", description: "native adapter", isFallbackAdapter: false };
  const device = { limits, adapterInfo: info, destroy() {} };
  const adapter = { limits, info, requestDevice: async () => device };
  const gl = {
    MAX_TEXTURE_SIZE: 1, MAX_DRAW_BUFFERS: 2, RENDERER: 3,
    getExtension: () => null,
    getParameter: key => [null, 16384, 8, "SwiftShader"][key],
  };
  globalThis.document = { createElement: () => ({ getContext: () => gl }) };
  Object.defineProperty(navigator, "gpu", { configurable: true, value: { requestAdapter: async () => adapter } });
  const live = probeCurrentGpuSummary({ renderer: { isWebGPURenderer: true, backend: { device } } }, true);
  for (const summary of [live, await probeHostGpu()]) {
    assert.equal(summary.backend, "webgpu");
    assert.equal(summary.maxTextureDimension2D, 8192);
    assert.equal(summary.maxColorAttachments, 4);
    assert.equal(summary.isSoftwareFallback, false);
    assert.equal(summary.rendererString, info.description);
  }
  adapter.requestDevice = async () => { throw new Error("unavailable"); };
  const fallback = await probeHostGpu();
  assert.equal(fallback.backend, "webgl2");
  assert.equal(fallback.rendererString, "SwiftShader");
  assert.equal(fallback.maxTextureDimension2D, 16384);
  assert.equal(fallback.isSoftwareFallback, true);
});

test("shader injection targets main despite comments, nested blocks and trailing helpers", () => {
  const helper = "void tail() { return; }";
  const src = "/* void main() {} */ void main (void) { if (true) { gl_Position = vec4(0.); } // }\n}\n" + helper;
  const shader = new THREE.ShaderMaterial({ vertexShader: src, fragmentShader: "void main() { gl_FragColor = vec4(cameraPosition,1.); }" });
  const patch = () => createPatchedBakeMaterial(shader, "custom-shader", false, { value: 0 });
  const patched = patch();
  assert.ok(patched.vertexShader.endsWith(helper));
  assert.match(patched.vertexShader, /gl_Position = vec4\(aBakeUv/);
  for (const source of [patched.vertexShader, patched.fragmentShader]) assert.match(source, /varying vec3 vT2aBakeWorldPos;/);
  shader.vertexShader = "void main() { if (true) return; gl_Position = vec4(1.); }";
  assert.throws(patch, /return/);
  const builtin = createPatchedBakeMaterial(new THREE.MeshBasicMaterial(), "unlit-builtin", false, { value: 0 });
  const program = { uniforms: {}, vertexShader: src, fragmentShader: "void main(){ }\n" + helper };
  builtin.onBeforeCompile(program);
  assert.ok(program.fragmentShader.endsWith(helper));
  assert.match(program.fragmentShader, /t2aBaseOut/);
});

test("view rim rejects malformed components and nonpositive strength before injection", () => {
  const mat = new THREE.MeshBasicMaterial();
  const valid = { model: "fresnel-additive", color: [1, 0, 0], strength: 1, power: 1 };
  for (const bad of [{ color: ["1", 0, 0] }, { color: [0, NaN, 0] }, { color: Array(3) }, { strength: 0 }, { strength: -1 }]) {
    mat.userData.three2assetViewRim = { ...valid, ...bad };
    assert.equal(readViewRim(mat), null);
    assert.equal(applyViewRimToMaterial(mat), false);
  }
  mat.userData.three2assetViewRim = valid;
  assert.ok(applyViewRimToMaterial(mat));
});

test("view rim transforms instanced normals by inverse transpose", () => {
  assert.match(VIEW_RIM_VERTEX_MAIN, /transpose\(inverse\(mat3\(instanceMatrix\)\)\)/);
  const scale = new THREE.Matrix4().makeScale(2, 1, 1);
  const n = new THREE.Vector3(1, 1, 0).applyNormalMatrix(new THREE.Matrix3().getNormalMatrix(scale));
  assert.ok(Math.abs(n.dot(new THREE.Vector3(1, 0, 0)) - 1 / Math.sqrt(5)) < 1e-6);
});

function displaced(u = 0) {
  const geometry = new THREE.PlaneGeometry();
  const map = new THREE.DataTexture(new Uint8Array([0, 255]), 2, 1, THREE.RedFormat);
  const material = new THREE.MeshStandardMaterial({ displacementMap: map });
  const uv = geometry.attributes.uv;
  for (let i = 0; i < uv.count; i++) uv.setXY(i, u, 0);
  geometry.setAttribute("uv1", new THREE.Float32BufferAttribute(Array(4).fill([1, 0]).flat(), 2));
  return { geometry, material };
}

test("displacement honors selected UV, nearest and linear texel centers, and additive bias", async () => {
  for (const [u, channel, linear, scale, bias, expected] of [
    [1, 0, false, 1, 0, 1], [0.25, 0, false, 1, 0, 0], [0, 1, false, 1, 0, 1],
    [0.375, 0, true, 1, 0, 0.25], [0, 0, false, 0, 0.25, 0.25],
  ]) {
    const part = displaced(u);
    part.material.displacementMap.channel = channel;
    if (linear) part.material.displacementMap.magFilter = THREE.LinearFilter;
    part.material.displacementScale = scale;
    part.material.displacementBias = bias;
    const stats = await runDisplacementReadback({}, [part], 40);
    assert.equal(part.geometry.attributes.position.getZ(0), expected);
    assert.deepEqual(stats.sourceFeatures, ["displacementMap"]);
  }
});

test("unreadable displacement requests renderer readback or reports an error", async () => {
  const part = displaced();
  part.material.displacementMap = new THREE.Texture({ width: 1, height: 1 });
  await assert.rejects(runDisplacementReadback({}, [part], 40), /displacement/i);
  const renderer = {
    readRenderTargetPixels() {}, getRenderTarget() { throw new Error("readback requested"); },
  };
  await assert.rejects(runDisplacementReadback({ renderer }, [part], 40), /readback requested/);
});
