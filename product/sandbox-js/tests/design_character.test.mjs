import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import * as THREE from "three";

const source = ["character", "wardrobe"].map(name => readFileSync(
  new URL("../../crates/t2a-ir/src/design/" + name + ".js", import.meta.url), "utf8",
)).join("\n");
const moduleBytes = Buffer.from(source + "\nexport { buildAsset };");
const { buildAsset } = await import("data:text/javascript;base64," + moduleBytes.toString("base64"));
const explorer = {
  kind: "character", style: "explorer", build: "slim", height: 1.96, accessory: "backpack",
  primary: "#147e80", accent: "#edab4b", seed: 1337,
};
const pilot = { ...explorer, style: "pilot", build: "broad", height: 1.58, accessory: "hat", primary: "#b83532" };
const backpack = {
  kind: "prop", style: "backpack", accessory: "backpack", build: "regular", height: 1.8,
  primary: "#e47627", accent: "#283947", seed: 1337,
};
const hat = { ...backpack, style: "hat", accessory: "hat" };
const make = (spec, detailed = true) => buildAsset(THREE, spec, detailed);
const point = () => new THREE.Vector3();
const bounds = obj => new THREE.Box3().setFromObject(obj, true);
const named = (scene, name) => {
  const node = scene.getObjectByName(name);
  assert.ok(node, name);
  return node;
};

function checkClosedSurface(mesh, position, indices) {
  const welded = new Map(), edges = new Map();
  const ids = Array.from({ length: position.count }, (_, i) => {
    const key = [position.getX(i), position.getY(i), position.getZ(i)].map(x => Math.round(x * 1e6)).join(",");
    if (!welded.has(key)) welded.set(key, i);
    return welded.get(key);
  });
  for (let i = 0; i < indices.length; i += 3) {
    for (let k = 0; k < 3; k++) {
      const a = ids[indices[i + k]], b = ids[indices[i + (k + 1) % 3]];
      assert.notEqual(a, b);
      const key = Math.min(a, b) * position.count + Math.max(a, b);
      const [count, sum] = edges.get(key) || [0, 0];
      edges.set(key, [count + 1, sum + (a < b ? 1 : -1)]);
    }
  }
  for (const [count, sum] of edges.values()) {
    assert.equal(count, 2, mesh.name + " edge incidence after joining UV splits");
    assert.equal(sum, 0, mesh.name + " shared edge winding");
  }
}

function contactFaces(mesh) {
  const { index, attributes } = mesh.geometry;
  const corners = Array.from({ length: attributes.position.count }, (_, i) =>
    point().fromBufferAttribute(attributes.position, i).applyMatrix4(mesh.matrixWorld));
  const faces = [];
  for (let i = 0; i < index.count; i += 3) {
    const vertices = [0, 1, 2].map(k => corners[index.getX(i + k)]);
    const tri = new THREE.Triangle(...vertices);
    const center = tri.getMidpoint(point());
    faces.push({
      vertices, tri, normal: tri.getNormal(point()), box: new THREE.Box3().setFromPoints(vertices),
      samples: [center, ...vertices.map(v => center.clone().lerp(v, 0.6))],
    });
  }
  return faces;
}

