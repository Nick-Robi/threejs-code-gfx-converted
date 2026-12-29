import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import * as THREE from "three";
import { classifyStudioNodes } from "../src/studio_filter.mjs";

const source = readFileSync(new URL("../../crates/t2a-ir/src/design/environment.js", import.meta.url), "utf8");
const { buildAsset } = await import("data:text/javascript," + encodeURIComponent(source + "\nexport { buildAsset };"));
const workshop = Object.freeze({
  kind: "environment", style: "industrial", primary: "#477d58", accent: "#ec9f42",
  seed: 1337, height: 1.8, build: "regular", accessory: "none",
});

function build(detailed, edits = {}) {
  const scene = buildAsset(THREE, Object.freeze({ ...workshop, ...edits }), detailed);
  scene.updateMatrixWorld(true);
  return scene;
}

const concept = build(false), model = build(true);
const vector = () => new THREE.Vector3();
const bounds = node => new THREE.Box3().setFromObject(node, true);
const meshes = node => node.getObjectsByProperty("isMesh", true);
const materials = node => new Set(meshes(node).map(mesh => mesh.material));
const triangles = node => meshes(node).reduce((sum, mesh) => sum + mesh.geometry.index.count / 3, 0);

function named(node, name) {
  const matches = node.getObjectsByProperty("name", name);
  assert.equal(matches.length, 1, "Expected exactly one " + name);
  return matches[0];
}

function near(actual, expected) {
  assert.ok(Math.abs(actual - expected) < 1e-5, actual + " differs from " + expected);
}

function walkTriangles(mesh, visit) {
  const { index, attributes } = mesh.geometry;
  const triangle = new THREE.Triangle();
  assert.ok(index.count > 0 && index.count % 3 === 0 && index.count / 3 <= 20000, mesh.name);
  for (let i = 0; i < index.count; i += 3) {
    const a = index.getX(i), b = index.getX(i + 1), c = index.getX(i + 2);
    triangle.a.fromBufferAttribute(attributes.position, a).applyMatrix4(mesh.matrixWorld);
    triangle.b.fromBufferAttribute(attributes.position, b).applyMatrix4(mesh.matrixWorld);
    triangle.c.fromBufferAttribute(attributes.position, c).applyMatrix4(mesh.matrixWorld);
    visit(triangle, a, b, c);
  }
}

function checkPassage(scene) {
  const slab = named(scene, "T2A_Part_Floor");
  assert.ok(slab.isMesh && slab.parent.name === "T2A_Assembly");
  const floor = bounds(slab), size = floor.getSize(vector());
  near(size.x, 8);
  near(size.z, 6);
  near(floor.min.y, 0);
  assert.ok(size.y >= .25);
  near(slab.position.distanceTo(floor.getCenter(vector())), 0);
  let volume = 0;
  walkTriangles(slab, ({ a, b, c }) => { volume += a.dot(vector().crossVectors(b, c)) / 6; });
  near(volume, size.x * size.y * size.z);
  const path = new THREE.Box3(
    new THREE.Vector3(-.6, floor.max.y + .001, -3),
    new THREE.Vector3(.6, floor.max.y + 2.2, 3),
  );
  for (const mesh of meshes(scene)) {
    if (mesh !== slab) walkTriangles(mesh, triangle => assert.ok(!path.intersectsTriangle(triangle), "Blocked aisle at " + mesh.name));
  }
  for (const x of [-.59, 0, .59]) {
    for (let z = -2.95; z < 3; z += .25) {
      const ray = new THREE.Raycaster(new THREE.Vector3(x, floor.max.y + 1.7, z), new THREE.Vector3(0, -1, 0));
      const [hit] = ray.intersectObject(slab);
      assert.ok(hit && hit.face.normal.y > .999, "Missing upward support at " + [x, z]);
      near(hit.distance, 1.7);
    }
  }
}

