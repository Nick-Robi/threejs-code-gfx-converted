import assert from "node:assert/strict";
import * as THREE from "three";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";

const { test, loaded: [{ configureMotion }] } = await sandboxEnvironment({
  __T2A_VENDOR__: { three: THREE, "three/webgpu": THREE },
  window: { setTimeout, addEventListener() {} },
  document: { getElementById: () => ({ style: {} }) },
  MutationObserver: class { observe() {} },
  performance: { now: performance.now.bind(performance) },
}, ["motion_capture", "bridge"]);

function decode(encoded, Type = Float32Array) {
  return Array.from(new Type(Uint8Array.from(Buffer.from(encoded, "base64")).buffer));
}

async function extract(mesh, factory) {
  const scene = new THREE.Scene().add(mesh);
  const harness = globalThis.__T2A_HARNESS__ = { scene, assetNodeIds: [mesh.uuid] };
  configureMotion(harness, { scene, ...factory });
  const bridge = globalThis.__T2A_RUST_BRIDGE__;
  const { parts } = await bridge.extractRawScene();
  return { bridge, parts };
}

test("factory bridge uses declared timing, preserves a nonzero freeze and closes loops exactly", async () => {
  const code = `export default ({ THREE }) => {
    const scene = new THREE.Group(), mesh = new THREE.Mesh(new THREE.BoxGeometry());
    scene.add(mesh);
    return { scene, renderer: { render() {} }, animation: { name: "Turn", duration: 2, keys: 4, loop: true },
      update(time, dt) { scene.position.set(time, dt, 0); } };
  }`;
  const bridge = globalThis.__T2A_RUST_BRIDGE__;
  const saved = [Math.random, Date.now, console.log, console.warn, console.error];
  try {
    await bridge.mountUserCode("", { moduleUrl: "data:text/javascript," + encodeURIComponent(code),
      entryShape: "factory", quietWindowMs: 0, freezeTimeSec: 0.5 });
    assert.deepEqual(bridge.motionInfo(), { name: "Turn", times: [0, 0.5, 1, 1.5, 2], looped: true });
    assert.throws(() => bridge.motionFrame(0), /extracted scene/);
    await bridge.extractRawScene();
    const first = bridge.motionFrame(0);
    assert.equal(first[0].id, "part_000");
    assert.ok(Math.abs(first[0].transform.position[0] + 0.5) < 1e-6);
    const [mid] = bridge.motionFrame(2);
    assert.ok(Math.abs(mid.transform.position[0] - 0.5) < 1e-6);
    assert.equal(mid.transform.position[1], 0.5);
    assert.deepEqual(bridge.motionFrame(4), first);
    assert.throws(() => bridge.motionFrame(5), /frame index/);
  } finally {
    [Math.random, Date.now, console.log, console.warn, console.error] = saved;
  }
});