function checkClearance(scene) {
  const faces = new Map();
  function separate(name, other) {
    for (const id of [name, other]) {
      if (!faces.has(id)) faces.set(id, contactFaces(named(scene, id)));
    }
    const epsilon = 0.001, delta = point();
    for (const a of faces.get(name)) {
      const near = a.box.clone().expandByScalar(epsilon);
      for (const b of faces.get(other)) {
        if (a === b || !near.intersectsBox(b.box) || a.normal.dot(b.normal) < 0.999) continue;
        if (name === other && a.vertices.some(v => b.vertices.some(u => v.distanceToSquared(u) < 1e-10))) continue;
        const hits = (from, to) => from.samples.some(p =>
          Math.abs(delta.subVectors(p, to.tri.a).dot(to.normal)) < epsilon && to.tri.containsPoint(p));
        assert.ok(!hits(a, b) && !hits(b, a), "coplanar overlay on " + name + " and " + other);
      }
    }
  }
  if (scene.getObjectByName("T2A_Part_Hat")) separate("OfficerCap_shell", "OfficerCap_trim");
  if (scene.getObjectByName("T2A_Part_Backpack")) {
    separate("Compression_trim", "Compression_ink");
    separate("Compression_trim", "Harness_twill");
  }
  if (!scene.getObjectByName("Hips")) return;
  separate("Portrait_ink", "Portrait_ink");
  if (scene.getObjectByName("Portrait_leather")) separate("Portrait_ink", "Portrait_leather");
  for (const side of ["Left", "Right"]) {
    separate(side + "Gaiter_leather", side + "Gaiter_trim");
    if (scene.getObjectByName(side + "Cargo_shell")) {
      separate(side + "Cargo_shell", side + "Cargo_ink");
      separate(side + "Boot_ink", side + "Boot_ivory");
    }
  }
}

function readScene(scene) {
  assert.ok(scene.isScene);
  assert.equal(scene.children.length, 1);
  const assembly = scene.children[0];
  assert.ok(assembly.isGroup && assembly.name === "T2A_Assembly");
  const names = new Set(), materials = new Set(), meshes = [], bones = [];
  let triangles = 0;
  assembly.traverse(node => {
    assert.ok(node.visible && node.name && !names.has(node.name), node.name);
    names.add(node.name);
    assert.deepEqual(node.scale.toArray(), [1, 1, 1]);
    assert.ok(node.matrixWorld.determinant() > 0);
    if (node.isBone) bones.push(node);
    if (!node.isMesh) return;
    meshes.push(node);
    materials.add(node.material);
    const { position, normal, uv } = node.geometry.attributes;
    assert.equal(position.count, normal.count);
    assert.equal(uv.count, position.count);
    assert.equal(uv.itemSize, 2);
    assert.ok(position.array.every(Number.isFinite) && normal.array.every(Number.isFinite));
    assert.ok(uv.array.every(v => v >= 0 && v <= 1));
    const indices = node.geometry.index.array;
    assert.ok(indices.length > 0 && indices.length % 3 === 0);
    checkClosedSurface(node, position, indices);
    triangles += indices.length / 3;
    const a = point(), b = point(), c = point();
    let volume = 0;
    for (let i = 0; i < indices.length; i += 3) {
      const p = indices[i], q = indices[i + 1], r = indices[i + 2];
      a.fromBufferAttribute(position, p);
      b.fromBufferAttribute(position, q).sub(a);
      c.fromBufferAttribute(position, r).sub(a);
      const cross = b.cross(c);
      assert.ok(cross.length() > 2e-12, node.name + " collapsed triangle");
      volume += cross.dot(a) / 6;
      const du = (uv.getX(q) - uv.getX(p)) * (uv.getY(r) - uv.getY(p));
      const dv = (uv.getY(q) - uv.getY(p)) * (uv.getX(r) - uv.getX(p));
      assert.ok(du - dv > 1e-9, node.name + " mirrored or collapsed UV");
    }
    assert.ok(volume > 0, node.name + " inward winding");
    for (let i = 0; i < normal.count; i++) {
      assert.ok(Math.abs(a.fromBufferAttribute(normal, i).length() - 1) < 1e-5);
    }
  });
  assert.ok(meshes.length && triangles < 40000);
  checkClearance(scene);
  assert.ok(materials.size >= 4 && materials.size <= 8);
  for (const material of materials) {
    assert.ok(material.isMeshStandardMaterial);
    assert.equal(material.map.colorSpace, THREE.SRGBColorSpace);
    assert.equal(material.normalMap.colorSpace, THREE.NoColorSpace);
    assert.equal(material.roughnessMap.colorSpace, THREE.NoColorSpace);
    assert.equal(material.metalnessMap.colorSpace, THREE.NoColorSpace);
    for (const [map, channel] of [[material.map, 0], [material.normalMap, 1], [material.roughnessMap, 1]]) {
      assert.ok(map.isDataTexture && map.image.data.some((v, i) => i % 4 === channel && v !== map.image.data[channel]));
      assert.equal(map.image.data.length, map.image.width * map.image.height * 4);
    }
  }
  return { meshes, bones, materials, triangles };
}

