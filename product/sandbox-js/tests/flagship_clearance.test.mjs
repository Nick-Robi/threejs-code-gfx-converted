import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { readFileSync } from "node:fs";
import * as THREE from "three";
import { MeshBVH } from "three-mesh-bvh";

const scripts = {
  character: ["character_body", "character_hair", "character_wardrobe"],
  building: ["world_building"], vehicle: ["world_vehicle_prop"], prop: ["world_vehicle_prop"], material: ["material_3d"],
};
export const cases = {
  building: ["cyber_shrine", "japanese_pavilion", "gothic_sanctuary", "modern_atelier"],
  vehicle: ["gt_hypercar", "mecha_strider", "vintage_fighter"],
  prop: ["ornate_lantern", "katana_rack"],
  material: ["mossy_cobblestone", "forest_floor", "cutaway_brick", "scifi_hull", "anime_plaid"],
};
export const swaps = [
  ["layered_bob", "beret", "tactical_crop", "off_shoulder_jacket", "asymmetric_pleated_skirt", "sneakers", "thigh_pouch"],
  ["long_flowing", "ribbon", "blazer", "cape", "pleated_skirt", "loafers", "none"],
  ["twin_tails", "headphones", "hoodie", "vest", "cargo_pants", "combat_boots", "backpack"],
  ["high_ponytail", "cap", "tech_jacket", "trench_coat", "shorts", "sneakers", "katana"],
  ["wolf_cut", "none", "sweater", "none", "slacks", "loafers", "choker_belt"],
  ["short_spiky", "catears", "cuirass", "cape", "pleated_skirt", "greaves", "none"],
];
export const names = ["hair_style", "headwear", "top", "outerwear", "bottom", "footwear", "accessory"];
export const factories = {};
for (const [category, files] of Object.entries(scripts)) {
  const source = ["kit", ...files].map(name =>
    readFileSync(new URL("../../crates/t2a-ir/src/flagship/" + name + ".js", import.meta.url), "utf8")).join("\n");
  assert.doesNotMatch(source, /\b(?:eval|fetch|document|window|require|import|export)\b|Math\.random/);
  assert.ok(Buffer.byteLength(source) < 126 * 1024);
  const module = await import("data:text/javascript," + encodeURIComponent(source + "\nexport { buildFlagshipAsset };"));
  factories[category] = module.buildFlagshipAsset;
}

const measured = new Set();
function verifyGap(a, b, minimum) {
  const hash = createHash("sha256");
  for (const { geometry } of [a, b]) hash.update(geometry.attributes.position.array).update(geometry.index.array);
  const key = minimum + hash.digest("hex");
  if (measured.has(key)) return;
  assert.ok(!a.geometry.boundsTree.intersectsGeometry(b.geometry, new THREE.Matrix4()), a.name + " intersects " + b.name);
  const near = a.geometry.boundsTree.closestPointToGeometry(b.geometry, new THREE.Matrix4(), {}, null, minimum, minimum);
  assert.ok(!near || near.distance >= minimum, a.name + " / " + b.name + " gap " + near?.distance);
  measured.add(key);
}