test("frozen linear and inverse transpose bases isolate shape deltas from rigid translation", async () => {
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry());
  mesh.scale.set(2, 3, 4);
  mesh.position.set(8, 9, 10);
  mesh.rotation.z = Math.PI / 2;
  const { position, normal } = mesh.geometry.attributes;
  const { bridge, parts } = await extract(mesh, {
    update(time) {
      position.setZ(0, time);
      normal.setXYZ(0, time, 0, 1);
      mesh.position.y = 9 + time;
    },
  });
  assert.deepEqual(decode(parts[0].vertexClassB64, Uint32Array), [0, 1, 2, 3]);
  assert.equal(bridge.motionInfo().times.length, 25);
  assert.equal(bridge.motionInfo().looped, false);
  assert.deepEqual(bridge.motionFrame(0), []);
  const [entry] = bridge.motionFrame(24);
  assert.deepEqual(decode(entry.positionsB64), [0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
  const expected = [0, 2 / Math.sqrt(5), 1 / Math.sqrt(5) - 1];
  decode(entry.normalsB64).forEach((v, i) => assert.ok(Math.abs(v - (expected[i] ?? 0)) < 1e-6));
  assert.deepEqual(entry.transform.position, [0, 1, 0]);
});

test("clip playback samples the first clip and retains its final morph and transform", async () => {
  const geometry = new THREE.PlaneGeometry();
  geometry.morphTargetsRelative = true;
  geometry.morphAttributes.position = [new THREE.Float32BufferAttribute(Array(4).fill([1, 0, 0]).flat(), 3)];
  const mesh = new THREE.Mesh(geometry);
  mesh.name = "Sail";
  const clip = new THREE.AnimationClip("Wind", 1, [
    new THREE.NumberKeyframeTrack("Sail.position[y]", [0, 1], [0, 2]),
    new THREE.NumberKeyframeTrack("Sail.morphTargetInfluences[0]", [0, 1], [0, 1]),
  ]);
  const { bridge } = await extract(mesh, { animations: [clip, new THREE.AnimationClip("Unused", 1)] });
  assert.equal(bridge.motionInfo().name, "Wind");
  const [last] = bridge.motionFrame(24);
  assert.equal(decode(last.positionsB64)[0], 1);
  assert.deepEqual(last.transform.position, [0, 2, 0]);
  assert.equal(decode(bridge.motionFrame(12)[0].positionsB64)[0], 0.5);
});

test("bare LOD camera callbacks are not animation updates", () => {
  const lod = new THREE.LOD().addLevel(new THREE.Group(), 0).addLevel(new THREE.Group(), 10);
  const harness = {};
  configureMotion(harness, lod);
  assert.equal(harness.motionInfo, null);
  assert.equal(harness.userUpdateFn, null);
});

test("loops need an interior key and clip components must exist", () => {
  const scene = new THREE.Scene();
  const harness = {};
  const out = { scene, update() {}, animation: { duration: 0.01, loop: true } };
  configureMotion(harness, out);
  assert.equal(harness.motionInfo.times.length, 3);
  out.animation.keys = 1;
  assert.throws(() => configureMotion(harness, out), /Invalid animation metadata/);
  scene.animations = [new THREE.AnimationClip("Bad", 1, [
    new THREE.NumberKeyframeTrack(".position[zZ]", [0, 1], [0, 1]),
  ])];
  assert.throws(() => configureMotion(harness, scene), /Unsupported animation track/);
});

test("duration alone retains the last pose without an implicit loop", async () => {
  const mesh = new THREE.Mesh(new THREE.BoxGeometry());
  const { bridge } = await extract(mesh, {
    animation: { duration: 1.5 },
    update(time) { mesh.position.x = time; },
  });
  const { looped, times } = bridge.motionInfo();
  assert.equal(looped, false);
  assert.equal(times.at(-1), 1.5);
  assert.deepEqual(bridge.motionFrame(times.length - 1)[0].transform.position, [1.5, 0, 0]);
});

test("split material parts preserve their raw vertex order and omit unchanged parts", async () => {
  const geometry = new THREE.PlaneGeometry();
  geometry.addGroup(0, 3, 0);
  geometry.addGroup(3, 3, 1);
  const mesh = new THREE.Mesh(geometry, [new THREE.MeshBasicMaterial(), new THREE.MeshBasicMaterial()]);
  const { bridge, parts } = await extract(mesh, {
    animation: { duration: 10, keys: 24 },
    update(time) { geometry.attributes.position.setZ(3, time); },
  });
  assert.equal(bridge.motionInfo().times[24], 10);
  const frame = bridge.motionFrame(12);
  assert.deepEqual(frame.map(p => p.id), [parts[1].id]);
  assert.deepEqual(decode(frame[0].positionsB64), [0, 0, 0, 0, 0, 5, 0, 0, 0]);
  assert.deepEqual(Object.keys(frame[0]), ["id", "positionsB64"]);
  geometry.index.setX(0, 3);
  assert.throws(() => bridge.motionFrame(13), /index topology/);
});

test("static scenes and disabled motion retain the regular weld path", async () => {
  for (const factory of [{}, { animation: false, update() {} }]) {
    const { bridge, parts } = await extract(new THREE.Mesh(new THREE.BoxGeometry()), factory);
    assert.equal(bridge.motionInfo(), null);
    assert.equal(parts[0].vertexClassB64, null);
    assert.throws(() => bridge.motionFrame(0), /animated factory/);
  }
});

test("invalid timing, changing topology, nonfinite data and shear fail explicitly", async () => {
  for (const animation of [{ duration: 0 }, { keys: 1.5 }, { keys: 121 }, { loop: "yes" }]) {
    assert.throws(() => configureMotion({}, { update() {}, animation }), /Invalid animation/);
  }
  for (const [change, pattern] of [
    [m => m.geometry.index.setX(0, 1), /index topology/],
    [m => m.parent.remove(m), /scene topology/],
    [m => m.geometry.attributes.position.setX(0, NaN), /Nonfinite/],
    [m => { m.scale.x = 0; }, /singular/],
    [m => { m.rotation.z = 0.3; m.parent.scale.x = 2; }, /shear/],
  ]) {
    const mesh = new THREE.Mesh(new THREE.PlaneGeometry());
    const { bridge } = await extract(mesh, { update() { change(mesh); } });
    assert.throws(() => bridge.motionFrame(1), pattern);
  }
});