function checkSkin(scene, { bones, meshes }) {
  const skeleton = meshes[0].skeleton;
  const used = new Set();
  assert.equal(new Set(skeleton.bones).size, bones.length);
  assert.equal(bones.filter(b => !b.parent.isBone).length, 1);
  assert.equal(named(scene, "Hips").parent, scene.children[0]);
  function chain(...names) {
    for (let i = 1; i < names.length; i++) assert.equal(named(scene, names[i]).parent.name, names[i - 1]);
  }
  chain("Hips", "Spine", "Chest", "Neck", "Head");
  for (const side of ["Left", "Right"]) {
    chain("Chest", side + "Shoulder", side + "UpperArm", side + "LowerArm", side + "Hand");
    chain("Hips", side + "UpperLeg", side + "LowerLeg", side + "Foot", side + "Toes");
    for (const digit of ["Thumb", "Index", "Middle", "Ring", "Little"]) {
      const name = side + digit;
      chain(side + "Hand", name + "Proximal", name + "Intermediate", name + "Distal");
      assert.ok(named(scene, name + "Glove_leather").isSkinnedMesh);
    }
  }
  const vertex = point(), rest = point();
  for (const mesh of meshes) {
    assert.ok(mesh.isSkinnedMesh && mesh.skeleton === skeleton);
    const { skinIndex, skinWeight, position } = mesh.geometry.attributes;
    assert.ok(skinIndex.array instanceof Uint16Array && skinWeight.array instanceof Float32Array);
    for (const attr of [skinIndex, skinWeight]) {
      assert.equal(attr.itemSize, 4);
      assert.equal(attr.count, position.count);
    }
    const attachment = mesh.parent.name === "T2A_Part_Hat" ? "Head" :
      mesh.parent.name === "T2A_Part_Backpack" ? "Chest" : null;
    for (let i = 0; i < position.count; i++) {
      let total = 0;
      for (let k = i * 4; k < i * 4 + 4; k++) {
        const weight = skinWeight.array[k], bone = skeleton.bones[skinIndex.array[k]];
        assert.ok(weight >= 0 && weight <= 1 && bone?.isBone);
        total += weight;
        if (!weight) continue;
        used.add(bone);
        if (attachment) {
          assert.equal(weight, 1);
          assert.equal(bone.name, attachment);
        }
      }
      assert.ok(Math.abs(total - 1) < 1e-6, mesh.name + " non-unit skin weight");
      mesh.getVertexPosition(i, vertex);
      assert.ok(vertex.distanceTo(rest.fromBufferAttribute(position, i)) < 1e-6, mesh.name + " bind drift");
    }
  }
  for (const bone of bones) assert.ok(used.has(bone), "missing weight for " + bone.name);
}

