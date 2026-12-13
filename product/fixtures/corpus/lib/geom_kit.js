import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { RoundedBoxGeometry } from "three/examples/jsm/geometries/RoundedBoxGeometry.js";
import { createNoise3D } from "simplex-noise";

export const V3 = (x, y, z) => new THREE.Vector3(x, y, z);

export function makeRng(seed) {
  let s = (seed >>> 0) || 1;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function latheGeo(pairs, segs = 20) {
  return new THREE.LatheGeometry(
    pairs.map(([r, y]) => new THREE.Vector2(Math.max(0.002, r), y)),
    segs,
  );
}

export function tubeGeo(pts, segs = 16, rad = 0.04, rSegs = 8, closed = false) {
  return new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), segs, rad, rSegs, closed);
}

export function boxGeo(w, h, d, pos = [0, 0, 0], rot = [0, 0, 0]) {
  const m = new THREE.Matrix4().compose(
    V3(pos[0], pos[1], pos[2]),
    new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])),
    V3(1, 1, 1),
  );
  return new THREE.BoxGeometry(w, h, d).applyMatrix4(m);
}

export function rboxGeo(w, h, d, segs = 2, r = 0.03, pos = [0, 0, 0], rot = [0, 0, 0]) {
  const m = new THREE.Matrix4().compose(
    V3(pos[0], pos[1], pos[2]),
    new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])),
    V3(1, 1, 1),
  );
  return new RoundedBoxGeometry(w, h, d, segs, r).applyMatrix4(m);
}

export function cylGeo(rt, rb, h, segs = 16, pos = [0, 0, 0], rot = [0, 0, 0]) {
  const m = new THREE.Matrix4().compose(
    V3(pos[0], pos[1], pos[2]),
    new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])),
    V3(1, 1, 1),
  );
  return new THREE.CylinderGeometry(rt, rb, h, segs).applyMatrix4(m);
}

export function extrudePoly(xyPts, depth, bevel = 0.01, segs = 2) {
  const sh = new THREE.Shape();
  sh.moveTo(xyPts[0][0], xyPts[0][1]);
  for (let i = 1; i < xyPts.length; i += 1) sh.lineTo(xyPts[i][0], xyPts[i][1]);
  sh.closePath();
  return new THREE.ExtrudeGeometry(sh, {
    depth,
    bevelEnabled: bevel > 0,
    bevelSize: bevel,
    bevelThickness: bevel,
    bevelSegments: segs,
    steps: 1,
  });
}

export function mergeSolid(list) {
  const prepped = [];
  for (const raw of list) {
    if (!raw) continue;
    const g = raw.index ? raw.toNonIndexed() : raw.clone();
    if (!g.getAttribute("normal")) g.computeVertexNormals();
    if (!g.getAttribute("uv")) {
      const cnt = g.getAttribute("position").count;
      g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(cnt * 2), 2));
    }
    for (const k of Object.keys(g.attributes)) {
      if (k !== "position" && k !== "normal" && k !== "uv") g.deleteAttribute(k);
    }
    prepped.push(g);
  }
  const out = mergeGeometries(prepped, false);
  for (const g of prepped) g.dispose();
  out.computeBoundingBox();
  out.computeBoundingSphere();
  return out;
}

export function addPart(parent, geo, mat, name, pos = null, rot = null, scale = null) {
  const m = new THREE.Mesh(geo, mat);
  m.name = name;
  if (pos) m.position.set(pos[0], pos[1], pos[2]);
  if (rot) m.rotation.set(rot[0], rot[1], rot[2]);
  if (scale) m.scale.set(scale[0], scale[1], scale[2]);
  parent.add(m);
  return m;
}

export function addStudioLights(scene) {
  const key = new THREE.DirectionalLight(0xfff4e0, 2.3);
  key.position.set(4.5, 7.5, 4.5);
  const fill = new THREE.DirectionalLight(0x88b4e6, 0.9);
  fill.position.set(-4.0, 3.5, -4.5);
  scene.add(key, fill, new THREE.HemisphereLight(0xdceeff, 0x3b332b, 0.75));
  return scene;
}

export function displacedRockGeo(radius, detail, seed, sx = 1, sy = 0.75, sz = 1, terrace = 0) {
  const noise3 = createNoise3D(makeRng(seed));
  const geo = new THREE.IcosahedronGeometry(radius, detail);
  const pos = geo.getAttribute("position");
  for (let i = 0; i < pos.count; i += 1) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    const z = pos.getZ(i);
    const n1 = noise3(x * 1.4, y * 1.4, z * 1.4);
    const n2 = noise3(x * 3.1 + 7.1, y * 3.1, z * 3.1 - 4.3) * 0.42;
    const ridge = 1.0 - Math.abs(noise3(x * 2.2 - 3.0, y * 2.2, z * 2.2 + 5.0));
    const f = 0.78 + n1 * 0.22 + n2 * 0.14 + ridge * 0.12;
    let ny = y * sy * f;
    if (terrace > 0) ny = Math.floor(ny * terrace + 0.5) / terrace * 0.35 + ny * 0.65;
    pos.setXYZ(i, x * sx * f, ny, z * sz * f);
  }
  geo.computeVertexNormals();
  return geo;
}

