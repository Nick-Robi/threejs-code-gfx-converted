import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import * as THREE from "three";
import { MeshBVH } from "three-mesh-bvh";

const scripts = {
  character: ["character_body", "character_hair", "character_wardrobe"],
  building: ["world_building"], vehicle: ["world_vehicle_prop"], prop: ["world_vehicle_prop"], material: ["material_3d"],
};
const cases = {
  building: ["cyber_shrine", "japanese_pavilion", "gothic_sanctuary", "modern_atelier"],
  vehicle: ["gt_hypercar", "mecha_strider", "vintage_fighter"],
  prop: ["ornate_lantern", "katana_rack"],
  material: ["mossy_cobblestone", "forest_floor", "cutaway_brick", "scifi_hull", "anime_plaid"],
};
const swaps = [
  ["layered_bob", "beret", "tactical_crop", "off_shoulder_jacket", "asymmetric_pleated_skirt", "sneakers", "thigh_pouch"],
  ["long_flowing", "ribbon", "blazer", "cape", "pleated_skirt", "loafers", "none"],
  ["twin_tails", "headphones", "hoodie", "vest", "cargo_pants", "combat_boots", "backpack"],
  ["high_ponytail", "cap", "tech_jacket", "trench_coat", "shorts", "sneakers", "katana"],
  ["wolf_cut", "none", "sweater", "none", "slacks", "loafers", "choker_belt"],
  ["short_spiky", "catears", "cuirass", "cape", "pleated_skirt", "greaves", "none"],
];
const names = ["hair_style", "headwear", "top", "outerwear", "bottom", "footwear", "accessory"];
const factories = {};
for (const [category, files] of Object.entries(scripts)) {
  const source = ["kit", ...files].map(name =>
    readFileSync(new URL("../../crates/t2a-ir/src/flagship/" + name + ".js", import.meta.url), "utf8")).join("\n");
  assert.doesNotMatch(source, /\b(?:eval|fetch|document|window|require|import|export)\b|Math\.random/);
  assert.ok(Buffer.byteLength(source) < 126 * 1024);
  const module = await import("data:text/javascript," + encodeURIComponent(source + "\nexport { buildFlagshipAsset };"));
  factories[category] = module.buildFlagshipAsset;
}

function topology(mesh) {
  const { index, attributes } = mesh.geometry, { position, uv } = attributes;
  const label = mesh.name;
  assert.ok(index?.count > 0 && index.count % 3 === 0, label + " indices");
  assert.equal(uv.count, position.count);
  for (const [key, attr] of Object.entries(attributes)) {
    assert.ok(attr.array.every(Number.isFinite), label + " nonfinite " + key);
  }
  assert.ok(uv.array.every(v => v >= -.00001 && v <= 1.00001), label + " UV range");
  const welded = new Map(), vertices = [];
  for (let i = 0; i < position.count; i++) {
    const key = [position.getX(i), position.getY(i), position.getZ(i)].map(v => Math.round(v * 1e7)).join("/");
    if (!welded.has(key)) welded.set(key, welded.size);
    vertices.push(welded.get(key));
  }
  const edges = new Map(), triangle = new THREE.Triangle(), cross = new THREE.Vector3();
  let volume = 0, smallest = Infinity;
  for (let i = 0; i < index.count; i += 3) {
    const a = index.getX(i), b = index.getX(i + 1), d = index.getX(i + 2);
    triangle.setFromAttributeAndIndices(position, a, b, d);
    smallest = Math.min(smallest, triangle.getArea());
    if (!(smallest > 1e-10)) assert.fail(label + " degenerate triangle " + smallest);
    volume += triangle.a.dot(cross.crossVectors(triangle.b, triangle.c));
    for (let j = 0; j < 3; j++) {
      const p = vertices[index.getX(i + j)], q = vertices[index.getX(i + (j + 1) % 3)];
      const key = Math.min(p, q) * position.count + Math.max(p, q);
      const state = edges.get(key) || 0;
      if (state === 3) assert.fail(label + " non-manifold edge incidence");
      const direction = p < q ? 1 : 2;
      if (state === direction) assert.fail(label + " non-manifold edge winding");
      edges.set(key, state + direction);
    }
  }
  assert.ok(volume > 0, label + " wrong signed volume");
  for (const state of edges.values()) if (state !== 3) assert.fail(label + " non-manifold edge " + state);
  return index.count / 3;
}

