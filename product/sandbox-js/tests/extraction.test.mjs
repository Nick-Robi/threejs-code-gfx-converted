import assert from "node:assert/strict";
import test from "node:test";
import * as THREE from "three";

globalThis.window = globalThis;
globalThis.HTMLCanvasElement = class {};
globalThis.__T2A_VENDOR__ = {
  three: THREE,
  "three/examples/jsm/loaders/GLTFLoader.js": {},
  "three/examples/jsm/environments/RoomEnvironment.js": {},
};
const { extractRawPartsFromScene } = await import("../src/scene_extract.mjs");
const { extractSkeletonFromScene } = await import("../src/skeleton_extract.mjs");
const {
  MAX_TILE_DIM,
  accumulateChannelStrip,
  accumulateCoverageStrip,
  blitTileRgba,
  computeUvTileGrid,
  uvTileScaleBias,
} = await import("../src/jfa_ao.mjs");
const { downsampleAlbedoSsaa2, findDenseMacroTarget } = await import("../src/capture_helpers.mjs");
const { computeSafeDecodeCapDim } = await import("../src/glb_stream_loader.mjs");
const { buildMaterialSummary, isWorldSpaceShader } = await import("../src/material_meta.mjs");
const { resolveGroupBakeResolution } = await import("../src/bridge_helpers.mjs");
const fs = await import("node:fs");

function extract(mesh, options) {
  const scene = new THREE.Scene();
  scene.add(mesh);
  scene.updateMatrixWorld();
  return extractRawPartsFromScene(scene, options).parts;
}

for (const indexed of [true, false]) {
  test(`clip draw ranges, indexed=${indexed}`, () => {
    const plane = new THREE.PlaneGeometry();
    const geometry = indexed ? plane : plane.toNonIndexed();
    const mesh = new THREE.Mesh(geometry);
    geometry.setDrawRange(3, 3);
    const [part] = extract(mesh);
    assert.equal(part.geometry.index.count, 3);
    assert.deepEqual(part.geometry.toNonIndexed().attributes.position.array, plane.toNonIndexed().attributes.position.array.slice(9));
    geometry.setDrawRange(0, 0);
    assert.equal(extract(mesh).length, 0);
  });
}

test("intersect visible groups without restoring empty selections", () => {
  const geometry = new THREE.PlaneGeometry();
  geometry.addGroup(0, 3, 0);
  geometry.addGroup(3, 3, 1);
  const mesh = new THREE.Mesh(geometry, [new THREE.MeshBasicMaterial(), new THREE.MeshBasicMaterial()]);
  mesh.material[1].visible = false;
  assert.equal(extract(mesh).length, 1);
  geometry.setDrawRange(3, Infinity);
  assert.equal(extract(mesh).length, 0);
  mesh.material[1].visible = true;
  mesh.visible = false;
  assert.equal(extract(mesh).length, 0);
  assert.deepEqual(extract(mesh, { includeInvisible: true }).map(part => part.material), [mesh.material[1]]);
});

test("expand world transforms and repeated normalized attributes", () => {
  const mesh = new THREE.InstancedMesh(new THREE.PlaneGeometry(), new THREE.MeshBasicMaterial(), 4);
  mesh.position.x = 10;
  for (let index = 0; index < 4; index++) mesh.setMatrixAt(index, new THREE.Matrix4().makeTranslation(index, 0, 0));
  assert.deepEqual(extract(mesh, { preserveInstancing: true }).map(part => part.worldMatrix.elements[12]), [10, 11, 12, 13]);
  mesh.geometry.setAttribute("shade", new THREE.InstancedBufferAttribute(new Uint8Array([255, 0]), 1, true, 2));
  assert.deepEqual(extract(mesh).map(part => part.geometry.attributes.shade.getX(3)), [1, 1, 0, 0]);
});

