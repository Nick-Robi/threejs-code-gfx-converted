import assert from "node:assert/strict";
import test from "node:test";
import * as THREE from "three";
import * as GPU from "three/webgpu";
import * as TSL from "three/tsl";

import { registerHooks } from "node:module";

async function physicalModules() {
  const previous = globalThis.__T2A_VENDOR__;
  globalThis.__T2A_VENDOR__ = { three: THREE, "three/webgpu": GPU, "three/tsl": TSL };
  const hooks = registerHooks({
    resolve(specifier, context, next) {
      const resolved = next(specifier, context);
      if (context.parentURL?.endsWith("?physical") && specifier.startsWith("./")) resolved.url += "?physical";
      return resolved;
    },
  });
  try {
    return await Promise.all([import("../src/capture_helpers.mjs?physical"), import("../src/material_meta.mjs?physical")]);
  } finally {
    hooks.deregister();
    if (previous) globalThis.__T2A_VENDOR__ = previous;
    else delete globalThis.__T2A_VENDOR__;
  }
}

const [{ createWebGlDiagnosticMaterial, createWebGpuDiagnosticMaterial }, { preserveSpecularPhase }] = await physicalModules();
const { library } = new GPU.WebGPURenderer({ canvas: { width: 1, height: 1 } });

function physical(Material) {
  const map = new THREE.DataTexture(new Uint8Array([0, 255, 0, 255, 128, 32, 255, 255]), 2, 1);
  map.channel = 1;
  map.repeat.set(2, 3);
  return new Material({
    iridescence: 0.75, iridescenceMap: map, iridescenceThicknessMap: map,
    iridescenceThicknessMinimum: 150, iridescenceThicknessMaximum: 750,
    transmission: 0.6, thickness: 0.4,
  });
}

for (const Material of [THREE.MeshPhysicalMaterial, GPU.MeshPhysicalNodeMaterial]) {
  test(`${Material.name} uses the linear red strength independently of green film thickness`, () => {
    const source = physical(Material);
    const lit = createWebGpuDiagnosticMaterial(source, "lit");
    const translated = library.fromMaterial(lit);
    const strength = translated.iridescenceNode;
    assert.ok(strength, "mapped iridescence requires a WebGPU strength node");
    assert.equal(strength.op, "*");
    assert.equal(strength.aNode.getValueFromReference(translated), 0.75);
    assert.equal(strength.bNode.components, "x");
    const sample = strength.bNode.node;
    assert.equal(sample.value, source.iridescenceMap);
    assert.equal(sample.getDefaultUV().getAttributeName(), "uv1");
    assert.equal(sample.updateMatrix, true);
    assert.equal(translated.iridescenceThicknessMap, source.iridescenceThicknessMap);
    assert.equal(translated.iridescenceThicknessMinimum, 150);
    assert.equal(translated.iridescenceThicknessMaximum, 750);
    assert.equal(translated.transmission, 0.6);
    assert.equal(translated.thickness, 0.4);
    assert.equal(source.iridescenceNode ?? null, null);
    assert.equal(createWebGlDiagnosticMaterial(source, "lit"), source);
  });
}

test("an explicit TSL strength replaces the map and a scalar needs no adaptation", () => {
  const authored = physical(GPU.MeshPhysicalNodeMaterial);
  authored.iridescenceNode = TSL.float(0.3);
  assert.equal(createWebGpuDiagnosticMaterial(authored, "lit"), authored);
  const scalar = new GPU.MeshPhysicalNodeMaterial({ iridescence: 0.7 });
  assert.equal(createWebGpuDiagnosticMaterial(scalar, "lit"), scalar);
});

test("sRGB specular RGB and linear intensity keep both sides of the film phase boundary", () => {
  const mat = physical(GPU.MeshPhysicalNodeMaterial);
  const pixels = new Float32Array([1, 0.5, 0.8, 0.85, 0.505, 0.2, 0, 215 / 255]);
  const source = pixels.slice();
  const phase = (color, strength) => color * strength * 0.04 >= (0.3 / 2.3) ** 2;
  const srgbByte = (c) => Math.round(255 * THREE.ColorManagement.workingToColorSpace(
    new THREE.Color(c, c, c), THREE.SRGBColorSpace,
  ).r);
  const decoded = (c) => new THREE.Color().setRGB(c / 255, 0, 0, THREE.SRGBColorSpace).r;
  assert.deepEqual([srgbByte(source[1]), srgbByte(source[4])], [188, 188]);
  preserveSpecularPhase(mat, pixels);
  assert.deepEqual([srgbByte(pixels[1]), srgbByte(pixels[4])], [187, 189]);
  for (const i of [0, 4]) {
    assert.equal(pixels[i + 3], source[i + 3]);
    for (let j = i; j < i + 3; j++) {
      const strength = Math.round(pixels[i + 3] * 255) / 255;
      assert.equal(phase(decoded(srgbByte(pixels[j])), strength), phase(source[j], source[i + 3]));
    }
  }
  for (const j of [0, 2, 5, 6]) assert.equal(pixels[j], source[j]);
  const plain = source.slice();
  preserveSpecularPhase(new GPU.MeshPhysicalNodeMaterial(), plain);
  assert.deepEqual(plain, source);
});

test("the strongest RGB byte can still reach the film boundary when intensity rounds down", () => {
  const mat = physical(GPU.MeshPhysicalNodeMaterial);
  const pixels = new Float32Array([1, 0, 0.3, 0.4254, 0.9, 0.1, 0.2, 0.4254]);
  const control = pixels.slice(4);
  assert.equal(Math.round(pixels[3] * 255), 108);
  preserveSpecularPhase(mat, pixels);
  assert.equal(Math.round(pixels[3] * 255), 109);
  assert.deepEqual(pixels.slice(4), control);
});
