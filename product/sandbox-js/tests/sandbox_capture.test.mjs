import assert from "node:assert/strict";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";
import * as THREE from "three";

let current;
const reset = () => {
  current = { canvases: new Set(), disposed: [], textures: [], bitmaps: [], renderers: [], lost: [] };
};
reset();

class Renderer {
  constructor() {
    if (current.failConstructor) throw new Error("renderer setup");
    current.renderers.push(this);
    this.lost = current.lost.shift() || [];
    this.width = 7;
    this.height = 8;
    this.dpr = 2;
    this.target = "prior";
  }
  getClearColor(c) { return c.set(0); }
  getClearAlpha() { return 1; }
  getSize(s) { return s.set(this.width, this.height); }
  getPixelRatio() { return this.dpr; }
  setPixelRatio(n) { this.dpr = n; }
  setSize(w, h) { this.width = w; this.height = h; }
  setClearColor() {}
  getRenderTarget() { return this.target; }
  setRenderTarget(t) { this.target = t; }
  getContext() { return { getContextAttributes: () => ({}), isContextLost: () => !!this.lost.shift() }; }
  dispose() { current.disposed.push("renderer"); }
}

class Room {
  dispose() { current.disposed.push("room"); }
}

class Generator {
  fromScene() {
    if (current.failEnvironment) throw new Error("environment setup");
    return { texture: {}, dispose() { current.disposed.push("target"); } };
  }
  dispose() { current.disposed.push("generator"); }
}

class Loader {
  register(plugin) { this.plugin = plugin; }
  async loadAsync() {
    if (current.failLoad) throw new Error("load failed");
    const json = {
      images: [{ bufferView: 0 }, { uri: "one" }, { uri: "two" }],
      textures: [{ source: 0 }, { source: 1 }, { source: 2 }, { extensions: { KHR_texture_basisu: {} } }],
    };
    const plugin = this.plugin({ json, associations: new Map() });
    const scene = new THREE.Scene();
    for (const i of current.indices) {
      const texture = await plugin.loadTexture(i) || new THREE.Texture();
      texture.addEventListener("dispose", () => current.disposed.push(i));
      current.textures.push(texture);
      scene.add(new THREE.Mesh(new THREE.PlaneGeometry(), new THREE.MeshStandardMaterial({ map: texture, aoMap: texture })));
    }
    return { scene };
  }
}

const window = { setTimeout: queueMicrotask, fetch: async () => ({ ok: true, blob: async () => ({}) }) };
const document = {
  body: { appendChild: c => current.canvases.add(c) },
  createElement: () => ({ getContext: () => ({}), remove() { current.canvases.delete(this); } }),
};
const createImageBitmap = async () => {
  const bitmap = { width: 1, height: 1, closes: 0, close() { this.closes++; } };
  current.bitmaps.push(bitmap);
  return bitmap;
};
const vendor = {
  three: { ...THREE, WebGLRenderer: Renderer, PMREMGenerator: Generator },
  "three/examples/jsm/environments/RoomEnvironment.js": { RoomEnvironment: Room },
  "three/examples/jsm/loaders/GLTFLoader.js": { GLTFLoader: Loader },
};

const { test: run, loaded: [
  { renderSceneViews, captureShowcaseViews, captureLiveViews, captureGlbViews },
  { loadGlbForRenderer }, { computeAssetBounds, buildViewCamera, VIEW_SPECS },
] } = await sandboxEnvironment(
  { window, document, createImageBitmap, __T2A_VENDOR__: vendor },
  ["capture", "glb_stream_loader", "capture_helpers"],
);
const test = (name, fn) => run(name, () => { reset(); return fn(); });

test("embedded and Basis textures dispose once even without deferred sources", async () => {
  current.indices = [0, 3];
  const loaded = await loadGlbForRenderer("memory", {});
  loaded.disposeTextures();
  loaded.disposeTextures();
  assert.deepEqual(current.disposed, [0, 3]);
});