test("coverage-weighted strip SSAA downsampling avoids uncovered edge bleed", () => {
  const covStrip = new Float32Array([
    1, 1, 1, 1, 0, 0, 0, 0,
    1, 1, 1, 1, 0, 0, 0, 0,
  ]);
  const colorStrip = new Float32Array([
    0.8, 0.4, 0.2, 1, 0, 0, 0, 0,
    0.8, 0.4, 0.2, 1, 0, 0, 0, 0,
  ]);
  const covMask = new Uint8Array(4);
  const outCov = new Float32Array(4);
  const outCol = new Float32Array(4);
  accumulateCoverageStrip(covStrip, 2, 0, 2, 2, covMask, outCov);
  accumulateChannelStrip(colorStrip, 2, 0, 2, 2, covMask, outCol, false);
  assert.deepEqual([...outCov], [1, 1, 1, 1]);
  assert.ok(Math.abs(outCol[0] - 0.8) < 1e-6);
  assert.ok(Math.abs(outCol[1] - 0.4) < 1e-6);
  assert.ok(Math.abs(outCol[2] - 0.2) < 1e-6);
});

test("promote 1- and 3-component integer vertex attributes to Float32Array for WebGPU", () => {
  const geo = new THREE.PlaneGeometry();
  geo.setAttribute("aMask", new THREE.BufferAttribute(new Uint8Array([0, 128, 255, 255]), 1, true));
  geo.setAttribute("aRgbU8", new THREE.BufferAttribute(new Uint8Array(12).fill(255), 3, true));
  const [part] = extract(new THREE.Mesh(geo, new THREE.MeshBasicMaterial()));
  assert.ok(part.geometry.getAttribute("aMask").array instanceof Float32Array);
  assert.ok(part.geometry.getAttribute("aRgbU8").array instanceof Float32Array);
  assert.equal(part.geometry.getAttribute("aMask").getX(2), 1);
  assert.equal(part.geometry.getAttribute("aRgbU8").getY(1), 1);
});

test("findDenseMacroTarget locks onto dense mesh focal cluster instead of empty void", () => {
  const left = new THREE.Mesh(new THREE.BoxGeometry(0.1, 0.1, 0.1));
  left.position.set(-1.5, 0, 0);
  left.updateMatrixWorld(true);
  const focal = new THREE.Mesh(new THREE.SphereGeometry(0.15, 24, 24));
  focal.position.set(0.25, 0.18, 0.22);
  focal.updateMatrixWorld(true);
  const target = findDenseMacroTarget([left, focal], new THREE.Vector3(0, 0, 0), 2.0);
  assert.ok(target.distanceTo(focal.position) < 0.2);
});

test("16K UV quadrant tiler aligns top-left WebGPU and bottom-left WebGL2 tiles seamlessly", () => {
  const grid = computeUvTileGrid(16384, 16384, 2, 8192);
  assert.equal(grid.specs.length, 4);
  assert.deepEqual(uvTileScaleBias(grid.specs[0], 16384, 16384, false), [4, 4, -1, -3]);
  assert.deepEqual(uvTileScaleBias(grid.specs[3], 16384, 16384, false), [4, 4, -3, -1]);
  assert.deepEqual(uvTileScaleBias(grid.specs[0], 16384, 16384, true), [4, 4, -1, -1]);
  assert.deepEqual(uvTileScaleBias(grid.specs[3], 16384, 16384, true), [4, 4, -3, -3]);
  const dst = new Float32Array(2 * 2 * 4);
  blitTileRgba(new Float32Array([1, 2, 3, 4]), 1, 1, dst, 2, 1, 1);
  assert.deepEqual([...dst.slice(12, 16)], [1, 2, 3, 4]);
});