for (const [label, scene] of [["concept", concept], ["model", model]]) {
  test(label + " has a solid centred slab and an uninterrupted 1.2 by 2.2 metre aisle", () => checkPassage(scene));

  test(label + " keeps every prop on or above the slab", () => {
    const slab = named(scene, "T2A_Part_Floor"), surface = bounds(slab).max.y;
    const sunk = meshes(scene).filter(mesh => mesh !== slab && bounds(mesh).min.y < surface - 1e-5);
    assert.deepEqual(sunk.map(mesh => mesh.name), [], "Geometry penetrates the walking surface");
  });

  test(label + " keeps tube diameters in metres within the workshop footprint", () => {
    const diameter = bounds(named(scene, "ReliefPipe")).getSize(vector()).z;
    near(diameter, .162);
    const hall = bounds(scene);
    near(hall.min.x, -4);
    near(hall.max.x, 4);
    near(hall.min.z, -3);
    near(hall.max.z, 3);
    assert.ok(hall.max.y > 4 && hall.max.y < 5);
  });

  test(label + " preserves authored nodes in one visible assembly", () => {
    assert.ok(scene.isScene);
    assert.equal(scene.children.length, 1);
    const root = named(scene, "T2A_Assembly");
    assert.ok(root.isGroup && root.parent === scene);
    const names = new Set();
    root.traverse(node => {
      assert.ok(node.visible && (node.isGroup || node.isMesh));
      assert.match(node.name, /^[a-zA-Z][a-zA-Z0-9_]*$/);
      assert.ok(!names.has(node.name), node.name);
      names.add(node.name);
      assert.ok(node.matrixWorld.elements.every(Number.isFinite));
      assert.ok(node.matrixWorld.determinant() > 0 && node.scale.toArray().every(axis => axis > 0));
    });
    assert.ok(meshes(scene).length <= 96);
    assert.ok(triangles(scene) < 35000);
  });

  test(label + " has finite, oriented geometry and nonzero UV area on every triangle", () => {
    for (const mesh of meshes(scene)) {
      const { position, normal, uv } = mesh.geometry.attributes;
      for (const attr of [position, normal, uv]) {
        assert.equal(attr.count, position.count);
        assert.ok(attr.array.every(Number.isFinite), mesh.name);
      }
      assert.equal(uv.itemSize, 2);
      const axis = vector(), average = vector(), unit = vector();
      const rotation = new THREE.Matrix3().getNormalMatrix(mesh.matrixWorld);
      for (let i = 0; i < normal.count; i++) near(unit.fromBufferAttribute(normal, i).length(), 1);
      walkTriangles(mesh, (face, a, b, c) => {
        const area = (uv.getX(b) - uv.getX(a)) * (uv.getY(c) - uv.getY(a))
          - (uv.getX(c) - uv.getX(a)) * (uv.getY(b) - uv.getY(a));
        assert.ok(Math.abs(area) > 1e-9 && face.getArea() > 1e-9, mesh.name);
        average.fromBufferAttribute(normal, a).add(unit.fromBufferAttribute(normal, b)).add(unit.fromBufferAttribute(normal, c));
        assert.ok(face.getNormal(axis).dot(average.applyNormalMatrix(rotation)) > 0, mesh.name);
      });
    }
  });
}

