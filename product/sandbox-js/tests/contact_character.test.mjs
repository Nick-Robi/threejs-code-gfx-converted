import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import * as THREE from "three";
import { MeshBVH } from "three-mesh-bvh";

const source = ["character", "wardrobe"].map(name =>
  readFileSync(new URL("../../crates/t2a-ir/src/design/" + name + ".js", import.meta.url), "utf8")).join("\n");
const { buildAsset } = await import("data:text/javascript," + encodeURIComponent(source + "\nexport { buildAsset };"));
const spec = { primary: "#147e80", accent: "#edab4b", seed: 1337 };

function overlaps(a, b) {
  const tree = new MeshBVH(b);
  const face = new THREE.Triangle(), box = new THREE.Box3(), plane = new THREE.Plane();
  const normal = new THREE.Vector3(), center = new THREE.Vector3(), projected = new THREE.Vector3();
  const corners = [face.a, face.b, face.c];
  for (let i = 0; i < a.index.count; i += 3) {
    corners.forEach((v, j) => v.fromBufferAttribute(a.attributes.position, a.index.getX(i + j)));
    box.setFromPoints(corners).expandByScalar(0.001);
    face.getNormal(normal);
    face.getMidpoint(center);
    const samples = [center, ...corners.map(p => center.clone().lerp(p, 0.6))];
    if (tree.shapecast({
      intersectsBounds: bounds => bounds.intersectsBox(box),
      intersectsTriangle(other) {
        other.getPlane(plane);
        if (normal.dot(plane.normal) < 0.999) return false;
        return samples.some(p => Math.abs(plane.distanceToPoint(p)) <= 0.001 &&
          other.containsPoint(plane.projectPoint(p, projected)));
      },
    })) return true;
  }
  return false;
}

function check(options, detailed, scene = buildAsset(THREE, { ...spec, ...options }, detailed)) {
  scene.updateMatrixWorld(true);
  function world(name) {
    const mesh = scene.getObjectByName(name);
    assert.ok(mesh?.isMesh, name);
    return mesh.geometry.clone().applyMatrix4(mesh.matrixWorld);
  }
  function separate(a, b) {
    const left = world(a), right = world(b);
    assert.ok(!overlaps(left, right) && !overlaps(right, left), a + " overlaps " + b);
  }
  if (options.kind === "character") {
    for (const side of ["Left", "Right"]) {
      separate(side + "Gaiter_leather", side + "Boot_leather");
      separate(side + "Gaiter_leather", side + "Gaiter_trim");
      if (detailed) {
        separate(side + "Cargo_shell", side + "Cargo_ink");
        separate(side + "Boot_ink", side + "Boot_ivory");
      }
    }
    if (detailed) separate("FlightJacket_twill", "FlightJacket_brass");
  }
  if (options.accessory === "hat") {
    separate("OfficerCap_shell", "OfficerCap_trim");
    separate("WingPin_brass", "WingPin_ink");
  }
  if (options.accessory === "backpack" && (detailed || options.kind === "prop")) {
    if (detailed) separate("Rucksack_trim", "Thermos_ink");
    separate("Compression_trim", "Compression_ink");
    if (options.kind === "character") separate("Harness_trim", "FlightJacket_shell");
  }
}

for (const detailed of [false, true]) {
  const level = detailed ? "model" : "concept";
  for (const accessory of ["hat", "backpack"]) {
    test(level + " standalone " + accessory + " trim clears its backing", () =>
      check({ kind: "prop", style: accessory, accessory, build: "regular", height: 1.8 }, detailed));
    for (const build of ["slim", "regular", "broad"]) {
      const style = accessory === "hat" ? "pilot" : "explorer";
      test([level, build, style, "has no coplanar clothing details"].join(" "), () => {
        for (const height of [1.3, 1.8, 2.3]) check({ kind: "character", style, accessory, build, height }, detailed);
      });
    }
  }
}

test("concept backpack rejects a coplanar compression panel", () => {
  const options = { kind: "prop", style: "backpack", accessory: "backpack", build: "regular", height: 1.8 };
  const scene = buildAsset(THREE, { ...spec, ...options }, false);
  check(options, false, scene);
  scene.getObjectByName("Compression_ink").geometry = scene.getObjectByName("Compression_trim").geometry.clone();
  assert.throws(() => check(options, false, scene), /Compression_trim overlaps Compression_ink/);
});