export function verifyFit(root) {
  root.updateWorldMatrix(true, true);
  const identity = new THREE.Matrix4(), shapes = new Map();
  function world(mesh) {
    if (!mesh || !mesh.isMesh) return mesh;
    if (!shapes.has(mesh)) {
      const geometry = new THREE.BufferGeometry().setIndex(mesh.geometry.index);
      geometry.setAttribute("position", mesh.geometry.attributes.position.clone().applyMatrix4(mesh.matrixWorld));
      geometry.computeBoundingBox();
      geometry.boundsTree = new MeshBVH(geometry, { indirect: true });
      shapes.set(mesh, { name: mesh.name, material: mesh.material, isMesh: true, geometry });
    }
    return shapes.get(mesh);
  }
  const surfaces = names => names.flatMap(name => root.getObjectByName("T2A_Part_" + name)?.children || [])
    .filter(o => o.isMesh).map(world);
  const body = surfaces(["Body", "Face"]);
  const garments = surfaces(["Headwear", "Top", "Outerwear", "Bottom", "Footwear", "Accessory"]);
  const hair = surfaces(["Hair"]), layers = surfaces(["Top", "Outerwear", "Accessory"]);
  if (root.getObjectByName("off_shoulder_jacket")) for (const side of ["L", "R"]) {
    const drape = world(root.getObjectByName("DroppedShoulder_" + side));
    assert.equal(drape.material.name, "fabric#292d42");
    for (const name of ["Sleeve_" + side, "off_shoulder_jacket"]) {
      assert.ok(drape.geometry.boundsTree.intersectsGeometry(world(root.getObjectByName(name)).geometry, identity), name);
    }
  }
  const top = surfaces(["Top"]), outer = surfaces(["Outerwear"]), lower = surfaces(["Bottom"]);
  const panels = lower.filter(m => /skirt$|^(slacks|trousers|cargo_pants|shorts)[LR]$/.test(m.name));
  assert.ok(panels.length && (panels.length === 2 || panels[0].name.endsWith("skirt")));
  for (const key of ["Torso", "LeftLeg", "RightLeg", "LeftInstep", "RightInstep"]) assert.ok(body.some(m => m.name === key), key);
  const worn = surfaces(["Accessory"]).filter(m => /^(Strap|Pouch)/.test(m.name));
  for (const panel of panels) {
    for (const mesh of body.filter(m => /^(Torso|(Left|Right)(Leg|Instep|Foot))$/.test(m.name))) verifyGap(panel, mesh, .004);
    const adjacent = panel.name.endsWith("skirt") ? ["Belt", "Buckle", "Sash", "BeltCord"] :
      /^(slacks|trousers)/.test(panel.name) ? ["Yoke", "Shaft_L", "Shaft_R"] : [];
    for (const key of adjacent) {
      const mesh = world(root.getObjectByName(key));
      if (!mesh && (key === "BeltCord" || (key === "Sash" && !panel.name.startsWith("asymmetric")))) continue;
      assert.ok(mesh?.isMesh, key);
      verifyGap(panel, mesh, .005);
    }
    if (/^(slacks|trousers)/.test(panel.name)) for (const item of worn) verifyGap(panel, item, .008);
  }
  const checks = [[body, garments], [hair, layers], [top, outer], [[...top, ...outer], lower],
    [surfaces(["Accessory"]), [...top, ...outer, ...lower]]];
  for (const [skins, clothing] of checks) {
    for (const skin of skins) for (const item of clothing) {
      if (!skin.geometry.boundingBox.intersectsBox(item.geometry.boundingBox)) continue;
      assert.ok(!skin.geometry.boundsTree.intersectsGeometry(item.geometry, identity), item.name + " intersects " + skin.name);
    }
  }
}

export function verifySeams(meshes, axis) {
  const low = new Set(), high = new Set(), vector = new THREE.Vector3();
  for (const mesh of meshes) {
    const { position, normal } = mesh.geometry.attributes;
    const direction = new THREE.Vector3(), transform = new THREE.Matrix3().getNormalMatrix(mesh.matrixWorld);
    for (let i = 0; i < position.count; i++) {
      vector.fromBufferAttribute(position, i).applyMatrix4(mesh.matrixWorld);
      const edge = vector[axis];
      if (Math.abs(Math.abs(edge) - 1) > 1e-6) continue;
      vector[axis] = 0;
      direction.fromBufferAttribute(normal, i).applyNormalMatrix(transform);
      assert.ok(direction.lengthSq() > .99, mesh.name + " boundary normal");
      const key = [...vector.toArray(), ...direction.toArray()].map(v => Math.round(v * 1e6)).join("/");
      (edge > 0 ? high : low).add(key);
    }
  }
  assert.ok(low.size >= 4);
  assert.deepEqual(low, high, "periodic " + axis + " boundary");
}

function collisionShapes(group) {
  const meshes = group.getObjectsByProperty("isMesh", true);
  assert.ok(meshes.length, group.name);
  return meshes.map(mesh => {
    const g = mesh.geometry.clone().applyMatrix4(mesh.matrixWorld);
    g.boundsTree = new MeshBVH(g);
    return { name: mesh.name, g };
  });
}

function clearance(moving, fixed, minimum) {
  const identity = new THREE.Matrix4();
  let gap = Infinity, nearest = "";
  for (const a of moving) for (const b of fixed) {
    const search = Math.min(.08, gap);
    if (!a.g.boundingBox.clone().expandByScalar(search).intersectsBox(b.g.boundingBox)) continue;
    assert.ok(!a.g.boundsTree.intersectsGeometry(b.g, identity), a.name + " intersects " + b.name);
    const hit = a.g.boundsTree.closestPointToGeometry(b.g, identity, {}, {}, 0, search);
    if (hit && hit.distance < gap) {
      gap = hit.distance;
      nearest = a.name + " / " + b.name;
    }
  }
  assert.ok(gap >= minimum, nearest + " gap " + gap);
  return gap;
}

