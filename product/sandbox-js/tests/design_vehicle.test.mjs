import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import * as THREE from "three";

const source = readFileSync(new URL("../../crates/t2a-ir/src/design/vehicle.js", import.meta.url), "utf8");
const { buildAsset } = await import("data:text/javascript," + encodeURIComponent(source + "\nexport { buildAsset };"));
const spec = Object.freeze({
  kind: "vehicle", style: "sports", primary: "#1163de", accent: "#ffad33",
  seed: 4217, height: 1.8, build: "regular", accessory: "none",
});
const wheelNames = ["FL", "FR", "RL", "RR"].map(code => "T2A_Part_Wheel_" + code);
const bodyNames = ["Coachwork", "Nose", "Transom", "Haunch_L", "Haunch_R", "Wheelhouse_L", "Wheelhouse_R", "Belly"];
const vector = () => new THREE.Vector3();
const bounds = node => new THREE.Box3().setFromObject(node, true);
const build = (detailed, design = spec) => buildAsset(THREE, design, detailed);

function closeTo(a, b, label) {
  assert.ok(Math.abs(a - b) < 1e-5, label + " " + a + " vs " + b);
}

function meshes(scene) {
  const result = [];
  scene.traverse(node => { if (node.isMesh) result.push(node); });
  return result;
}

function verifyWheels(scene) {
  assert.ok(scene.isScene);
  assert.equal(scene.children.length, 1);
  const [root] = scene.children;
  assert.ok(root.isGroup);
  assert.equal(root.name, "T2A_Assembly");
  const wheels = root.children.filter(node => node.name.startsWith("T2A_Part_"));
  assert.deepEqual(wheels.map(node => node.name).sort(), wheelNames, "four sibling wheel groups");
  const names = new Set();
  root.traverse(node => {
    assert.match(node.name, /^[A-Za-z][A-Za-z_0-9]*$/);
    assert.ok(!names.has(node.name), node.name);
    names.add(node.name);
    assert.ok(node.visible && node.scale.toArray().every(n => n > 0));
  });
  scene.updateMatrixWorld(true);
  for (const wheel of wheels) {
    assert.ok(wheel.isGroup && wheel.parent === root);
    const code = wheel.name.slice(-2);
    const tire = wheel.getObjectByName("Tire_" + code);
    const rim = wheel.getObjectByName("Rim_" + code);
    const spokes = wheel.getObjectByName("Spoke_" + code);
    assert.ok(tire?.isMesh && rim?.isMesh && spokes?.isMesh, wheel.name);
    const center = wheel.getWorldPosition(vector());
    assert.ok(code[1] === "L" ? center.x < -0.7 : center.x > 0.7);
    assert.ok(code[0] === "F" ? center.z < -1.1 : center.z > 1.1);
    assert.ok(wheel.quaternion.equals(new THREE.Quaternion()));
    for (const node of [wheel, tire, rim]) {
      closeTo(bounds(node).getCenter(vector()).distanceTo(center), 0, node.name);
    }
    const extent = bounds(tire).getSize(vector());
    assert.ok(extent.y > 0.64 && extent.y < 0.8 && extent.x < extent.y * 0.5);
    closeTo(extent.y, extent.z, "X axle");
    closeTo(bounds(wheel).min.y, 0, "tire contact");
    const side = Math.sign(center.x);
    const fender = root.getObjectByName("Haunch_" + code[1]);
    const ray = new THREE.Raycaster();
    for (let i = 0; i <= 24; i++) {
      const angle = i * Math.PI / 24;
      const p = vector().set(1.4 * side, center.y + 0.36 * Math.sin(angle), center.z + 0.36 * Math.cos(angle));
      ray.set(p, vector().set(-side, 0, 0));
      assert.equal(ray.intersectObject(fender).length, 0, "clear wheel opening " + code);
    }
    const probe = vector().fromBufferAttribute(spokes.geometry.attributes.position, 0);
    const before = spokes.localToWorld(probe.clone());
    const staticMeshes = meshes(scene).filter(obj => !wheel.getObjectByName(obj.name));
    const matrices = staticMeshes.map(obj => obj.matrixWorld.clone());
    wheel.rotateX(Math.PI / 2);
    scene.updateMatrixWorld(true);
    const after = spokes.localToWorld(probe.clone());
    const expected = before.clone().sub(center).applyAxisAngle(vector().set(1, 0, 0), Math.PI / 2).add(center);
    assert.ok(before.distanceTo(after) > 0.03);
    closeTo(after.distanceTo(expected), 0, "spoke rotation");
    closeTo(bounds(wheel).getCenter(vector()).distanceTo(center), 0, "fixed pivot");
    staticMeshes.forEach((obj, i) => assert.ok(obj.matrixWorld.equals(matrices[i]), obj.name));
    wheel.quaternion.identity();
    scene.updateMatrixWorld(true);
  }
}