function skin(mesh, skeleton) {
  assert.ok(mesh.isSkinnedMesh && mesh.skeleton === skeleton, mesh.name + " detached rig");
  const { skinIndex, skinWeight } = mesh.geometry.attributes;
  for (let i = 0; i < skinWeight.array.length; i += 4) {
    let sum = 0;
    for (let k = 0; k < 4; k++) {
      const id = skinIndex.array[i + k], weight = skinWeight.array[i + k];
      if (!skeleton.bones[id] || weight < 0 || weight > 1) assert.fail(mesh.name + " invalid influence");
      for (let j = 0; j < k && weight; j++) {
        if (skinWeight.array[i + j] && skinIndex.array[i + j] === id) assert.fail(mesh.name + " duplicate influence");
      }
      sum += weight;
    }
    if (sum !== 1) assert.fail(mesh.name + " weight sum " + sum);
  }
}

function verifyOutlines(meshes) {
  assert.deepEqual(meshes.filter(m => m.userData.t2aOutline || m.name.endsWith("_Contour")).map(m => m.name), []);
  for (const material of new Set(meshes.map(m => m.material))) {
    const toon = material.userData.vrmMtoon;
    assert.equal(toon?.specVersion, "1.0", material.name);
    assert.equal(toon.outlineWidthMode, "worldCoordinates");
    assert.ok(toon.outlineWidthFactor > 0 && Number.isFinite(toon.outlineWidthFactor));
    assert.ok(toon.shadingToonyFactor > .5 && toon.shadingToonyFactor <= 1);
    assert.ok(Number.isFinite(toon.shadingShiftFactor));
    for (const rgb of [toon.outlineColorFactor, toon.shadeColorFactor]) {
      assert.equal(rgb.length, 3);
      assert.ok(rgb.every(value => value >= 0 && value <= 1));
    }
  }
}

