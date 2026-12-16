import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import * as THREE from "three";
import { mergeVertices } from "three/addons/utils/BufferGeometryUtils.js";
import { MeshBVH } from "three-mesh-bvh";

const source = readFileSync(new URL("../../crates/t2a-ir/src/design/vehicle.js", import.meta.url), "utf8");
const { buildAsset } = await import("data:text/javascript," + encodeURIComponent(source + "\nexport { buildAsset };"));
const spec = { kind: "vehicle", primary: "#2563bc", accent: "#f6b542", height: 1.8,
  build: "regular", accessory: "none", style: "sports", seed: 1337 };
const identity = new THREE.Matrix4();

function islands({ index, attributes: { position } }) {
  const parent = Array.from({ length: position.count }, (_, i) => i);
  const root = i => parent[i] === i ? i : (parent[i] = root(parent[i]));
  const faces = [];
  for (let i = 0; i < index.count; i += 3) {
    const face = [index.getX(i), index.getX(i + 1), index.getX(i + 2)];
    for (const vertex of face) parent[root(vertex)] = root(face[0]);
    faces.push(face);
  }
  return Array.from(Map.groupBy(faces, face => root(face[0])).values(), group =>
    new THREE.BufferGeometry().setAttribute("position", position).setIndex(group.flat()));
}

function solid({ index, attributes: { position } }) {
  const edges = new Set();
  const triangle = new THREE.Triangle();
  let volume = 0;
  for (let i = 0; i < index.count; i++) {
    const a = index.getX(i), b = index.getX(i % 3 === 2 ? i - 2 : i + 1);
    if (a === b || edges.has(a + ":" + b)) return false;
    edges.add(a + ":" + b);
    if (i % 3 === 0) {
      triangle.setFromAttributeAndIndices(position, a, b, index.getX(i + 2));
      volume += triangle.a.dot(triangle.b.cross(triangle.c)) / 6;
    }
  }
  for (const edge of edges) {
    const [from, to] = edge.split(":");
    if (!edges.has(to + ":" + from)) return false;
  }
  return volume > 0;
}

for (const detailed of [false, true]) {
  const scene = buildAsset(THREE, spec, detailed);
  scene.updateMatrixWorld(true);
  const meshes = new Map();
  function geometry(name) {
    if (!meshes.has(name)) {
      const mesh = scene.getObjectByName(name);
      assert.ok(mesh?.isMesh, name);
      const positions = mesh.geometry.attributes.position.clone().applyMatrix4(mesh.matrixWorld);
      const shape = new THREE.BufferGeometry().setAttribute("position", positions).setIndex(mesh.geometry.index);
      meshes.set(name, mergeVertices(shape, 1e-5));
    }
    return meshes.get(name);
  }

  test((detailed ? "model" : "concept") + " trim and wheel solids meet their supports on every island", () => {
    const failures = [];
    function mounted(name, support, count = 1) {
      const parts = islands(geometry(name));
      assert.equal(parts.length, count, name);
      const base = new MeshBVH(geometry(support), { indirect: true });
      parts.forEach((part, i) => {
        const label = name + "[" + i + "]";
        if (!base.intersectsGeometry(part, identity)) failures.push(label + " detached from " + support);
        if (!solid(part)) failures.push(label + " open or inverted");
      });
    }
    mounted("Mouth", "Nose");
    mounted("TailCove", "Transom");
    mounted("Venturi", "Transom");
    mounted("LightBridge", "TailCove");
    for (const code of ["FL", "FR", "RL", "RR"]) {
      mounted("Brake_" + code, "Hub_" + code);
      mounted("Lock_" + code, "Hub_" + code);
      if (detailed) {
        mounted("Rotor_" + code, "Brake_" + code);
        mounted("Pinstripe_" + code, "Rim_" + code);
        mounted("Center_" + code, "Lock_" + code);
      }
    }
    for (const side of ["_L", "_R"]) {
      mounted("Duct" + side, "Nose");
      mounted("LampWell" + side, "Coachwork");
      mounted("Daylight" + side, "LampWell" + side);
      if (!detailed) continue;
      mounted("HoodVent" + side, "Coachwork");
      for (const name of ["Saber", "Return"]) mounted(name + side, "LampWell" + side);
      for (let i = 0; i < 3; i++) {
        mounted("FinLight" + side + i, "TailCove");
        mounted("Vane" + side + i, "Duct" + side);
      }
    }
    if (detailed) {
      mounted("DeckLouvers", "Coachwork", 5);
      mounted("NoseInlay", "Nose");
      mounted("TailInlay", "TailCove");
      for (let i = 0; i < 4; i++) mounted("Grille_" + i, "Mouth");
    }
    assert.deepEqual(failures, []);
  });

  if (detailed) test("steering clears the body and connects to the dashboard", () => {
    const rim = new MeshBVH(geometry("Steering"));
    for (const name of ["Coachwork", "Cockpit", "Windscreen"]) {
      assert.ok(rim.closestPointToGeometry(geometry(name), identity).distance > 0.01, name);
    }
    assert.ok(rim.intersectsGeometry(geometry("Yoke"), identity));
    const column = new MeshBVH(geometry("Column"));
    for (const name of ["Yoke", "Dashboard"]) assert.ok(column.intersectsGeometry(geometry(name), identity), name);
  });
}