function verifyShell(scene) {
  scene.updateMatrixWorld(true);
  const edges = new Map();
  let volume = 0;
  for (const name of bodyNames) {
    const mesh = scene.getObjectByName(name);
    const { index, attributes } = mesh.geometry;
    const point = i => vector().fromBufferAttribute(attributes.position, index.getX(i)).applyMatrix4(mesh.matrixWorld);
    for (let i = 0; i < index.count; i += 3) {
      const face = [point(i), point(i + 1), point(i + 2)];
      const keys = face.map(p => p.toArray().map(x => Math.round(x * 1e5)).join(","));
      for (let j = 0; j < 3; j++) {
        const a = keys[j], b = keys[(j + 1) % 3];
        const edge = a < b ? a + "|" + b : b + "|" + a;
        const record = edges.get(edge) ?? { count: 0, balance: 0 };
        record.count++;
        record.balance += a < b ? 1 : -1;
        edges.set(edge, record);
      }
      volume += face[0].dot(face[1].cross(face[2])) / 6;
    }
  }
  const open = [...edges].filter(([, edge]) => edge.count !== 2 || edge.balance !== 0);
  assert.equal(open.length, 0, "unmatched body edges " + JSON.stringify(open.slice(0, 2)));
  assert.ok(volume > 2 && volume < 7, "outward shell in cubic metres");
}

function verifyTriangles(mesh) {
  const { index, attributes: { position, normal, uv } } = mesh.geometry;
  assert.ok(index && index.count > 0 && index.count % 3 === 0);
  assert.equal(position.count, normal.count);
  assert.equal(position.count, uv.count);
  assert.ok(position.array.every(Number.isFinite));
  assert.ok(uv.array.every(t => t >= 0 && t <= 1));
  const a = vector(), b = vector(), c = vector(), n = vector(), corner = vector();
  for (let i = 0; i < index.count; i += 3) {
    const j = index.getX(i), k = index.getX(i + 1), l = index.getX(i + 2);
    const label = mesh.name + " triangle " + i / 3;
    a.fromBufferAttribute(position, j);
    b.fromBufferAttribute(position, k).sub(a);
    c.fromBufferAttribute(position, l).sub(a);
    const face = b.cross(c);
    assert.ok(face.lengthSq() > 1e-20, label + " area");
    const determinant = (uv.getX(k) - uv.getX(j)) * (uv.getY(l) - uv.getY(j))
      - (uv.getY(k) - uv.getY(j)) * (uv.getX(l) - uv.getX(j));
    assert.ok(Math.abs(determinant) > 1e-10, label + " UV area");
    n.setScalar(0);
    for (const vertex of [j, k, l]) {
      corner.fromBufferAttribute(normal, vertex);
      closeTo(corner.length(), 1, label + " normal");
      n.add(corner);
    }
    assert.ok(face.dot(n) > 0, label + " winding");
  }
}

for (const detailed of [false, true]) {
  const mode = detailed ? "model" : "concept";
  test(mode + " has independent centered wheels at metre scale", () => {
    const scene = build(detailed);
    verifyWheels(scene);
    const size = bounds(scene).getSize(vector());
    assert.ok(size.x > 1.8 && size.x < 2.4 && size.y > 1.1 && size.y < 1.4 && size.z > 4.1 && size.z < 4.9);
    assert.deepEqual(bounds(build(detailed, { ...spec, height: 2.14 })), bounds(scene));
  });

  test(mode + " has a closed, outward-facing shell around the arches", () => verifyShell(build(detailed)));

  test(mode + " triangles have finite positions, normals and usable UVs", () => {
    meshes(build(detailed)).forEach(verifyTriangles);
  });

  test(mode + " shares textured PBR surfaces and honors the palette", () => {
    const palette = { ...spec, primary: "#cc462b", accent: "#29d3e2" };
    const scene = build(detailed, palette);
    const materials = new Set(meshes(scene).map(node => node.material));
    assert.ok(materials.size <= 8);
    for (const mat of materials) {
      assert.ok(mat.isMeshStandardMaterial && mat.name);
      assert.ok(mat.metalness >= 0 && mat.metalness <= 1 && mat.roughness > 0 && mat.roughness <= 1);
      assert.equal(mat.map.colorSpace, THREE.SRGBColorSpace);
      assert.equal(mat.roughnessMap.colorSpace, THREE.NoColorSpace);
      for (const [map, channel] of [[mat.map, 0], [mat.roughnessMap, 1]]) {
        assert.ok(map.isDataTexture && map.version > 0);
        const { data, width, height } = map.image;
        assert.equal(data.length, width * height * 4);
        assert.ok(data.some((value, i) => i % 4 === channel && value !== data[channel]), mat.name);
      }
    }
    const finish = name => scene.getObjectByName(name).material;
    assert.equal(finish("Coachwork").color.getHexString(), palette.primary.slice(1));
    assert.equal(finish("Lock_FL").color.getHexString(), palette.accent.slice(1));
    assert.equal(finish("Coachwork"), finish("Roof"));
    assert.equal(finish("Tire_FL"), finish("Tire_RR"));
    assert.equal(finish("Rim_FR"), finish("Rim_RL"));
    assert.ok(finish("Daylight_L").emissive.b > 0.5 && finish("LightBridge").emissive.r > 0.5);
  });
}