function checkCharacter(root, spec, bones, meshes) {
  assert.equal(bones.length, 104);
  const skeleton = meshes[0].skeleton, physics = root.userData.t2aPhysics;
  assert.deepEqual(new Set(skeleton.bones), new Set(bones));
  for (const mesh of meshes) skin(mesh, skeleton);
  for (const name of ["Head", "Jaw", "LeftEye", "RightLittleDistal", "LeftToes", "Hair_Back_2", "ThighSoft_L", "Skirt_B_2", "CoatTail_R_1"]) {
    assert.ok(root.getObjectByName(name)?.isBone, name);
  }
  assert.ok(Object.keys(root.userData.vrmHumanoid.humanBones).length >= 54);
  assert.ok(physics.springBones.springs.length >= 10 && physics.springBones.colliders.length >= 6);
  assert.equal(physics.jiggleZones.length, 6);
  for (const name of physics.cloth.garments) {
    const item = root.getObjectByName(name);
    assert.ok(item.userData.t2aNedoCloth);
    assert.ok(item.children.some(m => m.geometry?.attributes.nedo?.itemSize === 4));
  }
  for (const [zone, field] of Object.entries({ Hair: "hair_style", Top: "top", Bottom: "bottom", Footwear: "footwear",
    Accessory: "accessory", Outerwear: "outerwear", Headwear: "headwear" })) {
    assert.equal(!!root.getObjectByName("T2A_Part_" + zone), spec.wardrobe[field] !== "none", zone);
  }
  const bounds = name => new THREE.Box3().setFromBufferAttribute(root.getObjectByName(name).geometry.attributes.position);
  if (spec.art_style === "anime") {
    verifyOutlines(meshes);
    const crease = root.getObjectByName("LipShadow");
    assert.equal(root.getObjectByName("CupidBow").material.color.getHexString(), "c76f6d");
    assert.equal(crease.material.color.getHexString(), "9c4e53");
    const lip = crease.geometry.attributes.position;
    assert.ok(Math.min(lip.getY(0), lip.getY(lip.count - 1)) > bounds("LipShadow").min.y + .0015);
  } else if (spec.art_style === "realistic") {
    for (const side of ["Left", "Right"]) {
      assert.ok(bounds(side + "Brow").min.y > bounds(side + "UpperLash").max.y + .006);
    }
    assert.ok(bounds("Fringe_5").min.y > bounds("LeftIris").max.y);
    const blush = root.getObjectByName("FaceSculpt").geometry.attributes.color;
    for (let i = 0; i < blush.count; i++) assert.ok(blush.getY(i) >= .88);
  }
  if (spec.wardrobe.top !== "tactical_crop" && spec.wardrobe.outerwear !== "off_shoulder_jacket") {
    const shoulder = root.getObjectByName("LeftUpperArm").getWorldPosition(new THREE.Vector3());
    const covers = meshes.filter(m => /_(Body|Top|Outerwear)$/.test(m.parent.name));
    for (const x of [-.051, -.026, 0]) {
      const origin = shoulder.clone().add(new THREE.Vector3(x, -.017, .3));
      const ray = new THREE.Raycaster(origin, new THREE.Vector3(0, 0, -1));
      const hit = ray.intersectObjects(covers, false)[0];
      assert.ok(hit && !hit.object.parent.name.endsWith("_Body"), "bare shoulder");
    }
  }
  assert.equal(root.getObjectByName("Scalp").material.name, "hair#ffffff");
  verifyFit(root);
  const iris = root.getObjectByName("LeftIris"), uv = iris.geometry.attributes.uv;
  assert.equal(iris.material.map.colorSpace, THREE.SRGBColorSpace);
  assert.ok(Math.abs(uv.getX(uv.count - 1) - .5) < 1e-4 && Math.abs(uv.getY(uv.count - 1) - .5) < 1e-4);
  const a = new THREE.Vector3(), b = new THREE.Vector3();
  const hand = root.getObjectByName("LeftPalm"), elbow = root.getObjectByName("LeftLowerArm");
  hand.getVertexPosition(0, a);
  elbow.rotation.z += .32;
  root.updateMatrixWorld(true);
  hand.getVertexPosition(0, b);
  assert.ok(b.distanceTo(a) > .04, "elbow motion must carry the hand");
}

function verifyFit(root) {
  const identity = new THREE.Matrix4();
  const surfaces = names => names.flatMap(name => root.getObjectByName("T2A_Part_" + name)?.children || [])
    .filter(o => o.isMesh);
  const body = surfaces(["Body", "Face"]);
  const garments = surfaces(["Headwear", "Top", "Outerwear", "Bottom", "Footwear", "Accessory"]);
  for (const m of [...body, ...garments]) m.geometry.boundsTree = new MeshBVH(m.geometry, { indirect: true });
  if (root.getObjectByName("off_shoulder_jacket")) for (const side of ["L", "R"]) {
    const drape = root.getObjectByName("DroppedShoulder_" + side);
    assert.equal(drape.material.name, "fabric#292d42");
    for (const name of ["Sleeve_" + side, "off_shoulder_jacket"]) {
      assert.ok(drape.geometry.boundsTree.intersectsGeometry(root.getObjectByName(name).geometry, identity), name);
    }
  }
  for (const skin of body) for (const item of garments) {
    if (!skin.geometry.boundingBox.intersectsBox(item.geometry.boundingBox)) continue;
    assert.ok(!skin.geometry.boundsTree.intersectsGeometry(item.geometry, identity), item.name + " intersects " + skin.name);
  }
}

