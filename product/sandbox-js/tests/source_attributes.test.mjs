import assert from "node:assert/strict";
import test from "node:test";
import * as THREE from "three";
import { collectCustomAttributes, computeVertexClasses, gatherCustomAttributes } from "../src/source_attributes.mjs";

function geometry() {
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(12), 3));
  geo.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(8), 2));
  geo.setAttribute("aT2aBakeLocalPos", new THREE.BufferAttribute(new Float32Array(12), 3));
  geo.setAttribute("vid", new THREE.BufferAttribute(new Uint32Array([7, 7, 9, 7]), 1));
  geo.setAttribute("tint", new THREE.BufferAttribute(new Float32Array([0.5, 1, 0.5, 1, 0.5, 1, 0.5, 2]), 2));
  return geo;
}

test("only attributes the pipeline does not carry itself are collected", () => {
  assert.deepEqual(collectCustomAttributes(geometry()).map((a) => a.name), ["tint", "vid"]);
});

test("vertices share a class only when every custom value is identical", () => {
  const classes = computeVertexClasses(collectCustomAttributes(geometry()), 4);
  assert.equal(classes[0], classes[1]);
  assert.equal(new Set(classes).size, 3);
});

test("interleaved attributes are read through their stride and offset", () => {
  const geo = geometry();
  const buffer = new THREE.InterleavedBuffer(new Float32Array([9, 1, 9, 2, 9, 3, 9, 4]), 2);
  geo.setAttribute("phase", new THREE.InterleavedBufferAttribute(buffer, 1, 1));
  assert.deepEqual([...collectCustomAttributes(geo).find((a) => a.name === "phase").array], [1, 2, 3, 4]);
});

test("gathering follows the source vertex of every conditioned vertex and keeps the type", () => {
  const out = new THREE.BufferGeometry();
  gatherCustomAttributes(THREE, out, collectCustomAttributes(geometry()), new Uint32Array([3, 2, 2]));
  assert.deepEqual([...out.getAttribute("vid").array], [7, 9, 9]);
  assert.ok(out.getAttribute("vid").array instanceof Uint32Array);
  assert.deepEqual([...out.getAttribute("tint").array], [0.5, 2, 0.5, 1, 0.5, 1]);
});