test("a failed second texture upload releases earlier textures and closes both bitmaps", async () => {
  current.indices = [0, 1, 2];
  let uploads = 0;
  const renderer = { initTexture() { if (++uploads === 2) throw new Error("upload failed"); } };
  await assert.rejects(loadGlbForRenderer("memory", renderer), /upload failed/);
  assert.deepEqual(current.bitmaps.map(b => b.closes), [1, 1]);
  assert.deepEqual(current.disposed, [0, 1, 2]);
});

test("showcase load failure and renderer construction failure leave no canvas", async () => {
  current.failLoad = true;
  await assert.rejects(captureShowcaseViews("memory"), /load failed/);
  assert.equal(current.canvases.size, 0);
  assert.deepEqual(current.disposed, ["renderer"]);
  current.failConstructor = true;
  await assert.rejects(captureGlbViews("memory"), /renderer setup/);
  assert.equal(current.canvases.size, 0);
});

test("scene setup failure restores light visibility, fog, render target and renderer size", async () => {
  current.failEnvironment = true;
  const light = new THREE.PointLight(), scene = new THREE.Scene().add(light);
  const fog = new THREE.Fog(0), renderer = new Renderer();
  scene.fog = fog;
  await assert.rejects(renderSceneViews(scene, renderer, false, {}), /environment setup/);
  assert.equal(light.visible, true);
  assert.equal(scene.fog, fog);
  assert.equal(renderer.target, "prior");
  assert.deepEqual([renderer.width, renderer.height, renderer.dpr], [7, 8, 2]);
  assert.deepEqual(current.disposed.sort(), ["generator", "room"]);
});

test("recovery rejects an image set captured while losing the context, then accepts a healthy attempt", async () => {
  const scene = new THREE.Scene();
  globalThis.__T2A_HARNESS__ = { scene, renderer: { getContext: () => ({ isContextLost: () => true }) } };
  current.lost = [[false, true], [true], [true]];
  await assert.rejects(captureLiveViews({ passes: [] }), /remained lost/);
  assert.equal(current.canvases.size, 0);
  assert.equal(current.disposed.filter(x => x === "renderer").length, 3);
  current.lost = [[false, false]];
  const result = await captureLiveViews({ passes: [] });
  assert.deepEqual(result.imagesByPass, {});
  delete globalThis.__T2A_HARNESS__;
});

test("bounds follow selected morphed vertices and placements, preserving explicit framing", () => {
  const geo = new THREE.PlaneGeometry();
  geo.attributes.position.setX(3, 200);
  geo.setIndex([0, 1, 2, 3, 2, 1]);
  geo.setDrawRange(0, 3);
  geo.morphTargetsRelative = true;
  geo.morphAttributes.position = [new THREE.Float32BufferAttribute(Array(4).fill([20, 0, 0]).flat(), 3)];
  const mesh = new THREE.Mesh(geo);
  mesh.morphTargetInfluences[0] = 1;
  const inst = new THREE.InstancedMesh(geo, mesh.material, 1);
  inst.setMorphAt(0, mesh);
  inst.setMatrixAt(0, new THREE.Matrix4().makeTranslation(5, 0, 0));
  const bounds = computeAssetBounds([mesh, inst]);
  assert.deepEqual([bounds.min.x, bounds.max.x], [19.5, 25.5]);
  assert.equal(computeAssetBounds([mesh], { min: [-2, -2, -2], max: [2, 2, 2] }).max.x, 2);
});

test("orthographic and perspective portrait cameras fit the horizontal radius", () => {
  for (const spec of [VIEW_SPECS[0], VIEW_SPECS[6]]) {
    for (const width of [1, 2, 4]) {
      const cam = buildViewCamera(spec, new THREE.Vector3(), 1, width, 2);
      assert.ok(Math.abs(new THREE.Vector3(1, 0, 0).project(cam).x) < 1);
    }
  }
});