function verifySeams(meshes, axis) {
  const low = new Set(), high = new Set(), vector = new THREE.Vector3();
  for (const mesh of meshes) {
    const position = mesh.geometry.attributes.position;
    for (let i = 0; i < position.count; i++) {
      vector.fromBufferAttribute(position, i).applyMatrix4(mesh.matrixWorld);
      const edge = vector[axis];
      if (Math.abs(Math.abs(edge) - 1) > 1e-6) continue;
      vector[axis] = 0;
      const key = vector.toArray().map(v => Math.round(v * 1e6)).join("/");
      (edge > 0 ? high : low).add(key);
    }
  }
  assert.ok(low.size >= 4);
  assert.deepEqual(low, high, "periodic " + axis + " boundary");
}

function contactGraph(meshes, preset) {
  const shapes = meshes.map(mesh => {
    const g = new THREE.BufferGeometry().setIndex(mesh.geometry.index);
    g.setAttribute("position", mesh.geometry.attributes.position.clone().applyMatrix4(mesh.matrixWorld));
    g.computeBoundingBox();
    return { name: mesh.name, box: g.boundingBox, g, tree: new MeshBVH(g, { indirect: true }) };
  });
  const identity = new THREE.Matrix4(), seen = new Set([shapes[0]]);
  const shape = name => shapes.find(s => s.name === name);
  if (preset === "gt_hypercar") for (const side of ["L", "R"]) {
    for (const key of ["A", "B", "C"]) {
      const pillar = shape(key + "Pillar_" + side);
      assert.ok(pillar.box.max.y < 1.18 && pillar.tree.intersectsGeometry(shape("RoofSkin").g, identity), pillar.name);
    }
    const edge = shape("ScoopEdge" + side);
    for (const key of ["AirScoop", "DoorSkin"]) assert.ok(edge.tree.intersectsGeometry(shape(key + side).g, identity), edge.name);
  }
  for (const a of seen) for (const b of shapes) {
    if (seen.has(b) || !a.box.intersectsBox(b.box)) continue;
    if (a.tree.intersectsGeometry(b.g, identity)) seen.add(b);
  }
  assert.deepEqual(shapes.filter(s => !seen.has(s)).map(s => s.name), [], "detached surfaces");
}

