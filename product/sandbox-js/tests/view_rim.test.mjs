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
const { VIEW_RIM_BASE_NV, VIEW_RIM_PROBES, viewProbeVector, accumulateProbeResidual, applyViewRimDiagnostics, fitViewRim, rimFalloff } = await import("../src/view_rim_fit.mjs");
const { applySourceToneMapping, applyViewRimToMaterial, applyViewRimToScene, patchViewRimShader, readViewRim } = await import("../src/view_rim_material.mjs");
const { createPatchedBakeMaterial } = await import("../src/bake_webgl2_shaders.mjs");
const { finalizeBakePayload } = await import("../src/bake_webgl2.mjs");

const TEXELS = 48;

function texelFrame(i) {
  const u = (i % 8) / 8, v = Math.floor(i / 8) / 6;
  const theta = u * Math.PI * 2, phi = 0.2 + v * 2.6;
  const n = new THREE.Vector3(Math.sin(phi) * Math.cos(theta), Math.cos(phi), Math.sin(phi) * Math.sin(theta));
  const t = new THREE.Vector3().crossVectors(Math.abs(n.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0), n).normalize();
  return { n, t, b: new THREE.Vector3().crossVectors(n, t), pos: n.clone().multiplyScalar(0.55), u, v };
}

function probeShader(shade) {
  const render = (nv, azimuth) => {
    const out = new Float32Array(TEXELS * 4);
    const sinT = Math.sqrt(Math.max(0, 1 - nv * nv));
    for (let i = 0; i < TEXELS; i += 1) {
      const f = texelFrame(i);
      const view = f.n.clone().multiplyScalar(nv)
        .addScaledVector(f.t, Math.cos(azimuth) * sinT).addScaledVector(f.b, Math.sin(azimuth) * sinT);
      out.set([...shade(f, view), 1], i * 4);
    }
    return out;
  };
  const coverage = new Float32Array(TEXELS * 4).fill(1), base = render(VIEW_RIM_BASE_NV, 0);
  return VIEW_RIM_PROBES.map((p) => ({ ...p, ...accumulateProbeResidual(base, render(p.nv, p.azimuth), coverage) }));
}

const body = (f) => [0.1 + 0.5 * f.u, 0.2 + 0.3 * f.v, 0.36 * Math.abs(Math.sin(f.pos.y * 14))];
const withRim = (rim, power, facing = (nv) => Math.max(nv, 0)) => (f, view) => {
  const fr = Math.pow(1 - facing(f.n.dot(view)), power);
  return body(f).map((c, k) => c + rim[k] * fr);
};

test("fixture-04 style rim (cyan, power 2.8, strength 1.35) is recovered from probes", () => {
  const rim = [0.0782, 0.8879, 1.0].map((c) => c * 1.35);
  const fit = fitViewRim(probeShader(withRim(rim, 2.8)));
  assert.equal(fit.kind, "rim");
  assert.ok(Math.abs(fit.power - 2.8) < 0.02, `power ${fit.power}`);
  fit.color.forEach((c, k) => assert.ok(Math.abs(c * fit.strength - rim[k]) < 0.005, `channel ${k}`));
  assert.equal(fit.backface, "clamp");
  assert.ok(fit.fitRmse < 1e-3);
});

test("a second shader with a different rim colour, power and strength is recovered too", () => {
  const rim = [0.9, 0.35, 0.05].map((c) => c * 0.6);
  const fit = fitViewRim(probeShader(withRim(rim, 5.5, Math.abs)));
  assert.equal(fit.kind, "rim");
  assert.ok(Math.abs(fit.power - 5.5) < 0.05, `power ${fit.power}`);
  assert.ok(Math.abs(fit.strength - 0.54) < 0.005, `strength ${fit.strength}`);
  fit.color.forEach((c, k) => assert.ok(Math.abs(c * fit.strength - rim[k]) < 0.005, `channel ${k}`));
  assert.equal(fit.backface, "abs");
  for (const nv of [1, 0.7, 0.3, 0, -0.4]) {
    assert.ok(Math.abs(rimFalloff(nv, fit.power, fit.backface) - Math.pow(1 - Math.abs(nv), 5.5)) < 0.01);
  }
});