function verifyCar(scene, t) {
  const find = name => scene.getObjectByName(name);
  const part = key => find("T2A_Part_" + key);
  const fixed = collisionShapes(part("Monocoque"));
  let wheelGap = Infinity, doorGap = Infinity, brakeGap = Infinity;
  const brakes = collisionShapes(part("Brakes"));
  for (const side of ["L", "R"]) {
    const door = part("Door_" + side);
    for (const angle of [0, 35, 75]) {
      door.rotation.y = (side === "L" ? -1 : 1) * THREE.MathUtils.degToRad(angle);
      scene.updateMatrixWorld(true);
      doorGap = Math.min(doorGap, clearance(collisionShapes(door), fixed, .008));
    }
    for (const end of ["F", "R"]) {
      const code = end + side, wheel = part("Wheel_" + code);
      assert.equal(find("Caliper" + code).parent, part("Brakes"));
      assert.equal(find("Carrier" + code).parent, part("Brakes"));
      assert.ok(!wheel.getObjectByName("Caliper" + code));
      for (const angle of [0, .37, 1.17]) {
        wheel.rotation.x = angle;
        scene.updateMatrixWorld(true);
        const moving = collisionShapes(wheel);
        wheelGap = Math.min(wheelGap, clearance(moving, fixed, .015));
        brakeGap = Math.min(brakeGap, clearance(moving, brakes, .001));
      }
    }
  }
  for (const key of ["BucketL", "BucketR", "Console", "Dashboard", "Column"]) {
    assert.ok(part("Cockpit").getObjectByName(key)?.isMesh, key);
  }
  const glass = find("Greenhouse").material;
  assert.ok(glass.transparent && glass.opacity === .42);
  t.diagnostic(JSON.stringify({ wheelGap, doorGap, brakeGap }));
}

function verifyShrine(scene, t) {
  const find = name => scene.getObjectByName(name);
  const fixed = collisionShapes(find("Terrace")), door = find("T2A_Part_Door_Main");
  for (const angle of [0, 75, -75]) {
    door.rotation.y = THREE.MathUtils.degToRad(angle);
    scene.updateMatrixWorld(true);
    t.diagnostic(JSON.stringify({ angle, terraceGap: clearance(collisionShapes(door), fixed, .006) }));
  }
  for (const trim of ["RearCornice", "RearLattice0"]) {
    assert.ok(new THREE.Box3().setFromObject(find(trim)).min.z < -2.34, trim);
  }
}

export const characters = [
  { preset: "anime_vanguard", art_style: "anime", seed: 657689895, height: 1.68, head_ratio: 6.55 },
  { preset: "anime_shrine_maiden", art_style: "anime", seed: 2338942982,
    wardrobe: { hair_style: "twin_tails", headwear: "catears", top: "hoodie", outerwear: "cape",
      bottom: "pleated_skirt", footwear: "combat_boots", accessory: "katana" } },
  { preset: "realistic_atelier", art_style: "realistic", seed: 2994500455, height: 1.75, head_ratio: 7.5,
    wardrobe: { hair_style: "wolf_cut", headwear: "none", top: "blazer", outerwear: "none",
      bottom: "slacks", footwear: "loafers", accessory: "none" } },
  { label: "anime_swapped", preset: "anime_vanguard", art_style: "anime", seed: 657689895, height: 1.68, head_ratio: 6.55,
    wardrobe: { hair_style: "twin_tails", headwear: "beret", top: "blazer", outerwear: "cape",
      bottom: "slacks", footwear: "sneakers", accessory: "thigh_pouch" }, shading: { lighting_mood: "sunset" } },
  ...swaps.slice(1).map((values, i) => ({ preset: i === 3 ? "realistic_atelier" : i === 0 ? "anime_shrine_maiden" : "anime_vanguard",
    art_style: i === 3 ? "realistic" : "anime", seed: i + 24,
    label: values[0], wardrobe: Object.fromEntries(names.map((name, k) => [name, values[k]])) })),
];

function tileHash(scene) {
  const hash = createHash("sha256");
  const materials = new Set();
  for (const mesh of scene.getObjectsByProperty("isMesh", true)) {
    hash.update(mesh.geometry.attributes.position.array);
    const mat = mesh.material;
    hash.update(mat.color.getHexString());
    if (materials.has(mat)) continue;
    materials.add(mat);
    if (mat.map) hash.update(mat.map.image.data);
  }
  return hash.digest("hex");
}

