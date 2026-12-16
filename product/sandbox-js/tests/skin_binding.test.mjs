import assert from "node:assert/strict";
import test from "node:test";
import * as THREE from "three";

globalThis.window = globalThis;
globalThis.HTMLCanvasElement = class {};
globalThis.__T2A_VENDOR__ = { three: THREE };
const { extractRawPartsFromScene } = await import("../src/scene_extract.mjs");
const { extractSkeletonFromScene } = await import("../src/skeleton_extract.mjs");
await import("../src/bridge.mjs");
const bridge = globalThis.__T2A_RUST_BRIDGE__;

function rig() {
  const scene = new THREE.Scene(), group = new THREE.Group();
  scene.add(group);
  group.position.set(2, 3, -1);
  group.rotation.y = 0.4;
  const root = new THREE.Bone(), knee = new THREE.Bone();
  root.name = "Hips";
  knee.name = "Knee";
  root.position.y = 0.3;
  knee.position.y = 1;
  group.add(root);
  root.add(knee);
  const meshes = ["Body", "Cloth"].map((name, i) => {
    const geo = new THREE.PlaneGeometry(1, 2);
    geo.translate(0, 1, 0);
    geo.setAttribute("skinIndex", new THREE.Uint16BufferAttribute(Array(4).fill([0, 1, 0, 0]).flat(), 4));
    const weights = [0, 255, 128, 127, 255, 0, 64, 191].flatMap((w, j) => j % 2 ? [w, 0, 0] : [w]);
    geo.setAttribute("skinWeight", new THREE.Uint8BufferAttribute(weights, 4, true));
    const mesh = new THREE.SkinnedMesh(geo, new THREE.MeshStandardMaterial());
    mesh.name = name;
    mesh.position.set(i * 0.2, 0.1, 0.3);
    mesh.scale.set(i ? -1.1 : 1, 0.9, 1);
    mesh.rotation.z = i * 0.2;
    group.add(mesh);
    return mesh;
  });
  scene.updateMatrixWorld(true);
  const skeleton = new THREE.Skeleton([root, knee]);
  for (const mesh of meshes) mesh.bind(skeleton, mesh.matrixWorld);
  group.position.x += 1.7;
  group.rotation.x = -0.15;
  knee.rotation.z = 0.75;
  scene.updateMatrixWorld(true);
  globalThis.__T2A_HARNESS__ = { scene };
  return { scene, meshes, root, knee, skeleton, geo: meshes[0].geometry };
}

function decode(input, Type = Float32Array) {
  return new Type(Uint8Array.from(Buffer.from(input, "base64")).buffer);
}

function close(actual, expected) {
  assert.ok(actual.distanceTo(expected) < 1e-5, `${actual.toArray()} != ${expected.toArray()}`);
}

function verifySkin(part, mesh, joints) {
  const pos = decode(part.positionsB64);
  const indices = decode(part.skinJointsB64, Uint16Array), weights = decode(part.skinWeightsB64);
  const matrices = part.skinInverseBindMatrices.map((values, i) =>
    joints[i].clone().multiply(new THREE.Matrix4().fromArray(values)));
  for (let i = 0; i < part.vertexCount; ++i) {
    const point = new THREE.Vector3().fromArray(pos, 3 * i), actual = new THREE.Vector3();
    for (let j = i * 4; j < i * 4 + 4; ++j) {
      actual.addScaledVector(point.clone().applyMatrix4(matrices[indices[j]]), weights[j]);
    }
    close(actual, mesh.getVertexPosition(i, new THREE.Vector3()).applyMatrix4(mesh.matrixWorld));
  }
}

for (const detached of [false, true]) {
  test(`capture, rebend and restore transformed shared rig, detached=${detached}`, async () => {
    const { scene, meshes, knee, skeleton } = rig();
    if (detached) for (const mesh of meshes) mesh.bindMode = THREE.DetachedBindMode;
    const raw = await bridge.extractRawScene();
    assert.equal(raw.parts.length, 2);
    const { nodes, pivotNormalization } = raw.skeleton;
    const undoPivot = new THREE.Matrix4().makeTranslation(...pivotNormalization.translationOffset).invert();
    if (!detached) assert.deepEqual(raw.parts[1].skinBoneNodeIds, raw.parts[0].skinBoneNodeIds);
    for (const [i, part] of raw.parts.entries()) {
      const mesh = meshes[i];
      const [hips, tip] = part.skinBoneNodeIds.map(id => nodes.find(n => n.id === id));
      assert.equal(tip.parentId, hips.id);
      assert.equal(tip.name, "Knee");
      assert.deepEqual(decode(part.positionsB64), mesh.geometry.attributes.position.array, "authored rest positions");
      assert.deepEqual(decode(part.normalsB64), mesh.geometry.attributes.normal.array);
      assert.deepEqual(part.worldMatrix, mesh.matrixWorld.toArray());
      assert.equal(part.skinInverseBindMatrices.length, skeleton.bones.length);
      const hipsWorld = undoPivot.clone().multiply(new THREE.Matrix4().fromArray(hips.worldMatrix));
      for (const angle of [0.75, -0.6, 0]) {
        knee.rotation.z = angle;
        scene.updateMatrixWorld(true);
        const tipWorld = angle === 0.75
          ? undoPivot.clone().multiply(new THREE.Matrix4().fromArray(tip.worldMatrix))
          : hipsWorld.clone().multiply(knee.matrix);
        verifySkin(part, mesh, [hipsWorld, tipWorld]);
      }
    }
  });
}