function verify(spec, detailed) {
  const scene = factories[spec.category](THREE, spec, detailed);
  const root = scene.getObjectByName("T2A_Assembly");
  assert.ok(scene.isScene && root?.isGroup);
  const parts = root.children.filter(o => o.name.startsWith("T2A_"));
  const bones = root.getObjectsByProperty("isBone", true), meshes = root.getObjectsByProperty("isMesh", true);
  assert.ok(parts.length >= 2 && new Set(parts.map(o => o.name)).size === parts.length);
  root.traverse(node => assert.ok(node.matrixWorld.elements.every(Number.isFinite)));
  const materialCount = new Set(meshes.map(m => m.material)).size;
  const triangles = meshes.reduce((sum, m) => sum + topology(m), 0);
  assert.ok(meshes.some(m => m.material.normalMap && m.material.roughnessMap && m.material.aoMap));
  if (spec.category === "character") {
    assert.ok(materialCount <= 20, "material count " + materialCount);
    const [min, max] = detailed ? [35000, 42000] : [15000, 18000];
    assert.ok(triangles >= min && triangles <= max, "character budget " + triangles);
    checkCharacter(root, spec, bones, meshes);
  }
  if (spec.category === "building") {
    for (const name of ["Floor", "Door_Main", "Roof"]) assert.ok(root.getObjectByName("T2A_Part_" + name));
    assert.ok(root.userData.afterlight.anchors.length >= 3);
    if (spec.preset === "cyber_shrine") for (const tier of [0, 1]) for (const face of [0, 1, 2, 3]) {
      for (const part of ["Kawara", "Sumimune", "EaveLight"]) assert.ok(root.getObjectByName(part + "_" + tier + "_" + face + (part === "Kawara" ? "_0" : "")));
    }
  }
  if (spec.preset === "gt_hypercar") {
    assert.equal(meshes.filter(m => m.name.startsWith("Spoke")).length, 40);
    assert.ok(root.getObjectByName("RunningLightL0").material.emissive.b > 0);
    for (const name of ["Wheel_FL", "Wheel_FR", "Wheel_RL", "Wheel_RR", "Door_L", "Door_R", "Steering"]) {
      assert.ok(root.getObjectByName("T2A_Part_" + name));
    }
  }
  if (["vehicle", "prop"].includes(spec.category)) contactGraph(meshes, spec.preset);
  if (spec.preset === "mossy_cobblestone") {
    assert.equal(root.getObjectByName("Substrate").material.roughness, .88);
    const orm = root.getObjectByName("Stone0_0").material.roughnessMap.image.data;
    for (let i = 1; i < orm.length; i += 4) assert.ok(orm[i] >= 220, "glazed stone");
    for (const stone of meshes.filter(m => m.name.startsWith("Stone"))) {
      assert.equal(stone.material.roughness, .46);
      const { position, normal } = stone.geometry.attributes;
      const crown = position.getY(position.count - 1);
      for (let i = 0; i < position.count; i++) {
        if (position.getY(i) >= crown - .002) assert.ok(normal.getY(i) > .97, stone.name);
      }
    }
    for (const token of ["_Wrap", "Moss", "Pebble"]) assert.ok(meshes.some(m => m.name.includes(token)));
  }
  if (spec.category === "material") {
    assert.deepEqual(parts.map(p => p.name), ["T2A_Layer_Base", "T2A_Layer_Mid", "T2A_Layer_Top"]);
    const bounds = new THREE.Box3().setFromObject(root, true);
    for (const axis of ["x", "z"]) {
      verifySeams(meshes, axis);
      assert.ok(Math.abs(bounds.min[axis] + 1) < 1e-6 && Math.abs(bounds.max[axis] - 1) < 1e-6);
    }
  }
  return [triangles, bones.length, parts.length, materialCount];
}

function compare(spec, label) {
  test(label, t => {
    const concept = verify(spec, false), model = verify(spec, true);
    assert.ok(model[0] > concept[0]);
    assert.deepEqual(concept.slice(1, 3), model.slice(1, 3));
    t.diagnostic(JSON.stringify({ label, concept, model }));
  });
}

for (const [i, values] of swaps.entries()) {
  const wardrobe = Object.fromEntries(names.map((name, k) => [name, values[k]]));
  const preset = i === 4 ? "realistic_atelier" : i === 1 ? "anime_shrine_maiden" : "anime_vanguard";
  const spec = { category: "character", art_style: i === 4 ? "realistic" : "anime", preset, wardrobe, seed: i + 23 };
  compare(spec, preset + "/" + values[0]);
  const build = i < 3 ? "broad" : "slim";
  test(build + "/" + values[0], () => verifyFit(factories.character(THREE, { ...spec, build }, i < 3)));
}
compare({ category: "character", art_style: "anime", preset: "anime_shrine_maiden", seed: 2338942982,
  wardrobe: { hair_style: "twin_tails", headwear: "catears", top: "hoodie", outerwear: "cape",
    bottom: "pleated_skirt", footwear: "combat_boots", accessory: "katana" } }, "anime_swapped");
for (const [category, presets] of Object.entries(cases)) for (const preset of presets) {
  compare({ category, art_style: "stylized", preset, seed: 132 }, preset);
}