function verifyProfile(scene) {
  const find = name => scene.getObjectByName(name);
  const face = new MeshBVH(find("FaceSculpt").geometry, { indirect: true });
  const ray = new THREE.Ray(new THREE.Vector3(), new THREE.Vector3(0, 0, -1));
  for (const side of ["Left", "Right"]) {
    assert.ok(!find(side + "Ala"));
    for (const feature of ["Iris", "Sclera", "UpperLash", "LowerLash"]) {
      const positions = find(side + feature).geometry.attributes.position;
      let visible = 0;
      for (let i = 0; i < positions.count; i++) {
        ray.origin.set(positions.getX(i), positions.getY(i), 1);
        const hit = face.raycastFirst(ray);
        assert.ok(hit, side + feature + " outside orbit");
        const relief = positions.getZ(i) - hit.point.z;
        assert.ok(relief < .0025, side + feature + " relief " + relief);
        if (relief > .0002) visible++;
      }
      assert.ok(visible, side + feature + " buried in face");
    }
    const tip = find(side + "MiddleDistal").getWorldPosition(new THREE.Vector3());
    const knuckle = find(side + "MiddleProximal").getWorldPosition(new THREE.Vector3());
    const thumb = find(side + "ThumbDistal").getWorldPosition(new THREE.Vector3());
    assert.ok(tip.y < knuckle.y - .006 && thumb.z > tip.z + .035, side + " hand arch");
  }
}

function mutationTests(factories) {
  test("cached garment fit observes parent movement", () => {
    const scene = factories.character(THREE, { category: "character", ...characters[3] }, true);
    verifyFit(scene);
    const parent = scene.getObjectByName("LeftLeg").parent;
    parent.position.x += .009;
    assert.throws(() => verifyFit(scene), /slacksL.*LeftLeg/);
    parent.position.x -= .009;
    verifyFit(scene);
  });
  test("slacks reject a misplaced strap, pouch, boot cuff or leg", () => {
    const scene = factories.character(THREE, { category: "character", ...characters[3] }, true);
    verifyFit(scene);
    for (const [name, dx, dy] of [["Strap743", -.012, 0], ["Pouch", -.013, 0], ["Shaft_L", 0, .01], ["LeftLeg", .009, 0]]) {
      const mesh = scene.getObjectByName(name), original = mesh.geometry;
      mesh.geometry = original.clone().translate(dx, dy, 0);
      assert.throws(() => verifyFit(scene), new RegExp("slacksL.*" + name));
      mesh.geometry = original;
    }
    verifyFit(scene);
  });
  test("orbital depth and accessory guards reject displaced surfaces", () => {
    const scene = factories.character(THREE, { category: "character", ...characters[1] }, true);
    verifyProfile(scene);
    find("LeftIris").geometry.translate(0, 0, .01);
    assert.throws(() => verifyProfile(scene), /LeftIris relief/);
    find("LeftIris").geometry.translate(0, 0, -.01);
    verifyProfile(scene);
    verifyFit(scene);
    const g = find("Cascade_L0").geometry;
    g.translate(0, 0, -.04);
    assert.throws(() => verifyFit(scene), /intersects Cascade_L0/);
    g.translate(0, 0, .04);
    verifyFit(scene);
    function find(name) { return scene.getObjectByName(name); }
  });
  test("periodic seams reject a perturbed normal with unchanged position", () => {
    const scene = factories.material(THREE, { category: "material", preset: "mossy_cobblestone", seed: 132 }, true);
    const meshes = scene.getObjectsByProperty("isMesh", true);
    const { position, normal } = scene.getObjectByName("Stone1_0_Wrap").geometry.attributes;
    verifySeams(meshes, "x");
    const i = Array.from({ length: position.count }, (_, j) => j).find(j => position.getX(j) === 1 && normal.getY(j) > .75);
    assert.ok(Number.isInteger(i));
    const before = new THREE.Vector3().fromBufferAttribute(normal, i);
    normal.setXYZ(i, .6, .8, 0);
    assert.throws(() => verifySeams(meshes, "x"), /periodic x boundary/);
    normal.setXYZ(i, ...before.toArray());
    verifySeams(meshes, "x");
  });
  test("moving-part guard detects clipping and subminimum gaps", () => {
    const scene = factories.building(THREE, { category: "building", preset: "cyber_shrine" }, false);
    const door = scene.getObjectByName("T2A_Part_Door_Main");
    const terrace = collisionShapes(scene.getObjectByName("Terrace"));
    const gap = y => {
      door.position.y = y;
      scene.updateMatrixWorld(true);
      return clearance(collisionShapes(door), terrace, .006);
    };
    assert.throws(() => gap(.62), /InsetLeaf intersects Terrace/);
    assert.throws(() => gap(.635), /gap/);
    assert.ok(gap(.64) > .009);
  });
}