test("material splits keep the weight and bind for every remapped corner", async () => {
  const { meshes: [body], geo } = rig();
  geo.addGroup(0, 3, 0);
  geo.addGroup(3, 3, 1);
  body.material = [body.material, body.material.clone()];
  const { parts } = await bridge.extractRawScene();
  assert.equal(parts.length, 3);
  for (const [i, part] of parts.slice(0, 2).entries()) {
    assert.deepEqual(part.skinInverseBindMatrices, parts[0].skinInverseBindMatrices);
    assert.equal(part.vertexCount, 3);
    const weights = decode(part.skinWeightsB64);
    for (let j = 0; j < 3; ++j) {
      const source = geo.index.getX(i * 3 + j);
      assert.equal(weights[4 * j], Math.fround(geo.attributes.skinWeight.getX(source)));
    }
  }
});

test("unmapped bones cannot turn the mesh into static geometry", () => {
  const { scene, knee } = rig();
  const { uuidToNodeId } = extractSkeletonFromScene(scene);
  uuidToNodeId.delete(knee.uuid);
  assert.throws(() => extractRawPartsFromScene(scene, {}, uuidToNodeId), /bone/i);
});

const faults = {
  "missing skeleton": ({ meshes }) => { meshes[0].skeleton = null; },
  "missing bone": ({ skeleton }) => { skeleton.bones[1] = undefined; },
  "unreachable bone": ({ knee }) => knee.removeFromParent(),
  "duplicate bone": ({ skeleton, root }) => { skeleton.bones[1] = root; },
  "missing bind": ({ skeleton }) => skeleton.boneInverses.pop(),
  "nonfinite bind": ({ skeleton }) => { skeleton.boneInverses[0].elements[8] = NaN; },
  "singular bind": ({ meshes }) => meshes[0].bindMatrix.makeScale(1, 0, 1),
  "invalid transform": ({ knee }) => { knee.position.x = Infinity; },
  "missing indices": ({ geo }) => geo.deleteAttribute("skinIndex"),
  "missing weights": ({ geo }) => geo.deleteAttribute("skinWeight"),
  "short indices": ({ geo }) => geo.setAttribute("skinIndex", new THREE.Uint16BufferAttribute([0, 1, 0, 0], 4)),
  "wrong weight stride": ({ geo }) => geo.setAttribute("skinWeight", new THREE.Float32BufferAttribute(new Float32Array(12), 3)),
  "unused out-of-range joint": ({ geo }) => geo.attributes.skinIndex.setW(0, 9),
  "fractional joint": ({ geo }) => geo.attributes.skinIndex.setX(0, 0.5),
  "negative joint": ({ geo }) => geo.attributes.skinIndex.setX(0, -1),
  "nonfinite joint": ({ geo }) => geo.attributes.skinIndex.setW(0, Infinity),
  "unweighted vertex": ({ geo }) => geo.attributes.skinWeight.setXYZW(0, 0, 0, 0, 0),
  "unnormalized weights": ({ geo }) => geo.attributes.skinWeight.setY(0, 0.1),
  "negative weight": ({ geo }) => geo.attributes.skinWeight.setXYZW(0, -0.25, 1.25, 0, 0),
  "nonfinite unused weight": ({ geo }) => geo.attributes.skinWeight.setW(0, NaN),
  "nonfinite position": ({ geo }) => geo.attributes.position.setY(0, NaN),
};

for (const [name, damage] of Object.entries(faults)) {
  test(`reject ${name} before sanitization`, async () => {
    const input = rig(), { geo } = input;
    for (const attr of ["skinIndex", "skinWeight"]) {
      const src = geo.getAttribute(attr);
      geo.setAttribute(attr, new THREE.Float32BufferAttribute(Array.from({ length: 16 },
        (_, i) => src.getComponent(Math.floor(i / 4), i % 4)), 4));
    }
    damage(input);
    await assert.rejects(bridge.extractRawScene(), /skin|bone|bind/i);
  });
}