test("anime uses MToon outlines on outward-facing meshes without contour geometry", () => {
  const scene = factories.character(THREE, { category: "character", art_style: "anime" }, false);
  const meshes = scene.getObjectsByProperty("isMesh", true);
  verifyOutlines(meshes);
  for (const mesh of meshes) topology(mesh);
  const face = scene.getObjectByName("FaceSculpt");
  face.userData.t2aOutline = true;
  assert.throws(() => verifyOutlines(meshes), /FaceSculpt/);
  delete face.userData.t2aOutline;
  face.name += "_Contour";
  assert.throws(() => verifyOutlines(meshes), /FaceSculpt_Contour/);
  face.geometry.index.array.reverse();
  assert.throws(() => topology(face), /wrong signed volume/);
});

test("topology and skin guards reject deliberate faults", () => {
  const scene = factories.character(THREE, { category: "character", seed: 12 }, false);
  const mesh = scene.getObjectByName("Torso"), g = mesh.geometry;
  topology(mesh);
  const old = g.index.getX(0);
  g.index.setX(0, g.index.getX(1));
  assert.throws(() => topology(mesh), /degenerate triangle/);
  g.index.setX(0, old);
  const index = g.index;
  g.setIndex(Array.from(index.array.slice(3)));
  assert.throws(() => topology(mesh), /non-manifold/);
  g.setIndex(index);
  const weights = g.attributes.skinWeight, before = weights.getX(0);
  weights.setX(0, .015625);
  assert.throws(() => skin(mesh, mesh.skeleton), /weight sum/);
  weights.setX(0, before);
  skin(mesh, mesh.skeleton);
  topology(mesh);
});

test("seeded inputs reproduce geometry and maps", () => {
  const generate = seed => factories.material(THREE, { category: "material", preset: "forest_floor", seed }, false);
  const first = generate(951), second = generate(951), different = generate(952);
  const sample = scene => scene.getObjectByName("Stone0_0");
  const points = scene => sample(scene).geometry.attributes.position.array;
  const map = scene => sample(scene).material.map.image.data;
  assert.deepEqual(points(first), points(second));
  assert.deepEqual(map(first), map(second));
  assert.notDeepEqual(points(first), points(different));
  assert.notDeepEqual(map(first), map(different));
});

test("default landmarks and skin clearance respond to physical changes", () => {
  const scene = factories.character(THREE, { category: "character", art_style: "anime", seed: 103 }, false);
  const root = scene.getObjectByName("T2A_Assembly");
  const point = name => root.getObjectByName(name).getWorldPosition(new THREE.Vector3());
  const near = (measured, target) => assert.ok(Math.abs(measured - target) < .0005, [measured, target].join(" vs "));
  near(point("LeftEye").y, 1.509);
  near(point("LeftEye").distanceTo(point("RightEye")), .0684);
  near(point("Hips").y, .955);
  near(point("LeftLowerLeg").y, .567);
  near(point("RightFoot").y, .123);
  const top = root.getObjectByName("tactical_crop");
  const original = top.geometry;
  top.geometry = original.clone().scale(.91, 1, 1);
  assert.throws(() => verifyFit(root), /intersects Torso/);
  top.geometry = original;
  verifyFit(root);
});

compare({ category: "character", art_style: "realistic", preset: "realistic_atelier", height: 1.75, head_ratio: 7.5,
  seed: 2781682471, wardrobe: { hair_style: "wolf_cut", headwear: "none", top: "blazer", outerwear: "none",
    bottom: "slacks", footwear: "loafers", accessory: "none" } }, "realistic_atelier/default");
compare({ category: "character", art_style: "anime", preset: "anime_shrine_maiden", height: 1.68, head_ratio: 6.55,
  seed: 2563425122, wardrobe: { hair_style: "long_flowing", headwear: "ribbon", top: "blazer", outerwear: "cape",
    bottom: "pleated_skirt", footwear: "sneakers", accessory: "none" } }, "anime_shrine_maiden/default");
