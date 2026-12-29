import assert from "node:assert/strict";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";
import * as THREE from "three";

const { test, loaded: [
  { extractRawPartsFromScene }, { extractSkeletonFromScene }, { classifyStudioNodes },
  { buildAssetIdSet }, { extractHarnessSceneSnapshot },
] } = await sandboxEnvironment(
  { __T2A_VENDOR__: { three: THREE, "three/webgpu": THREE } },
  ["scene_extract", "skeleton_extract", "studio_filter", "bridge_helpers", "snapshot", "bridge"],
);

function sceneWith(mesh) {
  return new THREE.Scene().add(mesh);
}

async function transfer(mesh, ids = [mesh.uuid], options = {}) {
  globalThis.__T2A_HARNESS__ = { scene: sceneWith(mesh), assetNodeIds: ids };
  return globalThis.__T2A_RUST_BRIDGE__.extractRawScene(options);
}

function decode(encoded) {
  return new Float32Array(Uint8Array.from(Buffer.from(encoded, "base64")).buffer);
}

function coloredPlane() {
  const geo = new THREE.PlaneGeometry();
  geo.setAttribute("color", new THREE.Float32BufferAttribute(new Float32Array(12).fill(0.25), 3));
  return geo;
}

test("relative morph weights are evaluated per instance before transfer", async () => {
  const geo = coloredPlane();
  geo.morphTargetsRelative = true;
  geo.morphAttributes.position = [new THREE.Float32BufferAttribute(Array(4).fill([0, 0, 2]).flat(), 3)];
  const mesh = new THREE.InstancedMesh(geo, new THREE.MeshStandardMaterial(), 3);
  const carrier = new THREE.Mesh(geo);
  for (const i of [0, 1, 2]) {
    carrier.morphTargetInfluences[0] = i / 2;
    mesh.setMorphAt(i, carrier);
  }
  const { parts, instanceStats } = await transfer(mesh, [mesh.uuid], { preserveInstancing: true });
  assert.deepEqual(parts.map(p => decode(p.positionsB64)[2]), [0, 1, 2]);
  assert.deepEqual(instanceStats.reasons, ["transfer-requires-unpacked"]);
  assert.equal(geo.attributes.position.getZ(0), 0);
});

test("ordinary color morphs handle both additive and absolute targets", async () => {
  const geo = coloredPlane();
  geo.morphAttributes.position = [geo.attributes.position.clone()];
  geo.morphAttributes.color = [new THREE.Float32BufferAttribute(new Float32Array(12).fill(0.75), 3)];
  const mesh = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ vertexColors: true }));
  mesh.morphTargetInfluences[0] = 0.5;
  for (const relative of [false, true]) {
    geo.morphTargetsRelative = relative;
    assert.equal(decode((await transfer(mesh)).parts[0].colorsB64)[0], relative ? 0.625 : 0.5);
  }
  assert.equal(geo.attributes.color.getX(0), 0.25);
});

test("instance colors respect each visible group's own vertex color flag", async () => {
  const geo = coloredPlane();
  geo.addGroup(0, 3, 0);
  geo.addGroup(3, 3, 1);
  for (const flags of [[true, true], [false, false], [true, false], [false, true]]) {
    const mats = flags.map(vertexColors => new THREE.MeshStandardMaterial({ vertexColors }));
    const mesh = new THREE.InstancedMesh(geo, mats, 1);
    mesh.setColorAt(0, new THREE.Color(0.5, 1, 1));
    const { parts } = await transfer(mesh);
    assert.deepEqual(parts.map(p => decode(p.colorsB64)[0]), flags.map(v => v ? 0.125 : 0.5));
    assert.deepEqual(mats.map(m => m.vertexColors), flags);
  }
});

test("line ranges, indexed loops and indexed point colors follow selected draw elements", () => {
  const geo = new THREE.BufferGeometry();
  const vertices = [0, 1, 2, 3].flatMap(i => [i, 0, 0]);
  geo.setAttribute("position", new THREE.Float32BufferAttribute(vertices, 3));
  geo.setAttribute("color", new THREE.Float32BufferAttribute(vertices, 3));
  const parts = Type => extractRawPartsFromScene(sceneWith(new Type(geo))).parts;
  geo.setDrawRange(2, 2);
  assert.equal(parts(THREE.LineSegments)[0].geometry.index.count, 24);
  geo.setIndex([0, 2, 3, 1]);
  geo.setDrawRange(1, 3);
  const ribbon = parts(THREE.LineLoop)[0].geometry;
  assert.equal(ribbon.index.count, 72);
  assert.equal(ribbon.attributes.color.getX(23), 2);
  geo.setDrawRange(1, 1);
  const points = parts(THREE.Points)[0].geometry;
  assert.equal(points.attributes.position.count, 6);
  assert.equal(points.attributes.color.getX(0), 2);
  geo.setDrawRange(4, Infinity);
  assert.deepEqual(parts(THREE.Points), []);
  assert.deepEqual(parts(THREE.Line), []);
});