function digest(scene) {
  const hash = createHash("sha256");
  scene.updateMatrixWorld(true);
  for (const { name, geometry, material, matrixWorld } of meshes(scene)) {
    hash.update(JSON.stringify([name, matrixWorld.elements, material.name, material.color, material.roughness]));
    hash.update(geometry.index.array);
    for (const attribute of Object.values(geometry.attributes)) hash.update(attribute.array);
    hash.update(material.map.image.data);
    hash.update(material.roughnessMap.image.data);
  }
  return hash.digest("hex");
}

test("identical specs replay geometry, transforms and surface grain without UUIDs", () => {
  const original = digest(build(true));
  assert.equal(digest(build(true)), original);
  assert.notEqual(digest(build(true, { ...spec, seed: spec.seed + 1 })), original);
});

test("detail adds sculpted trim, tread, cockpit and lamp optics within the mesh budget", () => {
  const draft = build(false), model = build(true);
  const triangles = scene => meshes(scene).reduce((sum, m) => sum + m.geometry.index.count / 3, 0);
  assert.ok(triangles(draft) < 15000);
  assert.ok(triangles(model) > 2 * triangles(draft) && triangles(model) < 45000);
  assert.ok(meshes(model).every(m => m.geometry.index.count / 3 < 20000));
  for (const name of ["MirrorLens_R", "Saber_L", "DeckLouvers", "Steering", "Fork_FL", "SideScoop_L", "Ducktail"]) {
    assert.equal(draft.getObjectByName(name), undefined);
    assert.ok(model.getObjectByName(name)?.isMesh, name);
  }
  const paint = scene => scene.getObjectByName("Coachwork").material;
  assert.ok(paint(model).roughness < paint(draft).roughness);
  assert.ok(paint(model).map.image.width > paint(draft).map.image.width);
  assert.equal(paint(model).color.getHexString(), spec.primary.slice(1));
  const profile = scene => {
    const pos = scene.getObjectByName("Tire_FL").geometry.attributes.position;
    const depths = new Set();
    for (let i = 0; i < pos.count; i++) {
      depths.add(Math.round(1000 * Math.hypot(pos.getY(i), pos.getZ(i))));
    }
    return depths.size;
  };
  assert.ok(profile(model) > 2 * profile(draft));
});

test("sandbox extraction retains wheel pivots, named meshes and source UVs", async () => {
  globalThis.window = globalThis;
  globalThis.HTMLCanvasElement = class {};
  globalThis.__T2A_VENDOR__ = { three: THREE };
  const { extractSkeletonFromScene } = await import("../src/skeleton_extract.mjs");
  const { extractRawPartsFromScene } = await import("../src/scene_extract.mjs");
  const scene = build(true);
  const { skeleton, uuidToNodeId } = extractSkeletonFromScene(scene);
  const { parts } = extractRawPartsFromScene(scene, {}, uuidToNodeId);
  const nodes = new Map(skeleton.nodes.map(node => [node.name, node]));
  const root = nodes.get("T2A_Assembly");
  assert.equal(parts.length, meshes(scene).length);
  for (const name of wheelNames) {
    const wheel = nodes.get(name);
    assert.equal(wheel.parentId, root.id);
    assert.deepEqual(wheel.localTransform.position, scene.getObjectByName(name).position.toArray());
    assert.ok(wheel.determinant > 0);
    const tire = "Tire_" + name.slice(-2);
    assert.equal(nodes.get(tire).parentId, wheel.id);
    const part = parts.find(candidate => candidate.name === tire);
    assert.equal(part.sourceNodeId, scene.getObjectByName(tire).uuid);
    assert.deepEqual(nodes.get(tire).meshIds, [part.sourceNodeId]);
    assert.equal(uuidToNodeId.get(part.sourceNodeId), nodes.get(tire).id);
    assert.deepEqual(part.geometry.attributes.uv.array, scene.getObjectByName(tire).geometry.attributes.uv.array);
  }
});

test("an independently moved floor panel breaks shell closure", () => {
  const scene = build(false);
  verifyShell(scene);
  scene.getObjectByName("Belly").position.x += 0.1;
  assert.throws(() => verifyShell(scene), /unmatched body edges/);
});