test("door closes across the threshold and reopens around the hinge without moving the jamb", () => {
  for (const scene of [build(false), build(true)]) {
    const door = named(scene, "T2A_Part_Door"), leaf = named(door, "DoorLeaf");
    const hinge = named(door, "HingeBarrels"), frame = named(scene, "RivetedPiers");
    const pivot = door.getWorldPosition(vector()), open = door.rotation.y;
    const fixed = frame.matrixWorld.clone(), tip = named(door, "Latch").getWorldPosition(vector());
    assert.ok(door.isGroup && open < -Math.PI / 2);
    near(pivot.y, bounds(named(scene, "T2A_Part_Floor")).max.y);
    assert.ok(bounds(leaf).max.x < -.6);
    for (const angle of [open, open / 2, 0]) {
      door.rotation.y = angle;
      scene.updateMatrixWorld(true);
      const barrel = bounds(hinge).getCenter(vector());
      near(barrel.x, pivot.x);
      near(barrel.z, pivot.z);
      near(named(door, "Latch").getWorldPosition(vector()).distanceTo(pivot), tip.distanceTo(pivot));
      assert.ok(frame.matrixWorld.equals(fixed));
    }
    const closed = bounds(leaf);
    near(closed.min.x - pivot.x, .01);
    assert.ok(closed.min.x < -.7 && closed.max.x > .7 && closed.max.y - pivot.y > 2.25);
    const ray = new THREE.Raycaster(new THREE.Vector3(0, pivot.y + 1.6, 2), new THREE.Vector3(0, 0, -1));
    assert.ok(ray.intersectObject(leaf).length > 0);
    door.rotation.y = open;
    scene.updateMatrixWorld(true);
    assert.equal(ray.intersectObject(leaf).length, 0);
  }
});

test("the pump axle, crank pin, valve and tool drawer can be edited independently", () => {
  const scene = build(true), rotor = named(scene, "T2A_Part_Flywheel");
  const rod = named(scene, "T2A_Part_ConnectingRod"), valve = named(scene, "T2A_Part_Valve");
  const tray = named(scene, "T2A_Part_Drawer"), vice = named(scene, "BenchVice");
  const fixed = [rod, vice, named(scene, "PressureVessel")].map(n => n.matrixWorld.clone());
  const center = rotor.getWorldPosition(vector()), marker = named(rotor, "Eccentric");
  near(center.distanceTo(bounds(named(rotor, "FlywheelRim")).getCenter(vector())), 0);
  near(valve.getWorldPosition(vector()).distanceTo(bounds(named(valve, "Handwheel")).getCenter(vector())), 0);
  const before = marker.getWorldPosition(vector()), sockets = named(tray, "LooseSockets").getWorldPosition(vector());
  rotor.rotation.z = Math.PI / 2;
  valve.rotation.z = .42;
  tray.position.z -= .24;
  scene.updateMatrixWorld(true);
  const after = marker.getWorldPosition(vector());
  assert.ok(before.distanceTo(after) > .1);
  near(after.distanceTo(center), before.distanceTo(center));
  near(named(tray, "LooseSockets").getWorldPosition(vector()).distanceTo(sockets), .24);
  [rod, vice, named(scene, "PressureVessel")].forEach((node, i) => assert.ok(fixed[i].equals(node.matrixWorld)));
});

function range(texture, channel) {
  let low = 255, high = 0;
  const { data } = texture.image;
  for (let i = channel; i < data.length; i += 4) {
    low = Math.min(low, data[i]);
    high = Math.max(high, data[i]);
  }
  return high - low;
}

test("shared PBR surfaces use sRGB albedo and linear packed roughness and metalness", () => {
  for (const scene of [concept, model]) {
    const palette = materials(scene);
    assert.ok(palette.size >= 5 && palette.size <= 8);
    assert.equal(palette.size, new Set([...palette].map(mat => mat.name)).size);
    assert.equal(named(scene, "DoorLeaf").material, named(scene, "PressureVessel").material);
    for (const mat of palette) {
      assert.ok(mat.isMeshStandardMaterial && mat.map.isDataTexture && mat.roughnessMap.isDataTexture);
      assert.equal(mat.map.colorSpace, THREE.SRGBColorSpace);
      assert.equal(mat.roughnessMap.colorSpace, THREE.NoColorSpace);
      assert.equal(mat.roughnessMap, mat.metalnessMap);
      assert.ok(mat.roughness > 0 && mat.roughness <= 1 && mat.metalness >= 0 && mat.metalness <= 1);
      assert.ok(range(mat.map, 1) >= 10 && range(mat.roughnessMap, 1) >= 25, mat.name);
      if (scene === model) {
        assert.ok(mat.normalMap.isDataTexture && range(mat.normalMap, 0) >= 5);
        assert.equal(mat.normalMap.colorSpace, THREE.NoColorSpace);
        if (mat.metalness) assert.ok(range(mat.metalnessMap, 2) > 100);
      }
    }
  }
  assert.ok(range(named(model, "T2A_Part_Floor").material.roughnessMap, 1) > 150);
});