test("a view-independent shader yields no rim data and leaves diagnostics untouched", () => {
  const fit = fitViewRim(probeShader((f) => body(f)));
  assert.deepEqual(fit, { kind: "none" });
  const diags = [{ code: "T2A_UNBAKEABLE_VIEW_DEPENDENT" }];
  assert.equal(applyViewRimDiagnostics(diags, fit, "ShaderMaterial"), diags);
  const payload = finalizeBakePayload({ sourceMaterial: new THREE.MeshStandardMaterial(), isUnlit: false, options: {}, viewRim: fit });
  assert.equal("viewDependentRim" in payload.extensions, false);
});

test("a specular highlight tied to a fixed light does not fit and yields the unbakeable warning", () => {
  const light = new THREE.Vector3(0.4, 0.8, 0.45).normalize();
  const fit = fitViewRim(probeShader((f, view) => {
    const half = light.clone().add(view).normalize();
    const spec = Math.pow(Math.max(f.n.dot(half), 0), 24) * 0.9;
    return body(f).map((c) => c + spec);
  }));
  assert.equal(fit.kind, "unfit");
  const diags = applyViewRimDiagnostics([{ code: "T2A_UNBAKEABLE_VIEW_DEPENDENT" }, { code: "T2A_CUSTOM_SHADER_UNLIT_BAKE" }], fit, "ShaderMaterial");
  assert.deepEqual(diags.map((d) => d.code), ["T2A_CUSTOM_SHADER_UNLIT_BAKE", "T2A_UNBAKEABLE_VIEW_DEPENDENT_UNFIT"]);
  assert.equal(diags[1].severity, "warning");
  assert.match(diags[1].message, /^Unbakeable view-dependent shading: /);
  const payload = finalizeBakePayload({ sourceMaterial: new THREE.ShaderMaterial(), isUnlit: true, options: {}, viewRim: fit });
  assert.equal("viewDependentRim" in payload.extensions, false);
  assert.ok(payload.diagnostics.some((d) => d.code === "T2A_UNBAKEABLE_VIEW_DEPENDENT_UNFIT"));
});

test("a rim whose strength varies across texels is not passed off as one material-wide rim", () => {
  const fit = fitViewRim(probeShader((f, view) => {
    const fr = Math.pow(1 - Math.max(f.n.dot(view), 0), 3) * (f.u < 0.5 ? 1 : 0.1);
    return body(f).map((c) => c + fr);
  }));
  assert.equal(fit.kind, "unfit");
});

test("a fitted rim reaches the bake payload and replaces the frozen-view warning with an info diagnostic", () => {
  const fit = Object.assign(fitViewRim(probeShader(withRim([0.2, 0.5, 0.9], 2))), { colorSpace: "srgb", toneMapped: false });
  const src = new THREE.ShaderMaterial({ fragmentShader: "void main(){ gl_FragColor = vec4(cameraPosition, 1.0); }" });
  const payload = finalizeBakePayload({ sourceMaterial: src, isUnlit: true, options: {}, viewRim: fit });
  assert.deepEqual(Object.keys(payload.extensions.viewDependentRim), ["color", "strength", "power", "colorSpace", "backface", "toneMapped", "fitRmse"]);
  assert.equal(payload.extensions.unlit, true);
  assert.equal(payload.diagnostics.some((d) => d.code === "T2A_UNBAKEABLE_VIEW_DEPENDENT"), false);
  assert.equal(payload.diagnostics.find((d) => d.code === "T2A_VIEW_DEPENDENT_RIM_FITTED").severity, "info");
});