function clearanceTests() {
  test("hero framing fits all corners of flat, tall and wide assets", async () => {
    const globals = { __T2A_VENDOR__: { three: THREE }, window: globalThis, HTMLCanvasElement: class {} };
    const added = Object.keys(globals).filter(k => !(k in globalThis));
    for (const k of added) globalThis[k] = globals[k];
    try {
      const { buildHeroCamera } = await import("../src/capture.mjs");
      for (const size of [[2, .25, 2], [.5, 1.7, .4], [4, 1, 1.7]]) for (const aspect of [1, .6, 1.8]) {
        const bounds = new THREE.Box3().setFromCenterAndSize(new THREE.Vector3(3, 2, -5), new THREE.Vector3(...size));
        const camera = buildHeroCamera(bounds, aspect);
        let edge = 0;
        for (let i = 0; i < 8; i++) {
          const p = new THREE.Vector3(...["x", "y", "z"].map((axis, j) => (i & (1 << j) ? bounds.max : bounds.min)[axis]));
          p.project(camera);
          assert.ok(Math.abs(p.x) < .90 && Math.abs(p.y) < .90 && Math.abs(p.z) < 1, p.toArray().join());
          edge = Math.max(edge, Math.abs(p.x), Math.abs(p.y));
        }
        assert.ok(Math.abs(edge - .86) < 1e-6, String(edge));
      }
    } finally {
      for (const k of added) delete globalThis[k];
    }
  });
  mutationTests(factories);
  for (const detailed of [false, true]) {
    const level = detailed ? "model" : "concept";
    test("surface anatomy " + level, () => {
      for (const spec of characters) {
        const scene = factories.character(THREE, { category: "character", ...spec }, detailed);
        verifyProfile(scene);
        if (spec.art_style === "realistic") for (const side of ["Left", "Right"]) {
          const toes = scene.getObjectsByProperty("isMesh", true).filter(m => m.name.startsWith(side + "Toe"));
          assert.equal(toes.length, 5);
        }
      }
    });
    test("layered hair with back accessories " + level, () => {
      const spec = characters[1];
      for (const hair_style of ["twin_tails", "long_flowing", "high_ponytail", "wolf_cut"]) {
        for (const accessory of ["backpack", "katana"]) {
          const wardrobe = { ...spec.wardrobe, hair_style, accessory };
          verifyFit(factories.character(THREE, { category: "character", ...spec, wardrobe }, detailed));
        }
      }
    });
    test("wheel and door travel " + level, t =>
      verifyCar(factories.vehicle(THREE, { category: "vehicle", preset: "gt_hypercar" }, detailed), t));
    test("shrine terrace clearance " + level, t =>
      verifyShrine(factories.building(THREE, { category: "building", preset: "cyber_shrine" }, detailed), t));
    for (const spec of characters) test("fit corners " + (spec.label ?? spec.preset) + " " + level, () => {
      for (const build of ["broad", "slim", "regular", "athletic"]) for (let mask = 0; mask <= 16; mask++) {
        const proportions = mask === 16 ? {} : Object.fromEntries(["chest", "shoulder", "hip", "waist"].map((k, i) =>
          [k, mask & (1 << i) ? 1.30 : .75]));
        const scene = factories.character(THREE, { ...spec, category: "character", build, proportions }, detailed);
        if ((spec.wardrobe?.accessory ?? "thigh_pouch") === "thigh_pouch") {
          for (const key of ["Strap670", "Strap743", "Pouch"]) assert.ok(scene.getObjectByName(key)?.isMesh, key);
        }
        try { verifyFit(scene); }
        catch (error) { throw new Error(JSON.stringify({ build, proportions }) + " " + error.message, { cause: error }); }
      }
    });
  }
  for (const preset of cases.material) test(preset + " responds to each palette and surface control", () => {
    const hashes = new Set();
    const edits = [{}, ...["primary", "secondary", "accent"].map(k => ({ palette: { [k]: "#1adccc" } })),
      ...["winter", "gilded", "overgrown", "weathered"].map(world_variant => ({ world_variant }))];
    for (const edit of edits) {
      const scene = factories.material(THREE, { category: "material", preset, seed: 132, ...edit }, false);
      const hash = tileHash(scene);
      assert.ok(!hashes.has(hash), preset + " unchanged " + JSON.stringify(edit));
      hashes.add(hash);
      for (const axis of ["x", "z"]) verifySeams(scene.getObjectsByProperty("isMesh", true), axis);
    }
  });
}

if (!new URL(import.meta.url).searchParams.has("helpers")) clearanceTests();