test("extra construction and surface wear preserve the concept proportions", () => {
  assert.ok(triangles(model) > 3 * triangles(concept));
  for (const name of ["T2A_Part_Floor", "DoorLeaf", "FlywheelRim", "PressureVessel"]) {
    const draft = named(concept, name), detail = named(model, name);
    near(bounds(draft).getCenter(vector()).distanceTo(bounds(detail).getCenter(vector())), 0);
    assert.ok(detail.material.map.image.width >= draft.material.map.image.width * 4);
    assert.ok(!draft.material.normalMap && detail.material.normalMap);
  }
  for (const name of ["HangingIvy", "LooseFlex", "T2A_Part_Drawer", "CoiledHose", "HoseCoupler"]) {
    assert.ok(named(model, name).visible);
    assert.equal(concept.getObjectByName(name), undefined);
  }
  for (const name of ["CoiledHose", "HoseCoupler"]) near(bounds(named(model, name)).min.y, bounds(named(model, "T2A_Part_Floor")).max.y);
});

function fingerprint(scene) {
  const hash = createHash("sha256");
  scene.traverse(node => {
    hash.update(JSON.stringify([node.name, node.parent?.name, node.matrixWorld.elements, node.material?.name]));
    if (node.isMesh) {
      hash.update(node.geometry.index.array);
      for (const attr of Object.values(node.geometry.attributes)) hash.update(attr.array);
    }
  });
  for (const material of materials(scene)) {
    hash.update(JSON.stringify([material.roughness, material.metalness]));
    for (const tex of [material.map, material.roughnessMap, material.normalMap]) if (tex) hash.update(tex.image.data);
  }
  return hash.digest("hex");
}

test("replay ignores character measurements and UUIDs while palette and seed affect the asset", () => {
  const digest = fingerprint(model);
  assert.equal(digest, fingerprint(build(true)));
  assert.equal(digest, fingerprint(build(true, { height: 2.3, build: "broad" })));
  assert.notEqual(digest, fingerprint(build(true, { seed: 1338 })));
  const edited = build(true, { primary: "#af564c", accent: "#4763ef" });
  for (const name of ["DoorLeaf", "Bay07"]) {
    const pixels = scene => named(scene, name).material.map.image.data;
    assert.ok(pixels(model).some((v, i) => v !== pixels(edited)[i]), name);
  }
});

test("the native sandbox retains floor, hinge, part parents, materials and UVs", async () => {
  globalThis.window = globalThis;
  globalThis.HTMLCanvasElement = class {};
  globalThis.__T2A_VENDOR__ = { three: THREE };
  const { extractHarnessSceneSnapshot } = await import("../src/snapshot.mjs");
  const { extractSkeletonFromScene } = await import("../src/skeleton_extract.mjs");
  const { extractRawPartsFromScene } = await import("../src/scene_extract.mjs");
  for (const scene of [concept, model]) {
    const context = { THREE, scene, nodeMap: new Map(), config: {}, lastDrawCalls: 0 };
    const { nodes } = extractHarnessSceneSnapshot(context, 0);
    const { assetNodeIds, excludedNodeIds } = classifyStudioNodes(nodes);
    assert.deepEqual(excludedNodeIds, []);
    const options = { assetNodeIds: new Set(assetNodeIds.map(id => context.nodeMap.get(id).uuid)) };
    const { skeleton, uuidToNodeId } = extractSkeletonFromScene(scene, options);
    const node = name => skeleton.nodes.find(item => item.name === name);
    assert.equal(node("T2A_Part_Floor").parentId, node("T2A_Assembly").id);
    assert.equal(node("DoorLeaf").parentId, node("T2A_Part_Door").id);
    const pivot = named(scene, "T2A_Part_Door").getWorldPosition(vector());
    near(vector().fromArray(node("T2A_Part_Door").pivotOrigin).distanceTo(pivot), 0);
    const { parts } = extractRawPartsFromScene(scene, options, uuidToNodeId);
    assert.equal(parts.length, meshes(scene).length);
    for (const part of parts) {
      const sourceMesh = named(scene, part.name);
      assert.equal(part.material, sourceMesh.material);
      assert.ok(part.worldMatrix.equals(sourceMesh.matrixWorld));
      assert.deepEqual(part.geometry.attributes.uv.array, sourceMesh.geometry.attributes.uv.array);
    }
  }
});

