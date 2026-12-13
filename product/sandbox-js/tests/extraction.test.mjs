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