test("sanitize non-finite procedural vertex attributes before skeleton and part JSON serialization", () => {
  const geo = new THREE.BoxGeometry(1, 1, 1);
  const pos = geo.getAttribute("position");
  pos.array[0] = Number.NaN;
  pos.array[4] = Number.POSITIVE_INFINITY;
  const scene = new THREE.Scene();
  scene.add(new THREE.Mesh(geo, new THREE.MeshBasicMaterial()));
  const { skeleton } = extractSkeletonFromScene(scene);
  const skelJson = JSON.stringify(skeleton);
  assert.equal(/(?:\[|,)\s*null\b/.test(skelJson), false);
  assert.equal(skeleton.nodes[1].localBounds.min.every(Number.isFinite), true);
  const [part] = extractRawPartsFromScene(scene).parts;
  for (const v of part.geometry.getAttribute("position").array) {
    assert.equal(Number.isFinite(v), true);
  }
});

test("computeSafeDecodeCapDim caps 8K multi-texture sets while keeping full 4K assets", () => {
  assert.equal(computeSafeDecodeCapDim(21, 8192, 8192, 4_000_000_000), 4096);
  assert.equal(computeSafeDecodeCapDim(35, 4096, 4096, 4_000_000_000), 0);
  assert.equal(computeSafeDecodeCapDim(21, 8192, 8192, 1_600_000_000), 2048);
});

test("downsampleAlbedoSsaa2 averages covered subpixels linearly without background bleed", () => {
  const fSrc = new Float32Array([
    1, 0, 0, 1,   0, 0, 0, 0,
    0, 1, 0, 1,   0, 0, 0, 0,
  ]);
  const fOut = downsampleAlbedoSsaa2(fSrc, 1, 1, { isFloat: true, flipY: false, useAlpha: true });
  assert.deepEqual([...fOut], [188, 188, 0, 255]);
  const bSrc = new Uint8Array([
    255, 0, 0, 255,   0, 0, 0, 0,
    0, 0, 0, 0,       255, 255, 255, 255,
  ]);
  const bOut = downsampleAlbedoSsaa2(bSrc, 1, 1, { isFloat: false, flipY: false, useAlpha: true, coverageMask: bSrc.map((_, i) => bSrc[i | 3]) });
  assert.deepEqual([...bOut], [255, 188, 188, 255]);
});

test("back-facing UV normal bakers handle source-tangent vs TangentUtils back-face sign", () => {
  const wg = fs.readFileSync(new URL("../src/bake_webgpu.mjs", import.meta.url), "utf8");
  const gl = fs.readFileSync(new URL("../src/bake_webgl2_shaders.mjs", import.meta.url), "utf8");
  assert.match(wg, /hasSourceTangent \? pertN\.negate\(\) : pertN\.sub\(frame\.gN\.mul\(nDot\.mul\(2\)\)\)/);
  assert.match(wg, /projectTslNormalToTangent\(ccn, bakeFrame, hasSourceTangent\)/);
  assert.match(gl, /if \(nDot < 0\.0\) pN = -pN;/);
  assert.doesNotMatch(gl, /pN -= 2\.0 \* nDot \* gN/);
});

test("usesWorldSpaceShading and resolveGroupBakeResolution propagate metadata and per-material sizes", () => {
  const std = new THREE.MeshStandardMaterial({ color: 0xaa3322 });
  assert.equal(isWorldSpaceShader(std), false);
  assert.equal(buildMaterialSummary("mat_000", std).usesWorldSpaceShading, false);

  const shd = new THREE.ShaderMaterial({ vertexShader: "void main(){}", fragmentShader: "void main(){}" });
  assert.equal(isWorldSpaceShader(shd), true);
  assert.equal(buildMaterialSummary("mat_001", shd).usesWorldSpaceShading, true);

  const fakeNode = { isNodeMaterial: true, type: "MeshPhysicalNodeMaterial", colorNode: { isNode: true }, side: THREE.FrontSide };
  assert.equal(isWorldSpaceShader(fakeNode), true);

  const opts = { resolution: 4096, perMaterialResolutions: { mat_001: 512 } };
  assert.equal(resolveGroupBakeResolution(opts, "mat_000"), 4096);
  assert.equal(resolveGroupBakeResolution(opts, "mat_001"), 512);
});

test("MAX_TILE_DIM splits 4K SSAA=2 (8192^2) into four 4096x4096 tiles", () => {
  assert.equal(MAX_TILE_DIM, 4096);
  const grid = computeUvTileGrid(8192, 8192, 2, MAX_TILE_DIM);
  assert.equal(grid.specs.length, 4);
  assert.equal(grid.specs[0].tileW, 4096);
  assert.equal(grid.specs[0].tileH, 4096);
  assert.equal(grid.specs[0].outW, 2048);
  assert.equal(grid.specs[0].outH, 2048);
  assert.deepEqual(uvTileScaleBias(grid.specs[0], 8192, 8192, false), [4, 4, -1, -3]);
  assert.deepEqual(uvTileScaleBias(grid.specs[3], 8192, 8192, false), [4, 4, -3, -1]);
  assert.deepEqual(uvTileScaleBias(grid.specs[0], 8192, 8192, true), [4, 4, -1, -1]);
  assert.deepEqual(uvTileScaleBias(grid.specs[3], 8192, 8192, true), [4, 4, -3, -3]);
});