function bend(scene, side, arm) {
  const limb = arm ? "Arm" : "Leg";
  const mesh = named(scene, side + (arm ? "Sleeve_shell" : "Trouser_twill"));
  const joint = named(scene, side + "Lower" + limb);
  const upper = named(scene, side + "Upper" + limb);
  const { position, skinIndex, skinWeight } = mesh.geometry.attributes;
  const before = joint.matrixWorld.clone().invert();
  joint.rotation[arm ? "y" : "x"] = arm ? (side === "Left" ? -1.4 : 1.4) : 1.6;
  scene.updateMatrixWorld(true);
  const transform = joint.matrixWorld.clone().multiply(before);
  const rest = point(), expected = point(), actual = point();
  const bands = new Set();
  let maxDisplacement = 0;
  for (let i = 0; i < position.count; i++) {
    mesh.getVertexPosition(i, actual);
    rest.fromBufferAttribute(position, i);
    maxDisplacement = Math.max(maxDisplacement, actual.distanceTo(rest));
    const a = mesh.skeleton.bones[skinIndex.getX(i)], b = mesh.skeleton.bones[skinIndex.getY(i)];
    if (!(a === joint && b === upper || a === upper && b === joint)) continue;
    const influence = a === joint ? skinWeight.getX(i) : skinWeight.getY(i);
    const t = arm ? rest.x : rest.y;
    if (influence > 0.1 && influence < 0.9) bands.add(Math.round(t * 100));
    expected.copy(rest).applyMatrix4(transform).lerp(rest, 1 - influence);
    assert.ok(expected.distanceTo(actual) < 1e-6);
  }
  assert.ok(maxDisplacement > 0.19 && bands.size >= 3, "ineffective joint loops for " + joint.name);
  joint.rotation.set(0, 0, 0);
  scene.updateMatrixWorld(true);
  for (let i = 0; i < position.count; i++) {
    assert.ok(mesh.getVertexPosition(i, actual).distanceTo(rest.fromBufferAttribute(position, i)) < 1e-6);
  }
}

function rigidMotion(scene, part, target) {
  const bone = named(scene, target), inverse = bone.matrixWorld.clone().invert();
  const gear = named(scene, part);
  assert.ok(gear.isGroup && gear.children.length >= 4);
  bone.rotation.y = 0.7;
  scene.updateMatrixWorld(true);
  const delta = bone.matrixWorld.clone().multiply(inverse);
  const expected = point(), actual = point();
  let maxDisplacement = 0;
  gear.traverse(mesh => {
    if (!mesh.isMesh) return;
    const { position } = mesh.geometry.attributes;
    for (let i = 0; i < position.count; i++) {
      expected.fromBufferAttribute(position, i).applyMatrix4(mesh.matrixWorld);
      mesh.getVertexPosition(i, actual).applyMatrix4(mesh.matrixWorld);
      maxDisplacement = Math.max(maxDisplacement, expected.distanceTo(actual));
      assert.ok(expected.applyMatrix4(delta).distanceTo(actual) < 1e-6);
    }
  });
  assert.ok(maxDisplacement > 0.05);
  bone.rotation.set(0, 0, 0);
  scene.updateMatrixWorld(true);
}

for (const spec of [explorer, pilot, backpack, hat]) {
  test(spec.style + " retains the palette, assembly and shaped detail", () => {
    const concept = make(spec, false), model = make(spec);
    const draft = readScene(concept), detail = readScene(model);
    assert.ok(detail.triangles > 2 * draft.triangles);
    const shell = data => [...data.materials].find(m => m.name === "Ripstop");
    assert.equal(shell(detail).color.getHexString(), spec.primary.slice(1));
    assert.ok([...detail.materials].some(m => m.color.getHexString() === spec.accent.slice(1)));
    assert.ok(shell(detail).normalScale.x > shell(draft).normalScale.x);
    assert.ok(shell(detail).map.image.width > shell(draft).map.image.width);
    const box = bounds(model);
    assert.ok(Math.abs(box.min.y) < 1e-6);
    if (spec.kind === "prop") {
      assert.equal(detail.bones.length, 0);
      assert.ok(detail.meshes.every(mesh => !mesh.isSkinnedMesh));
      assert.ok(Math.abs(box.getCenter(point()).x) < 1e-6 && Math.abs(box.getCenter(point()).z) < 1e-6);
      const bag = spec.accessory === "backpack";
      assert.ok(box.max.y > (bag ? 0.4 : 0.12) && box.max.y < (bag ? 0.65 : 0.24));
      const root = named(model, bag ? "T2A_Part_Backpack" : "T2A_Part_Hat");
      assert.ok(detail.meshes.every(mesh => mesh.parent === root));
      const parts = bag ? ["Thermos_brass", "Harness_twill", "BellowsPocket_shell", "Compression_ink"]
        : ["OfficerCap_shell", "WingPin_brass", "OfficerCap_ink"];
      for (const name of parts) assert.ok(named(model, name).isMesh);
    } else {
      checkSkin(concept, draft);
      checkSkin(model, detail);
      assert.ok(Math.abs(bounds(named(model, "Portrait_ink")).max.y - spec.height) < 1e-6);
      assert.ok(box.max.y >= spec.height - 1e-6 && box.max.y < spec.height * 1.05);
      for (const side of ["Left", "Right"]) for (const arm of [true, false]) bend(model, side, arm);
      if (spec.accessory === "backpack") rigidMotion(model, "T2A_Part_Backpack", "Chest");
      else rigidMotion(model, "T2A_Part_Hat", "Head");
      checkSkin(model, detail);
    }
  });
}