export function heightfieldSlabGeo(w, d, segX, segZ, heightFn, baseThick = 0.25) {
  const top = new THREE.PlaneGeometry(w, d, segX, segZ).rotateX(-Math.PI * 0.5);
  const tp = top.getAttribute("position");
  let minY = Infinity;
  for (let i = 0; i < tp.count; i += 1) {
    const h = heightFn(tp.getX(i), tp.getZ(i));
    tp.setY(i, h);
    if (h < minY) minY = h;
  }
  top.computeVertexNormals();
  const floorY = minY - baseThick;
  const sidePos = [];
  const sideUv = [];
  const pushSide = (ax, ay, az, bx, by, bz, cx, cy, cz, dx, dy, dz) => {
    sidePos.push(ax, ay, az, bx, by, bz, cx, cy, cz, ax, ay, az, cx, cy, cz, dx, dy, dz);
    sideUv.push(0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0, 0);
  };
  const cols = segX + 1;
  const rows = segZ + 1;
  const pt = (r, c) => {
    const idx = r * cols + c;
    return [tp.getX(idx), tp.getY(idx), tp.getZ(idx)];
  };
  for (let c = 0; c < segX; c += 1) {
    const a = pt(0, c);
    const b = pt(0, c + 1);
    pushSide(a[0], a[1], a[2], b[0], b[1], b[2], b[0], floorY, b[2], a[0], floorY, a[2]);
    const e = pt(segZ, c + 1);
    const f = pt(segZ, c);
    pushSide(e[0], e[1], e[2], f[0], f[1], f[2], f[0], floorY, f[2], e[0], floorY, e[2]);
  }
  for (let r = 0; r < segZ; r += 1) {
    const a = pt(r + 1, 0);
    const b = pt(r, 0);
    pushSide(a[0], a[1], a[2], b[0], b[1], b[2], b[0], floorY, b[2], a[0], floorY, a[2]);
    const e = pt(r, segX);
    const f = pt(r + 1, segX);
    pushSide(e[0], e[1], e[2], f[0], f[1], f[2], f[0], floorY, f[2], e[0], floorY, e[2]);
  }
  const skirt = new THREE.BufferGeometry();
  skirt.setAttribute("position", new THREE.Float32BufferAttribute(sidePos, 3));
  skirt.setAttribute("uv", new THREE.Float32BufferAttribute(sideUv, 2));
  skirt.computeVertexNormals();
  const bot = new THREE.PlaneGeometry(w, d, 1, 1).rotateX(Math.PI * 0.5).translate(0, floorY, 0);
  return mergeSolid([top, skirt, bot]);
}

export function gearWheelGeo(teeth, outerR, innerR, thick, holeR = 0.08) {
  const sh = new THREE.Shape();
  const step = (Math.PI * 2) / teeth;
  for (let i = 0; i < teeth; i += 1) {
    const a0 = i * step;
    const a1 = a0 + step * 0.18;
    const a2 = a0 + step * 0.42;
    const a3 = a0 + step * 0.6;
    const p = [
      [Math.cos(a0) * innerR, Math.sin(a0) * innerR],
      [Math.cos(a1) * outerR, Math.sin(a1) * outerR],
      [Math.cos(a2) * outerR, Math.sin(a2) * outerR],
      [Math.cos(a3) * innerR, Math.sin(a3) * innerR],
    ];
    if (i === 0) sh.moveTo(p[0][0], p[0][1]);
    else sh.lineTo(p[0][0], p[0][1]);
    sh.lineTo(p[1][0], p[1][1]);
    sh.lineTo(p[2][0], p[2][1]);
    sh.lineTo(p[3][0], p[3][1]);
  }
  sh.closePath();
  if (holeR > 0.01 && holeR < innerR * 0.85) {
    const hole = new THREE.Path();
    hole.absarc(0, 0, holeR, 0, Math.PI * 2, true);
    sh.holes.push(hole);
  }
  return new THREE.ExtrudeGeometry(sh, {
    depth: thick,
    bevelEnabled: true,
    bevelSize: Math.min(0.012, thick * 0.12),
    bevelThickness: Math.min(0.012, thick * 0.12),
    bevelSegments: 2,
    steps: 1,
  }).translate(0, 0, -thick * 0.5);
}

