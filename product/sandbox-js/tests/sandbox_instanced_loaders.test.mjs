import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";
import * as THREE from "three";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";

const vendor = await build({
  entryPoints: [fileURLToPath(new URL("../src/vendor.mjs", import.meta.url))],
  bundle: true, write: false, format: "esm", platform: "browser", target: "es2022",
  define: { "import.meta.url": JSON.stringify(import.meta.url), "process.env.NODE_ENV": '"production"' },
});
const url = "data:text/javascript;base64," + Buffer.from(vendor.outputFiles[0].contents).toString("base64");
const { test, loaded: [{ VENDOR }] } = await sandboxEnvironment(
  { window: undefined, document: undefined, HTMLImageElement: class extends EventTarget {} }, [], () => import(url),
);
const { loaded: [{ extractRawPartsFromScene }] } = await sandboxEnvironment({ __T2A_VENDOR__: { three: THREE } }, ["scene_extract"]);

function mixedGeometry(ns) {
  const geometry = new ns.InstancedBufferGeometry();
  geometry.instanceCount = 4;
  geometry.setAttribute("position", new ns.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3));
  geometry.setAttribute("shade", new ns.InstancedBufferAttribute(new Uint8Array([255, 0]), 1, true, 2));
  const stream = new ns.InstancedInterleavedBuffer(new Float32Array([1, 2, 3, 4]), 2, 2);
  stream.setUsage(ns.DynamicDrawUsage);
  geometry.setAttribute("x", new ns.InterleavedBufferAttribute(stream, 1, 0));
  geometry.setAttribute("y", new ns.InterleavedBufferAttribute(stream, 1, 1));
  return geometry;
}

function check(geo, ns) {
  const { shade, x, y, position } = geo.attributes;
  assert.equal(geo.instanceCount, 4);
  assert.equal(shade.meshPerAttribute, 2);
  assert.equal(shade.getX(0), 1);
  assert.ok(x.data instanceof ns.InstancedInterleavedBuffer);
  assert.equal(x.data, y.data);
  assert.equal(x.data.meshPerAttribute, 2);
  assert.equal(x.data.usage, ns.DynamicDrawUsage);
  assert.equal(y.getX(1), 4);
  assert.equal(position.isInstancedBufferAttribute, undefined);
}

for (const name of ["three", "three/webgpu"]) {
  test(name + " registry round-trips mixed instance streams in standalone and object loaders", () => {
    const ns = VENDOR[name], geometry = mixedGeometry(ns);
    const json = JSON.parse(JSON.stringify(geometry.toJSON()));
    const before = structuredClone(json);
    const loader = new ns.BufferGeometryLoader();
    check(loader.parse(json), ns);
    assert.deepEqual(json, before);
    const scene = new ns.Scene().add(new ns.Mesh(geometry, new ns.MeshBasicMaterial()));
    check(new ns.ObjectLoader().parse(scene.toJSON()).children[0].geometry, ns);
    const ordinary = new ns.BufferGeometry().setAttribute("position", geometry.attributes.position);
    assert.equal(loader.parse(ordinary.toJSON()).isInstancedBufferGeometry, undefined);
    json.instanceCount = 0;
    assert.equal(loader.parse(json).instanceCount, 0);
  });
}

test("interleaved instance divisors survive extraction and retain their original storage", () => {
  const mesh = new THREE.InstancedMesh(mixedGeometry(THREE), new THREE.MeshBasicMaterial(), 4);
  const { parts } = extractRawPartsFromScene(new THREE.Scene().add(mesh));
  for (const [name, values] of [["x", [1, 1, 3, 3]], ["y", [2, 2, 4, 4]], ["shade", [1, 1, 0, 0]]]) {
    assert.deepEqual(parts.map(part => part.geometry.attributes[name].getX(2)), values);
  }
  assert.equal(mesh.geometry.attributes.x.data, mesh.geometry.attributes.y.data);
  assert.equal(mesh.geometry.attributes.x.count, 2);
});

test("cube URL loads complete exactly once after the final face even with shared in-flight images", () => {
  const ns = VENDOR.three;
  const created = [];
  globalThis.document = { createElementNS() {
    const image = new HTMLImageElement();
    created.push(image);
    return image;
  } };
  function load(urls) {
    const calls = [];
    const json = new ns.Scene().toJSON();
    json.images = [{ uuid: "cube", url: urls }];
    json.textures = [{ uuid: "sky", image: "cube" }];
    json.object.background = "sky";
    const scene = new ns.ObjectLoader().parse(json, value => calls.push(value));
    assert.ok(scene.background.isCubeTexture);
    return { scene, calls };
  }
  const urls = Array.from({ length: 6 }, (_, i) => "data:,face" + i);
  const enabled = ns.Cache.enabled;
  try {
    for (const cache of [false, true]) {
      ns.Cache.enabled = cache;
      const loads = [load(urls)];
      if (cache) loads.push(load(urls));
      assert.equal(created.length, 6);
      while (created.length) {
        for (const { calls } of loads) assert.equal(calls.length, 0);
        const image = created.pop();
        image.complete = true;
        image.dispatchEvent(new Event("load"));
      }
      for (const { calls, scene } of loads) {
        assert.equal(calls.length, 1);
        assert.equal(calls[0], scene);
      }
    }
    const data = { type: "Uint8Array", data: [0, 0, 0, 255], width: 1, height: 1 };
    const immediate = load(Array(6).fill(data));
    assert.equal(immediate.calls.length, 1);
    assert.equal(immediate.calls[0], immediate.scene);
  } finally {
    for (const face of urls) ns.Cache.remove("image:" + face);
    ns.Cache.enabled = enabled;
  }
});
