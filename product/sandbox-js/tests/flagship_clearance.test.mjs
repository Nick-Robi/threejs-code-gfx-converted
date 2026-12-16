import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import * as THREE from "three";
import { MeshBVH } from "three-mesh-bvh";

export function verifyFit(root) {
  const identity = new THREE.Matrix4();
  const surfaces = names => names.flatMap(name => root.getObjectByName("T2A_Part_" + name)?.children || [])
    .filter(o => o.isMesh);
  const body = surfaces(["Body", "Face"]);
  const garments = surfaces(["Headwear", "Top", "Outerwear", "Bottom", "Footwear", "Accessory"]);
  const hair = surfaces(["Hair"]), layers = surfaces(["Top", "Outerwear", "Accessory"]);
  for (const m of [...body, ...hair, ...garments]) {
    m.geometry.computeBoundingBox();
    m.geometry.boundsTree = new MeshBVH(m.geometry, { indirect: true });
  }
  if (root.getObjectByName("off_shoulder_jacket")) for (const side of ["L", "R"]) {
    const drape = root.getObjectByName("DroppedShoulder_" + side);
    assert.equal(drape.material.name, "fabric#292d42");
    for (const name of ["Sleeve_" + side, "off_shoulder_jacket"]) {
      assert.ok(drape.geometry.boundsTree.intersectsGeometry(root.getObjectByName(name).geometry, identity), name);
    }
  }
  const top = surfaces(["Top"]), outer = surfaces(["Outerwear"]), lower = surfaces(["Bottom"]);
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

const characters = [
  { preset: "anime_vanguard", art_style: "anime", seed: 23 },
  { preset: "anime_shrine_maiden", art_style: "anime", seed: 2338942982,
    wardrobe: { hair_style: "twin_tails", headwear: "catears", top: "hoodie", outerwear: "cape",
      bottom: "pleated_skirt", footwear: "combat_boots", accessory: "katana" } },
  { preset: "realistic_atelier", art_style: "realistic", seed: 2781682471,
    wardrobe: { hair_style: "wolf_cut", headwear: "none", top: "blazer", outerwear: "none",
      bottom: "slacks", footwear: "loafers", accessory: "none" } },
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

export function clearanceTests(factories, materials) {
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
    for (const spec of characters) test("fit corners " + spec.preset + " " + level, () => {
      for (const build of ["broad", "slim"]) for (let mask = 0; mask < 16; mask++) {
        const proportions = Object.fromEntries(["chest", "shoulder", "hip", "waist"].map((k, i) =>
          [k, mask & (1 << i) ? 1.30 : .75]));
        const scene = factories.character(THREE, { ...spec, category: "character", build, proportions }, detailed);
        try { verifyFit(scene); }
        catch (error) { throw new Error(JSON.stringify({ build, proportions }) + " " + error.message, { cause: error }); }
      }
    });
  }
  for (const preset of materials) test(preset + " responds to each palette and surface control", () => {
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
