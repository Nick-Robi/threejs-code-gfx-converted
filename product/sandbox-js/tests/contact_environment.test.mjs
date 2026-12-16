import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import * as THREE from "three";
import { mergeVertices } from "three/addons/utils/BufferGeometryUtils.js";
import { MeshBVH } from "three-mesh-bvh";

const source = readFileSync(new URL("../../crates/t2a-ir/src/design/environment.js", import.meta.url), "utf8");
const { buildAsset } = await import("data:text/javascript," + encodeURIComponent(source + "\nexport { buildAsset };"));
const spec = { kind: "environment", style: "industrial", primary: "#477d58", accent: "#ec9f42",
  seed: 1337, height: 1.8, build: "regular", accessory: "none" };

function checkSash(geometry, name) {
  const shape = new THREE.BufferGeometry().setAttribute("position", geometry.attributes.position).setIndex(geometry.index);
  const { index } = mergeVertices(shape, 1e-5);
  const edges = new Set();
  for (let i = 0; i < index.count; i++) {
    const from = index.getX(i), to = index.getX(i % 3 === 2 ? i - 2 : i + 1);
    const key = from + ":" + to;
    assert.ok(!edges.has(key), name + " reuses a directed edge");
    edges.add(key);
  }
}

function faces(geometry) {
  const result = [];
  for (let i = 0; i < geometry.index.count; i += 3) {
    const triangle = new THREE.Triangle().setFromAttributeAndIndices(geometry.attributes.position,
      ...[0, 1, 2].map(j => geometry.index.getX(i + j)));
    const normal = triangle.getNormal(new THREE.Vector3());
    const box = new THREE.Box3().setFromPoints([triangle.a, triangle.b, triangle.c]);
    result.push({ normal, box, depth: normal.dot(triangle.a) });
  }
  return result;
}

function checkPanels(left, right, label) {
  for (const a of faces(left)) {
    for (const b of faces(right)) {
      if (a.normal.dot(b.normal) < 0.999999 || Math.abs(a.depth - b.depth) > 0.001) continue;
      const extent = a.box.clone().intersect(b.box).getSize(new THREE.Vector3());
      assert.ok(extent.toArray().filter(d => d > 0.001).length < 2, label + " has coincident panel faces");
    }
  }
}

for (const detailed of [false, true]) {
  const level = detailed ? "model" : "concept";
  const scene = buildAsset(THREE, spec, detailed);
  scene.updateMatrixWorld(true);
  function world(name) {
    const mesh = scene.getObjectByName(name);
    assert.ok(mesh?.isMesh, name);
    return mesh.geometry.clone().applyMatrix4(mesh.matrixWorld);
  }

  test(level + " tool chest rests on the bench frame", () => {
    const frame = new MeshBVH(world("BenchFrame"));
    assert.ok(frame.intersectsGeometry(world("ToolChest"), new THREE.Matrix4()), "detached ToolChest");
  });

  test(level + " sash joints and facade panels have distinct faces", () => {
    for (const side of ["West", "East"]) {
      checkSash(world(side + "Sash"), side + "Sash");
      checkPanels(world(side + "Dado"), world("RivetedPiers"), side + "Dado");
    }
    if (!detailed) return;
    for (const part of ["RivetedPiers", "Transom", "WestDado", "EastDado", "WestArch", "EastArch"]) {
      checkPanels(world(part), world("PierCaps"), part);
    }
    for (const part of ["Runway", "SkylightRibs"]) checkPanels(world(part), world("HoistTrack"), part);
  });

  if (detailed) test("loose bricks are individually grounded and separated", () => {
    const { position } = world("FallenBricks").attributes;
    const floor = new THREE.Box3().setFromObject(scene.getObjectByName("T2A_Part_Floor"), true);
    const boxes = [];
    const count = new THREE.BoxGeometry().attributes.position.count;
    assert.equal(position.count % count, 0);
    for (let i = 0; i < position.count; i += count) {
      const box = new THREE.Box3().setFromPoints(Array.from({ length: count }, (_, k) =>
        new THREE.Vector3().fromBufferAttribute(position, i + k)));
      assert.ok(Math.abs(box.min.y - floor.max.y) < 1e-5);
      assert.ok(boxes.every(other => !box.intersectsBox(other)), "stacked brick faces");
      boxes.push(box);
    }
  });
}