test("the UV bake steers cameraPosition through the probe uniform and defaults to the normal", () => {
  const src = new THREE.ShaderMaterial({
    vertexShader: "varying vec3 vP; void main(){ vP = (modelMatrix * vec4(position, 1.0)).xyz; gl_Position = projectionMatrix * viewMatrix * vec4(vP, 1.0); }",
    fragmentShader: "varying vec3 vP; void main(){ gl_FragColor = vec4(normalize(cameraPosition - vP), 1.0); }",
  });
  const probe = { value: new THREE.Vector3().fromArray(viewProbeVector()) };
  const baked = createPatchedBakeMaterial(src, "custom-shader", false, { value: 0 }, undefined, probe);
  assert.equal(baked.uniforms.uT2aViewProbe, probe);
  assert.equal(baked.userData.t2aViewProbeSteerable, true);
  assert.doesNotMatch(baked.fragmentShader, /\bcameraPosition\b/);
  assert.match(baked.fragmentShader, /vT2aBakeWorldPos \+ t2aProbeView\(/);
  assert.match(baked.fragmentShader, /return n \* uT2aViewProbe\.x \+ /);
  const plain = createPatchedBakeMaterial(new THREE.ShaderMaterial({ vertexShader: "void main(){ gl_Position = vec4(position, 1.0); }", fragmentShader: "void main(){ gl_FragColor = vec4(1.0); }" }), "custom-shader", false, { value: 0 });
  assert.equal(plain.userData.t2aViewProbeSteerable, undefined);
});

test("the base bake probe sits just off the normal so float32 N.V never exceeds 1 and pow(1 - N.V, p) stays finite", () => {
  const f = Math.fround;
  const norm = (v) => { const l = f(Math.sqrt(f(f(f(v[0] * v[0]) + f(v[1] * v[1])) + f(v[2] * v[2])))); return v.map((c) => f(c / l)); };
  const cross = (a, b) => [f(f(a[1] * b[2]) - f(a[2] * b[1])), f(f(a[2] * b[0]) - f(a[0] * b[2])), f(f(a[0] * b[1]) - f(a[1] * b[0]))];
  const dot = (a, b) => f(f(f(a[0] * b[0]) + f(a[1] * b[1])) + f(a[2] * b[2]));
  const facing = (n, probe) => {
    const t = norm(cross(Math.abs(n[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0], n)), b = cross(n, t);
    const c = f(Math.cos(probe[2])), s = f(Math.sin(probe[2])), px = f(probe[0]), py = f(probe[1]);
    const view = n.map((nc, k) => f(f(nc * px) + f(f(f(t[k] * c) + f(b[k] * s)) * py)));
    return dot(n, norm(view.map((v) => f(v * 3))));
  };
  let seed = 12345, overOnNormal = 0, overTilted = 0;
  const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296 - 0.5; };
  for (let i = 0; i < 20000; i += 1) {
    const n = norm([f(rnd()), f(rnd()), f(rnd())]);
    if (facing(n, [1, 0, 0]) > 1) overOnNormal += 1;
    if (!(facing(n, viewProbeVector()) < 1)) overTilted += 1;
  }
  assert.ok(overOnNormal > 0, "a camera exactly on the normal must reproduce the rounding fault");
  assert.equal(overTilted, 0);
  assert.ok(VIEW_RIM_BASE_NV < 1 - 4e-6 && VIEW_RIM_BASE_NV > 1 - 1e-4);
  const src = new THREE.ShaderMaterial({ vertexShader: "void main(){ gl_Position = vec4(position, 1.0); }", fragmentShader: "void main(){ gl_FragColor = vec4(cameraPosition, 1.0); }" });
  const baked = createPatchedBakeMaterial(src, "custom-shader", false, { value: 0 });
  assert.deepEqual(baked.uniforms.uT2aViewProbe.value.toArray(), new THREE.Vector3().fromArray(viewProbeVector()).toArray());
  assert.ok(baked.uniforms.uT2aViewProbe.value.x < 1 && baked.uniforms.uT2aViewProbe.value.y > 0);
});

test("the candidate renderer rebuilds the rim from GLB extras only, and ignores materials without them", () => {
  const rim = { model: "fresnel-additive", color: [0.1, 0.9, 1], strength: 1.35, power: 2.8, colorSpace: "srgb", backface: "clamp", toneMapped: false, fitRmse: 0.001 };
  const withData = new THREE.MeshBasicMaterial({ name: "anything" });
  withData.userData.three2assetViewRim = rim;
  const plain = new THREE.MeshBasicMaterial({ name: "anything" });
  const scene = new THREE.Scene().add(new THREE.Mesh(new THREE.BufferGeometry(), withData), new THREE.Mesh(new THREE.BufferGeometry(), plain));
  assert.equal(applyViewRimToScene(scene), 1);
  assert.equal(applyViewRimToScene(scene), 0);
  assert.equal(withData.toneMapped, false);
  assert.equal(plain.onBeforeCompile, THREE.Material.prototype.onBeforeCompile);
  assert.equal(plain.toneMapped, true);
  const shader = { uniforms: {}, vertexShader: THREE.ShaderLib.basic.vertexShader, fragmentShader: THREE.ShaderLib.basic.fragmentShader };
  withData.onBeforeCompile(shader);
  shader.uniforms.uT2aRimColor.value.forEach((c, k) => assert.ok(Math.abs(c - rim.color[k] * 1.35) < 1e-9));
  assert.deepEqual(shader.uniforms.uT2aRimFlags.value, [1, 0]);
  assert.match(shader.vertexShader, /#include <project_vertex>\s+vT2aRimViewPos = -mvPosition\.xyz;/);
  assert.match(shader.fragmentShader, /#include <color_fragment>\s+\{\s+float t2aRimNv/);
  assert.equal(readViewRim({ userData: { three2assetViewRim: { ...rim, model: "other" } } }), null);
  assert.equal(applyViewRimToMaterial(new THREE.MeshBasicMaterial()), false);
  const std = { uniforms: {}, vertexShader: THREE.ShaderLib.standard.vertexShader, fragmentShader: THREE.ShaderLib.standard.fragmentShader };
  patchViewRimShader(std, rim);
  assert.match(std.fragmentShader, /t2aRimToLinear\(t2aRimToSrgb\(diffuseColor\.rgb\) \+ t2aRim\)/);
});

test("a node material whose colour moves with the camera is flagged, and a camera-independent one is not", async () => {
  const { measureNodeViewDependence } = await import("../src/view_rim_probe.mjs");
  const cam = new THREE.PerspectiveCamera();
  cam.matrixWorld.makeTranslation(0, 1, 3); cam.matrixWorldInverse.copy(cam.matrixWorld).invert();
  const start = cam.matrixWorld.clone();
  const run = (emissive) => {
    const meshes = [{ material: null }], state = { rt: null, disposed: 0 };
    const renderer = { setRenderTarget(rt) { state.rt = rt; }, async renderAsync() { state.eye = new THREE.Vector3().setFromMatrixPosition(cam.matrixWorld); state.mat = meshes[0].material; } };
    const readRt = async (_r, _rt, w, h) => {
      const out = new Float32Array(w * h * 4);
      for (let i = 0; i < out.length; i += 4) {
        const covered = i % 8 === 0;
        out.set(covered ? state.mat.shade(state.eye) : [0, 0, 0, 0], i);
      }
      return out;
    };
    const cov = { shade: () => [1, 1, 1, 1] }, base = { shade: () => [0.2, 0.4, 0.6, 1] };
    return measureNodeViewDependence(renderer, {}, cam, meshes, cov, [base, { shade: emissive }], () => ({ dispose() { state.disposed += 1; } }), readRt)
      .then((result) => ({ result, state }));
  };
  const still = await run(() => [0.1, 0.1, 0.1, 1]);
  assert.deepEqual(still.result, { kind: "none" });
  assert.equal(still.state.disposed, 1);
  const moving = await run((eye) => [Math.abs(eye.x) * 0.2, 0, 0, 1]);
  assert.equal(moving.result.kind, "unfit");
  assert.match(moving.result.reason, /cannot steer the view per texel/);
  assert.deepEqual(cam.matrixWorld.toArray(), start.toArray());
  const diags = applyViewRimDiagnostics([{ code: "T2A_UNBAKEABLE_VIEW_DEPENDENT" }], moving.result, "MeshStandardNodeMaterial");
  assert.deepEqual(diags.map((d) => d.code), ["T2A_UNBAKEABLE_VIEW_DEPENDENT_UNFIT"]);
  assert.match(fs.readFileSync(new URL("../src/bake_webgpu.mjs", import.meta.url), "utf8"), /const viewRim = await measureNodeViewDependence\([\s\S]*options: opts, viewRim,/);
});

test("the bake payload records when the source material skips renderer tone mapping", () => {
  const payloadFor = (sourceMaterial, isUnlit) => finalizeBakePayload({ sourceMaterial, isUnlit, options: {} }).extensions;
  const raw = new THREE.ShaderMaterial({ fragmentShader: "void main(){ gl_FragColor = vec4(0.2, 0.4, 0.6, 1.0); }" });
  assert.equal(payloadFor(raw, true).toneMapped, false);
  const mapped = new THREE.ShaderMaterial({ fragmentShader: "void main(){ gl_FragColor = vec4(0.2, 0.4, 0.6, 1.0);\n#include <tonemapping_fragment>\n}" });
  assert.equal("toneMapped" in payloadFor(mapped, true), false);
  mapped.toneMapped = false;
  assert.equal(payloadFor(mapped, true).toneMapped, false);
  assert.equal("toneMapped" in payloadFor(new THREE.MeshStandardMaterial(), false), false);
  assert.equal("toneMapped" in payloadFor(new THREE.MeshBasicMaterial(), true), false);
  assert.equal(payloadFor(new THREE.MeshBasicMaterial({ toneMapped: false }), true).toneMapped, false);
  assert.equal(payloadFor(new THREE.MeshStandardMaterial({ toneMapped: false }), false).toneMapped, false);
});

test("the candidate renderer turns tone mapping off only for materials whose GLB extras say so", () => {
  const flagged = new THREE.MeshBasicMaterial(), plain = new THREE.MeshBasicMaterial(), lit = new THREE.MeshStandardMaterial();
  flagged.userData.three2assetToneMapped = false;
  lit.userData.three2assetToneMapped = false;
  plain.userData.three2assetToneMapped = true;
  const scene = new THREE.Scene().add(new THREE.Mesh(new THREE.BufferGeometry(), [flagged, plain]), new THREE.Mesh(new THREE.BufferGeometry(), lit));
  assert.equal(applyViewRimToScene(scene), 0);
  assert.deepEqual([flagged.toneMapped, plain.toneMapped, lit.toneMapped], [false, true, false]);
  assert.equal(applySourceToneMapping(flagged), false);
  assert.equal(applySourceToneMapping(new THREE.MeshBasicMaterial()), false);
  assert.match(fs.readFileSync(new URL("../src/glb_stream_loader.mjs", import.meta.url), "utf8"), /applyViewRimToScene\(gltf\.scene\)/);
});

test("no pipeline source special-cases a fixture name for the rim", () => {
  for (const f of ["view_rim_fit.mjs", "view_rim_probe.mjs", "view_rim_material.mjs", "bake_webgl2.mjs", "bake_webgl2_shaders.mjs", "glb_stream_loader.mjs", "capture.mjs", "bake_webgpu.mjs"]) {
    assert.doesNotMatch(fs.readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8"), /stylized|\borb\b|04-shader/i, f);
  }
});