test("backpack harness follows shoulder width, chest depth and stature", () => {
  let width = 0;
  for (const build of ["slim", "regular", "broad"]) {
    for (const height of [1.3, 2.3]) {
      const scene = make({ ...explorer, height, build });
      const coat = bounds(named(scene, "FlightJacket_shell"));
      const straps = bounds(named(scene, "Harness_twill"));
      const pack = bounds(named(scene, "Rucksack_shell"));
      const ratio = straps.getSize(point()).x / height;
      if (height === 1.3) assert.ok(ratio > width);
      else assert.ok(Math.abs(ratio - width) < 1e-6);
      width = ratio;
      assert.ok(straps.max.x < coat.max.x && straps.max.x > coat.max.x * 0.8);
      assert.ok(straps.max.z > coat.max.z && straps.max.z - coat.max.z < 0.014 * height);
      assert.ok(straps.min.z < pack.max.z && pack.max.z < 0 && pack.max.z > coat.min.z);
      assert.ok(straps.max.y > coat.max.y && straps.max.y - coat.max.y < 0.025 * height);
      assert.ok(pack.min.y > coat.min.y && Math.abs(pack.max.y - coat.max.y) < 0.02 * height);
    }
  }
});

test("seeded fabric is repeatable and the unadorned character has no accessory", () => {
  const spec = { ...explorer, build: "regular", style: "character", accessory: "none", height: 1.8 };
  const scene = make(spec);
  assert.equal(scene.getObjectByName("T2A_Part_Hat"), undefined);
  assert.equal(scene.getObjectByName("T2A_Part_Backpack"), undefined);
  const material = obj => named(obj, "FlightJacket_shell").material;
  assert.deepEqual(material(scene).map.image.data, material(make(spec)).map.image.data);
  assert.notDeepEqual(material(scene).map.image.data, material(make({ ...spec, seed: 708 })).map.image.data);
  assert.ok(Math.abs(bounds(scene).max.y - spec.height) < 1e-6);
});

test("hat crown contains the whole upper head across builds", () => {
  for (const build of ["broad", "regular", "slim"]) {
    for (const detailed of [true, false]) {
      const scene = make({ ...pilot, build }, detailed);
      const cap = named(scene, "OfficerCap_shell");
      const band = bounds(named(scene, "OfficerCap_trim"));
      const ray = new THREE.Raycaster(point(), new THREE.Vector3(0, -1, 0));
      const vertex = point();
      let inspected = 0;
      for (const name of ["Portrait_ink", "Portrait_skin"]) {
        const mesh = named(scene, name);
        const head = bounds(mesh);
        assert.ok(head.min.y < band.min.y && head.max.y > band.max.y);
        assert.ok(head.min.x > band.min.x && head.max.x < band.max.x);
        for (let i = 0; i < mesh.geometry.attributes.position.count; i++) {
          mesh.getVertexPosition(i, vertex).applyMatrix4(mesh.matrixWorld);
          if (vertex.y <= band.max.y) continue;
          ray.ray.origin.set(vertex.x, 2 * pilot.height, vertex.z);
          const [hit] = ray.intersectObject(cap);
          assert.ok(hit && hit.point.y >= vertex.y, name + " protrudes through " + build + " crown");
          inspected++;
        }
      }
      assert.ok(inspected > 30);
    }
  }
});