test("point budgets apply after selection and report truncation", t => {
  const geo = coloredPlane().setIndex(Array(4098).fill(1));
  const warn = t.mock.method(console, "warn", () => {});
  geo.setDrawRange(1, 4097);
  const [part] = extractRawPartsFromScene(sceneWith(new THREE.Points(geo))).parts;
  assert.equal(part.geometry.attributes.position.count, 4096 * 6);
  assert.match(warn.mock.calls[0].arguments[0], /4097.*4096/);
});

test("skeleton bounds include only active placements and the outer transform", () => {
  const geo = new THREE.BoxGeometry(2, 2, 2);
  const mat = new THREE.MeshBasicMaterial();
  const batch = new THREE.BatchedMesh(3, 24, 36, mat);
  const id = batch.addGeometry(geo);
  batch.addInstance(id);
  const hidden = batch.addInstance(id);
  batch.setMatrixAt(hidden, new THREE.Matrix4().makeTranslation(-100, 0, 0));
  batch.setVisibleAt(hidden, false);
  for (const mesh of [new THREE.InstancedMesh(geo, mat, 1), batch]) {
    mesh.setMatrixAt(0, new THREE.Matrix4().makeTranslation(100, 5, 0));
    mesh.position.x = 7;
    const { skeleton } = extractSkeletonFromScene(sceneWith(mesh));
    assert.deepEqual(skeleton.nodes[1].localBounds.min, [99, 4, -1]);
    assert.equal(skeleton.pivotNormalization.translationOffset[0], -107);
    assert.deepEqual(skeleton.nodes[1].worldBounds.max, [1, 2, 1]);
  }
});

test("an explicit empty classification or override remains empty through raw scene transfer", async () => {
  const mesh = new THREE.Mesh(coloredPlane());
  assert.equal((await transfer(mesh)).parts.length, 1);
  for (const result of [await transfer(mesh, []), await transfer(mesh, [mesh.uuid], { assetNodeIds: [] })]) {
    assert.equal(result.parts.length, 0);
    assert.equal(result.skeleton.nodes.length, 1);
  }
  assert.equal(buildAssetIdSet({}), undefined);
});

test("forced asset bounds have priority for floor classification", () => {
  const plane = (id, span) => ({
    id, name: "floor", visible: true, isMesh: true, objectType: "Mesh", geometryType: "PlaneGeometry",
    worldBounds: { min: [0, 0, 0], max: [span, 0, span] },
  });
  const a = plane("a", 20), b = plane("b", 12);
  assert.deepEqual(classifyStudioNodes([b]).assetNodeIds, []);
  a.userDataStudioTag = "asset";
  assert.deepEqual(classifyStudioNodes([a, b]).assetNodeIds, ["a", "b"]);
  a.userDataStudioTag = "studio";
  assert.deepEqual(classifyStudioNodes([a, b], { forceIncludeNodeIds: ["a"] }).assetNodeIds, ["a", "b"]);
});

test("snapshot counts the selected loop and preserves material side", () => {
  const geo = coloredPlane().setIndex([0, 1, 2, 3, 2, 1]);
  geo.setDrawRange(1, 3);
  const mesh = new THREE.LineLoop(geo, new THREE.LineBasicMaterial({ side: THREE.DoubleSide }));
  const h = { scene: sceneWith(mesh), THREE, nodeMap: new Map(), config: {} };
  const snapshot = extractHarnessSceneSnapshot(h, 0);
  assert.equal(snapshot.nodes[1].materialSide, "DoubleSide");
  assert.equal(snapshot.totalTriangles, 24);
  assert.throws(() => extractHarnessSceneSnapshot({ ...h, THREE: null }, 0), /Scene/);
});

test("a single instanced primitive has a placed spine, multiple placements have no shared axis", () => {
  const mesh = new THREE.InstancedMesh(new THREE.CylinderGeometry(), new THREE.MeshBasicMaterial(), 2);
  mesh.setMatrixAt(0, new THREE.Matrix4().makeTranslation(12, 0, 0));
  const scene = sceneWith(mesh);
  assert.equal(extractSkeletonFromScene(scene).skeleton.primitiveSpines.length, 0);
  mesh.count = 1;
  const [spine] = extractSkeletonFromScene(scene).skeleton.primitiveSpines;
  assert.equal(spine.samples[0].position[0], 0);
});