test("removing the floor invalidates the route even with all fixtures present", () => {
  const scene = build(false);
  named(scene, "T2A_Part_Floor").removeFromParent();
  assert.throws(() => checkPassage(scene), /Expected exactly one T2A_Part_Floor/);
});

const pointKey = p => p.toArray().map(coordinate => Math.round(coordinate * 1e5)).join(",");

function covered(source, target) {
  const center = source.face.getMidpoint(vector());
  for (const corner of [center, source.face.a, source.face.b, source.face.c]) {
    const probe = center.clone().lerp(corner, .6);
    if (Math.abs(target.plane.distanceToPoint(probe)) < .001 && target.face.containsPoint(probe)) return true;
  }
  return false;
}

for (const [label, scene] of [["concept", concept], ["model", model]]) {
  test(label + " does not weld three or more faces onto a common edge", () => {
    for (const mesh of meshes(scene)) {
      const edges = new Set();
      walkTriangles(mesh, face => {
        const keys = [face.a, face.b, face.c].map(pointKey);
        for (let i = 0; i < 3; i++) {
          const edge = keys[i] + "/" + keys[(i + 1) % 3];
          assert.ok(!edges.has(edge), mesh.name + " repeats oriented edge " + edge);
          edges.add(edge);
        }
      });
    }
  });

  test(label + " separates overlapping faces within one millimetre", () => {
    const faces = [], overlaps = new Set();
    for (const mesh of meshes(scene)) {
      walkTriangles(mesh, triangle => {
        const face = triangle.clone(), corners = [face.a, face.b, face.c];
        const box = new THREE.Box3().setFromPoints(corners).expandByScalar(.0005);
        faces.push({ face, mesh, box, corners: corners.map(pointKey), plane: face.getPlane(new THREE.Plane()) });
      });
    }
    faces.sort((a, b) => a.box.min.x - b.box.min.x);
    for (let i = 0; i < faces.length; i++) {
      const a = faces[i];
      for (let j = i + 1; j < faces.length && faces[j].box.min.x <= a.box.max.x; j++) {
        const b = faces[j];
        if (!a.box.intersectsBox(b.box) || a.plane.normal.dot(b.plane.normal) < .999) continue;
        if (a.mesh === b.mesh && a.corners.some(key => b.corners.includes(key))) continue;
        if (covered(a, b) || covered(b, a)) overlaps.add([a.mesh.name, b.mesh.name].sort().join(" / "));
      }
    }
    assert.deepEqual([...overlaps], []);
  });

  test(label + " rests the tool chest on the bench shelf", () => {
    const chest = bounds(named(scene, "ToolChest"));
    const ray = new THREE.Raycaster(chest.getCenter(vector()), new THREE.Vector3(0, -1, 0));
    const [support] = ray.intersectObject(named(scene, "BenchFrame"));
    assert.ok(support);
    near(support.point.y, chest.min.y);
  });
}