export function buildSkinnedLimbChain(name, height, radTop, radBot, boneCount, bendZ, mat) {
  const segsY = boneCount * 6;
  const geo = new THREE.CylinderGeometry(radTop, radBot, height, 14, segsY, false);
  geo.translate(0, height * 0.5, 0);
  const pos = geo.getAttribute("position");
  const segH = height / boneCount;
  const skinIdx = new Uint16Array(pos.count * 4);
  const skinWt = new Float32Array(pos.count * 4);
  for (let i = 0; i < pos.count; i += 1) {
    const y = Math.max(0, Math.min(height, pos.getY(i)));
    const f = y / segH;
    const b0 = Math.min(boneCount - 1, Math.floor(f));
    const b1 = Math.min(boneCount - 1, b0 + 1);
    const w1 = b0 === b1 ? 0 : f - b0;
    skinIdx[i * 4] = b0;
    skinIdx[i * 4 + 1] = b1;
    skinWt[i * 4] = 1 - w1;
    skinWt[i * 4 + 1] = w1;
  }
  geo.setAttribute("skinIndex", new THREE.Uint16BufferAttribute(skinIdx, 4));
  geo.setAttribute("skinWeight", new THREE.Float32BufferAttribute(skinWt, 4));

  const bones = [];
  let prev = null;
  for (let b = 0; b < boneCount; b += 1) {
    const bone = new THREE.Bone();
    bone.name = `${name}_bone_${b}`;
    bone.position.y = b === 0 ? 0 : segH;
    if (prev) prev.add(bone);
    bones.push(bone);
    prev = bone;
  }
  const mesh = new THREE.SkinnedMesh(geo, mat);
  mesh.name = name;
  mesh.add(bones[0]);
  const skel = new THREE.Skeleton(bones);
  mesh.bind(skel);
  for (let b = 1; b < boneCount; b += 1) {
    bones[b].rotation.z = bendZ * (b / boneCount);
  }
  mesh.updateMatrixWorld(true);
  skel.update();
  return mesh;
}

export function applyMorphSculpt(geo, ampX, ampY, seed) {
  const pos = geo.getAttribute("position");
  const delta = new Float32Array(pos.count * 3);
  for (let i = 0; i < pos.count; i += 1) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    const z = pos.getZ(i);
    const wave = Math.sin(y * 5.0 + seed) * Math.cos(x * 4.0 - z * 3.0);
    delta[i * 3] = x * ampX * wave;
    delta[i * 3 + 1] = y * ampY * (0.5 + 0.5 * wave);
    delta[i * 3 + 2] = z * ampX * wave;
  }
  geo.morphAttributes.position = [new THREE.Float32BufferAttribute(delta, 3)];
  geo.morphTargetsRelative = true;
  return geo;
}

export function addVertexColorGradient(geo, botHex, topHex) {
  const pos = geo.getAttribute("position");
  geo.computeBoundingBox();
  const lo = geo.boundingBox.min.y;
  const span = Math.max(1e-4, geo.boundingBox.max.y - lo);
  const c0 = new THREE.Color(botHex);
  const c1 = new THREE.Color(topHex);
  const tmp = new THREE.Color();
  const arr = new Float32Array(pos.count * 3);
  for (let i = 0; i < pos.count; i += 1) {
    const t = Math.max(0, Math.min(1, (pos.getY(i) - lo) / span));
    tmp.copy(c0).lerp(c1, t);
    arr[i * 3] = tmp.r;
    arr[i * 3 + 1] = tmp.g;
    arr[i * 3 + 2] = tmp.b;
  }
  geo.setAttribute("color", new THREE.Float32BufferAttribute(arr, 3));
  return geo;
}

export function buildInstancedCopies(geo, mat, transforms, colors = null, name = "instanced_parts") {
  const inst = new THREE.InstancedMesh(geo, mat, transforms.length);
  inst.name = name;
  const dummy = new THREE.Object3D();
  const col = new THREE.Color();
  for (let i = 0; i < transforms.length; i += 1) {
    const tr = transforms[i];
    dummy.position.set(tr.pos[0], tr.pos[1], tr.pos[2]);
    dummy.rotation.set(tr.rot?.[0] ?? 0, tr.rot?.[1] ?? 0, tr.rot?.[2] ?? 0);
    dummy.scale.set(tr.scale?.[0] ?? 1, tr.scale?.[1] ?? 1, tr.scale?.[2] ?? 1);
    dummy.updateMatrix();
    inst.setMatrixAt(i, dummy.matrix);
    if (colors && colors[i]) {
      inst.setColorAt(i, col.set(colors[i]));
    }
  }
  inst.instanceMatrix.needsUpdate = true;
  if (inst.instanceColor) inst.instanceColor.needsUpdate = true;
  return inst;
}
