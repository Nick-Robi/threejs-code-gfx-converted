import * as THREE from "three/webgpu";
import {
  abs, clamp, cos, float, mix, mx_fractal_noise_float, mx_noise_float,
  mx_worley_noise_float, normalLocal, normalWorld, positionLocal, positionWorld, pow, sin, smoothstep, vec3,
} from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";

const v3 = (x, y, z) => new THREE.Vector3(x, y, z);
const xform = (geo, pos = [0, 0, 0], rot = [0, 0, 0], scl = [1, 1, 1]) => geo.applyMatrix4(
  new THREE.Matrix4().compose(v3(pos[0], pos[1], pos[2]), new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])), v3(scl[0], scl[1], scl[2])),
);
const turnProfile = (pts, segs = 64) => new THREE.LatheGeometry(pts.map(([r, y]) => new THREE.Vector2(Math.max(0.001, r), y)), segs);
const sweepSpline = (pts, segs = 32, rad = 0.02, rSegs = 12, closed = false) => new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts, closed), segs, rad, rSegs, closed);
const block = (w, h, d, pos = [0, 0, 0], rot = [0, 0, 0]) => xform(new THREE.BoxGeometry(w, h, d), pos, rot);
const rod = (rt, rb, h, segs = 20, pos = [0, 0, 0], rot = [0, 0, 0]) => xform(new THREE.CylinderGeometry(rt, rb, h, segs), pos, rot);
const nodePbr = (opts, colorNode, roughnessNode, metalnessNode, emissiveNode = null) => Object.assign(
  new THREE.MeshPhysicalNodeMaterial(opts),
  { colorNode, roughnessNode, metalnessNode },
  emissiveNode ? { emissiveNode } : {},
);

function weldParts(parts) {
  const ready = [];
  for (const src of parts) {
    if (!src) continue;
    const g = src.index ? src.toNonIndexed() : src.clone();
    if (!g.getAttribute("normal")) g.computeVertexNormals();
    if (!g.getAttribute("uv")) g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(g.getAttribute("position").count * 2), 2));
    for (const key of Object.keys(g.attributes)) if (key !== "position" && key !== "normal" && key !== "uv") g.deleteAttribute(key);
    ready.push(g);
  }
  const merged = mergeGeometries(ready, false);
  for (const g of ready) g.dispose();
  merged.computeBoundingBox();
  merged.computeBoundingSphere();
  return merged;
}

function involuteGear(teeth, pitchR, thick, hubR, spokeCount = 5) {
  const shape = new THREE.Shape();
  const step = (Math.PI * 2) / teeth;
  const [rootR, tipR] = [pitchR - Math.min(0.024, pitchR * 0.11), pitchR + Math.min(0.022, pitchR * 0.1)];
  for (let i = 0; i < teeth; i += 1) {
    const a = i * step;
    const pts = [
      [Math.cos(a) * rootR, Math.sin(a) * rootR], [Math.cos(a + step * 0.14) * rootR, Math.sin(a + step * 0.14) * rootR],
      [Math.cos(a + step * 0.24) * pitchR, Math.sin(a + step * 0.24) * pitchR], [Math.cos(a + step * 0.33) * tipR, Math.sin(a + step * 0.33) * tipR],
      [Math.cos(a + step * 0.51) * tipR, Math.sin(a + step * 0.51) * tipR], [Math.cos(a + step * 0.6) * pitchR, Math.sin(a + step * 0.6) * pitchR],
      [Math.cos(a + step * 0.7) * rootR, Math.sin(a + step * 0.7) * rootR],
    ];
    if (i === 0) shape.moveTo(pts[0][0], pts[0][1]);
    else shape.lineTo(pts[0][0], pts[0][1]);
    for (let k = 1; k < pts.length; k += 1) shape.lineTo(pts[k][0], pts[k][1]);
  }
  shape.closePath();
  const bore = new THREE.Path();
  bore.absarc(0, 0, hubR * 0.42, 0, Math.PI * 2, true);
  shape.holes.push(bore);
  const [winOuter, winInner] = [rootR * 0.8, hubR * 1.15];
  if (spokeCount >= 3 && winOuter > winInner + 0.025) {
    const wStep = (Math.PI * 2) / spokeCount;
    for (let s = 0; s < spokeCount; s += 1) {
      const [a0, a1] = [s * wStep + wStep * 0.16, (s + 1) * wStep - wStep * 0.16];
      if (a1 <= a0 + 0.12) continue;
      const hole = new THREE.Path();
      hole.moveTo(Math.cos(a0) * winInner, Math.sin(a0) * winInner);
      for (let q = 0; q <= 6; q += 1) hole.lineTo(Math.cos(a0 + ((a1 - a0) * q) / 6) * winOuter, Math.sin(a0 + ((a1 - a0) * q) / 6) * winOuter);
      for (let q = 6; q >= 0; q -= 1) hole.lineTo(Math.cos(a0 + ((a1 - a0) * q) / 6) * winInner, Math.sin(a0 + ((a1 - a0) * q) / 6) * winInner);
      hole.closePath();
      shape.holes.push(hole);
    }
  }
  const bev = Math.min(0.0045, thick * 0.16);
  return new THREE.ExtrudeGeometry(shape, { depth: thick, bevelEnabled: true, bevelSize: bev, bevelThickness: bev, bevelSegments: 2, curveSegments: 4, steps: 1 }).translate(0, 0, -thick * 0.5);
}

function ringBandGeo(radius, width, thick, radialSegs = 88) {
  const [hw, ht, ch] = [width * 0.5, thick * 0.5, Math.min(width, thick) * 0.18];
  return turnProfile([
    [radius - ht, -hw + ch], [radius - ht + ch, -hw], [radius + ht - ch, -hw],
    [radius + ht, -hw + ch], [radius + ht, hw - ch], [radius + ht - ch, hw],
    [radius - ht + ch, hw], [radius - ht, hw - ch], [radius - ht, -hw + ch],
  ], radialSegs);
}

function helicalCoilGeo(p0, p1, turns, radius, wireR, segs = 84) {
  const delta = p1.clone().sub(p0);
  const [len, dir] = [delta.length(), delta.clone().normalize()];
  const u = new THREE.Vector3().crossVectors(dir, Math.abs(dir.y) < 0.9 ? v3(0, 1, 0) : v3(1, 0, 0)).normalize();
  const w = new THREE.Vector3().crossVectors(dir, u).normalize();
  const pts = Array.from({ length: segs + 1 }, (_, i) => {
    const [t, ang] = [i / segs, (i / segs) * turns * Math.PI * 2];
    return p0.clone().addScaledVector(dir, t * len).addScaledVector(u, Math.cos(ang) * radius).addScaledVector(w, Math.sin(ang) * radius);
  });
  return sweepSpline(pts, segs, wireR, 8, false);
}

function createChronometerMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(3.4), 3, 2.0, 0.5).mul(0.5).add(0.5);
  const fine = mx_noise_float(positionWorld.mul(11.0)).mul(0.5).add(0.5);
  const worley = clamp(mx_worley_noise_float(positionWorld.mul(7.5)), 0.0, 1.0);
  const goldVein = smoothstep(0.76, 0.94, float(1.0).sub(abs(sin(positionWorld.x.mul(4.5).add(positionWorld.z.mul(3.8)).add(fbm.mul(3.6))))));
  const whiteVein = smoothstep(0.72, 0.92, float(1.0).sub(abs(cos(positionWorld.z.mul(5.2).sub(fbm.mul(2.8))))));
  const woodGrain = sin(positionWorld.x.mul(16.0).add(positionWorld.z.mul(8.0)).add(fbm.mul(2.5))).mul(0.5).add(0.5);
  const engineTurn = sin(positionWorld.x.mul(18.0)).mul(cos(positionWorld.z.mul(18.0))).mul(0.5).add(0.5);
  const patina = smoothstep(0.25, 0.78, fbm.add(normalWorld.y.mul(-0.18)));
  const blueShift = sin(positionWorld.y.mul(10.0).add(fine.mul(1.5))).mul(0.5).add(0.5);
  const ticks = smoothstep(0.55, 0.88, abs(sin(positionWorld.x.mul(16.0).add(positionWorld.z.mul(16.0)))));
  const studTier = smoothstep(-0.05, 0.05, sin(positionWorld.x.mul(7.5).add(positionWorld.z.mul(6.5))));
  const granules = float(1.0).sub(clamp(mx_worley_noise_float(positionLocal.mul(18.0)), 0.0, 1.0));
  const sunMat = nodePbr(
    { name: "helios_displaced_corona_gold", clearcoat: 0.55, clearcoatRoughness: 0.2 },
    mix(vec3(0.92, 0.36, 0.06), vec3(1.0, 0.88, 0.42), granules),
    float(0.22),
    float(0.35),
    mix(vec3(0.98, 0.34, 0.05), vec3(1.0, 0.84, 0.32), granules).mul(granules.mul(2.4).add(1.15)),
  );
  const flareDisp = sin(positionLocal.x.mul(26.0)).mul(cos(positionLocal.y.mul(24.0))).mul(sin(positionLocal.z.mul(26.0))).mul(0.011);
  sunMat.positionNode = positionLocal.add(normalLocal.mul(flareDisp));

  const terraNoise = mx_fractal_noise_float(positionWorld.mul(14.0), 4, 2.15, 0.5).mul(0.5).add(0.5);
  const [landMask, polarMask] = [smoothstep(0.48, 0.56, terraNoise), smoothstep(0.72, 0.9, abs(normalWorld.y))];
  const saturnBands = sin(positionWorld.y.mul(48.0).add(terraNoise.mul(2.4))).mul(0.5).add(0.5);

  return {
    marbleMat: nodePbr({ name: "nero_marquina_veined_marble", clearcoat: 0.84, clearcoatRoughness: 0.12, ior: 1.56 }, mix(mix(vec3(0.055, 0.06, 0.07), vec3(0.76, 0.75, 0.72), whiteVein.mul(0.65)), vec3(0.83, 0.65, 0.26), goldVein.mul(0.85)), clamp(float(0.16).add(fbm.mul(0.14)).sub(goldVein.mul(0.08)), 0.08, 0.36), clamp(goldVein.mul(0.88), 0.02, 0.9)),
    mahoganyMat: nodePbr({ name: "ebonized_rosewood_trim", clearcoat: 0.76, clearcoatRoughness: 0.18, ior: 1.52 }, mix(vec3(0.11, 0.045, 0.03), vec3(0.27, 0.1, 0.055), woodGrain), clamp(float(0.24).add(woodGrain.mul(0.12)), 0.16, 0.42), float(0.03)),
    brassMat: nodePbr({ name: "guilloche_horological_brass", clearcoat: 0.68, clearcoatRoughness: 0.16, ior: 1.58 }, mix(vec3(0.88, 0.71, 0.33), vec3(0.56, 0.41, 0.16), patina.mul(0.45).add(engineTurn.mul(0.14))), clamp(float(0.17).add(patina.mul(0.16)).add(engineTurn.mul(0.06)), 0.12, 0.42), float(0.94)),
    castBronzeMat: nodePbr({ name: "antiqued_meridian_bronze", clearcoat: 0.45, clearcoatRoughness: 0.28 }, mix(vec3(0.42, 0.3, 0.16), vec3(0.68, 0.52, 0.25), fine.mul(0.65).add(normalWorld.y.mul(0.2))), clamp(float(0.28).add(fbm.mul(0.2)), 0.2, 0.54), float(0.89)),
    bluedSteelMat: nodePbr({ name: "heat_blued_chronometer_steel", clearcoat: 0.82, clearcoatRoughness: 0.11 }, mix(vec3(0.11, 0.2, 0.46), vec3(0.24, 0.42, 0.72), blueShift), clamp(float(0.14).add(fine.mul(0.08)), 0.1, 0.26), float(0.95)),
    silverScaleMat: nodePbr({ name: "engraved_sterling_vernier", clearcoat: 0.72, clearcoatRoughness: 0.14 }, mix(vec3(0.86, 0.88, 0.91), vec3(0.18, 0.2, 0.24), ticks.mul(0.72)), clamp(float(0.16).add(ticks.mul(0.28)), 0.12, 0.48), clamp(float(0.95).sub(ticks.mul(0.25)), 0.65, 0.96)),
    studMat: nodePbr({ name: "celestial_star_stud_alloy", clearcoat: 0.88, clearcoatRoughness: 0.1 }, mix(vec3(0.86, 0.89, 0.95), vec3(0.96, 0.78, 0.34), studTier), float(0.14), float(0.94), mix(vec3(0.12, 0.45, 0.95), vec3(0.95, 0.55, 0.12), studTier).mul(float(1.45))),
    rubyMat: nodePbr({ name: "corundum_jewel_bearing", clearcoat: 0.96, clearcoatRoughness: 0.05, ior: 1.77 }, mix(vec3(0.48, 0.03, 0.09), vec3(0.88, 0.09, 0.22), float(1.0).sub(worley)), float(0.08), float(0.12), vec3(0.65, 0.04, 0.12).mul(pow(float(1.0).sub(worley), float(2.2)).mul(1.35))),
    sunMat,
    earthMat: nodePbr({ name: "tellurion_enameled_globe", clearcoat: 0.9, clearcoatRoughness: 0.09, ior: 1.52 }, mix(mix(vec3(0.05, 0.2, 0.48), mix(vec3(0.14, 0.42, 0.2), vec3(0.56, 0.45, 0.26), smoothstep(0.58, 0.82, terraNoise)), landMask), vec3(0.92, 0.95, 0.98), polarMask), clamp(mix(float(0.11), float(0.52), landMask), 0.09, 0.58), float(0.08)),
    gasPlanetMat: nodePbr({ name: "banded_jovian_agate", clearcoat: 0.78, clearcoatRoughness: 0.14, sheen: 0.35, sheenRoughness: 0.5 }, mix(vec3(0.52, 0.34, 0.18), vec3(0.88, 0.74, 0.48), saturnBands), clamp(float(0.2).add(saturnBands.mul(0.14)), 0.15, 0.4), float(0.14)),
  };
}

function buildOctagonalPlinth(mats) {
  const group = Object.assign(new THREE.Group(), { name: "chronometer_plinth_base" });
  const marble = [
    rod(0.76, 0.82, 0.11, 8, [0, 0.095, 0], [0, Math.PI / 8, 0]),
    rod(0.64, 0.7, 0.09, 8, [0, 0.215, 0], [0, Math.PI / 8, 0]),
    turnProfile([[0.02, 0.26], [0.58, 0.26], [0.6, 0.285], [0.55, 0.31], [0.52, 0.32], [0.02, 0.32]], 56),
  ];
  const wood = [
    rod(0.72, 0.74, 0.04, 8, [0, 0.16, 0], [0, Math.PI / 8, 0]),
    turnProfile([[0.48, 0.315], [0.54, 0.315], [0.55, 0.345], [0.47, 0.355], [0.45, 0.33]], 56),
  ];
  const bronze = [];
  const silver = [ringBandGeo(0.41, 0.014, 0.075, 72).translate(0, 0.322, 0)];
  for (let i = 0; i < 8; i += 1) {
    const a = (i / 8) * Math.PI * 2 + Math.PI / 8;
    const [cx, cz] = [Math.cos(a), Math.sin(a)];
    if (i % 2 === 0) {
      bronze.push(
        sweepSpline([v3(cx * 0.65, 0.175, cz * 0.65), v3(cx * 0.79, 0.145, cz * 0.79), v3(cx * 0.87, 0.065, cz * 0.87), v3(cx * 0.83, 0.035, cz * 0.83)], 26, 0.034, 14),
        turnProfile([[0.004, 0], [0.046, 0.012], [0.052, 0.044], [0.03, 0.075], [0.004, 0.086]], 24).translate(cx * 0.84, 0.0, cz * 0.84),
        rod(0.022, 0.022, 0.12, 18, [cx * 0.8, 0.095, cz * 0.8]),
        new THREE.TorusGeometry(0.034, 0.009, 12, 24).rotateX(Math.PI * 0.5).translate(cx * 0.8, 0.15, cz * 0.8),
      );
    }
    const nLen = i % 2 === 0 ? 0.36 : 0.25;
    silver.push(xform(new THREE.ConeGeometry(0.022, nLen, 6), [cx * nLen * 0.5, 0.324, cz * nLen * 0.5], [Math.PI * 0.5, 0, -a + Math.PI * 0.5]));
  }
  group.add(
    Object.assign(new THREE.Mesh(weldParts(marble), mats.marbleMat), { name: "nero_marble_pedestal" }),
    Object.assign(new THREE.Mesh(weldParts(wood), mats.mahoganyMat), { name: "rosewood_inlay_molding" }),
    Object.assign(new THREE.Mesh(weldParts(bronze), mats.castBronzeMat), { name: "griffin_scroll_feet_and_levelers" }),
    Object.assign(new THREE.Mesh(weldParts(silver), mats.silverScaleMat), { name: "compass_rose_dial" }),
  );
  return group;
}

function buildTourbillonVault(mats) {
  const group = Object.assign(new THREE.Group(), { name: "tourbillon_vault_pivot" });
  group.position.set(0, 0.34, 0);
  const brass = [
    turnProfile([[0.03, 0], [0.43, 0], [0.45, 0.025], [0.42, 0.045], [0.03, 0.045]], 64),
    turnProfile([[0.03, 0.33], [0.41, 0.33], [0.43, 0.355], [0.37, 0.385], [0.22, 0.405], [0.03, 0.41]], 64),
    helicalCoilGeo(v3(-0.26, 0.05, 0.16), v3(-0.26, 0.32, 0.16), 7.5, 0.036, 0.0075, 88),
    helicalCoilGeo(v3(0.26, 0.05, 0.16), v3(0.26, 0.32, 0.16), 7.5, 0.036, 0.0075, 88),
  ];
  const steel = [rod(0.026, 0.026, 0.44, 24, [0, 0.22, 0]), helicalCoilGeo(v3(0, 0.075, 0), v3(0, 0.125, 0), 5.5, 0.13, 0.008, 92)];
  const rubies = [];
  for (let p = 0; p < 6; p += 1) {
    const a = (p / 6) * Math.PI * 2;
    brass.push(turnProfile([[0.014, 0.04], [0.028, 0.06], [0.02, 0.18], [0.028, 0.3], [0.016, 0.335]], 20).translate(Math.cos(a) * 0.385, 0, Math.sin(a) * 0.385));
  }
  const gearSpecs = [
    [34, 0.21, 0.022, 0.055, 6, [0, 0.16, 0], [Math.PI * 0.5, 0, 0], true],
    [26, 0.155, 0.02, 0.045, 5, [0, 0.245, 0], [Math.PI * 0.5, 0.2, 0], false],
    [22, 0.125, 0.018, 0.038, 5, [0.185, 0.185, -0.06], [Math.PI * 0.5, 0.35, 0], true],
    [20, 0.115, 0.018, 0.035, 4, [-0.185, 0.205, -0.06], [Math.PI * 0.5, -0.25, 0], true],
    [18, 0.098, 0.016, 0.032, 4, [0, 0.275, -0.175], [Math.PI * 0.5, 0.12, 0], false],
    [24, 0.135, 0.018, 0.04, 5, [0.15, 0.13, 0.13], [Math.PI * 0.5, 0.48, 0], true],
    [16, 0.086, 0.018, 0.028, 3, [-0.15, 0.13, 0.13], [0, 0, 0], false],
  ];
  for (const [teeth, pr, th, hr, sp, pos, rot, isBrass] of gearSpecs) {
    (isBrass ? brass : steel).push(xform(involuteGear(teeth, pr, th, hr, sp), pos, rot));
    if (pos[0] !== 0 || pos[2] !== 0) steel.push(rod(0.012, 0.012, 0.29, 14, [pos[0], 0.19, pos[2]]));
    for (const ry of [0.046, 0.331]) {
      rubies.push(new THREE.OctahedronGeometry(0.022, 1).scale(1, 0.55, 1).translate(pos[0], ry, pos[2]));
    }
  }
  group.add(
    Object.assign(new THREE.Mesh(weldParts(brass), mats.brassMat), { name: "tourbillon_brass_geartrain" }),
    Object.assign(new THREE.Mesh(weldParts(steel), mats.bluedSteelMat), { name: "blued_arbors_and_mainspring" }),
    Object.assign(new THREE.Mesh(weldParts(rubies), mats.rubyMat), { name: "corundum_jewel_chatons" }),
  );
  return group;
}

function buildMeridianCradleAndVernier(mats) {
  const group = Object.assign(new THREE.Group(), { name: "meridian_cradle_pivot" });
  group.position.set(0, 0.75, 0);
  const centerY = 0.86;
  const bronze = [turnProfile([[0.02, -0.02], [0.16, 0], [0.13, 0.06], [0.085, 0.13], [0.11, 0.17], [0.02, 0.19]], 40)];
  for (const s of [-1, 1]) {
    const scrollA = Array.from({ length: 28 }, (_, i) => {
      const [t, a] = [i / 27, -Math.PI * 0.5 + (i / 27) * Math.PI * 0.56];
      const r = 1.06 + Math.sin(t * Math.PI * 2) * 0.035;
      return v3(s * Math.cos(a) * r, centerY + Math.sin(a) * r, 0);
    });
    const scrollB = Array.from({ length: 22 }, (_, i) => v3(s * (0.1 + (i / 21) * 0.69 + Math.sin((i / 21) * Math.PI) * 0.08), 0.08 + (i / 21) * 0.16, 0));
    bronze.push(
      sweepSpline(scrollA, 52, 0.034, 16),
      sweepSpline(scrollB, 32, 0.024, 12),
      rod(0.012, 0.012, 0.05, 12, [s * 0.84, centerY - 0.54, 0.02], [Math.PI * 0.5, 0, 0]),
      turnProfile([[0.01, -0.05], [0.058, -0.03], [0.064, 0], [0.058, 0.03], [0.01, 0.05]], 28).rotateZ(Math.PI * 0.5).translate(s * 1.06, centerY, 0),
    );
  }
  const fullVernier = new THREE.TorusGeometry(1.015, 0.018, 16, 120);
  const idxCount = fullVernier.index.count;
  const arcStart = Math.floor(idxCount * 0.55) - (Math.floor(idxCount * 0.55) % 6);
  const arcCount = Math.floor(idxCount * 0.4) - (Math.floor(idxCount * 0.4) % 6);
  fullVernier.setDrawRange(arcStart, arcCount);
  const vernierMesh = Object.assign(new THREE.Mesh(fullVernier, mats.silverScaleMat), { name: "clipped_declination_vernier_arc" });
  vernierMesh.position.set(0, centerY, 0.044);
  group.add(Object.assign(new THREE.Mesh(weldParts(bronze), mats.castBronzeMat), { name: "meridian_scroll_yoke" }), vernierMesh);
  return group;
}

function buildGimbalArmillaryAndOrrery(mats) {
  const root = Object.assign(new THREE.Group(), { name: "equatorial_ring_pivot" });
  root.position.set(0, 1.61, 0);
  const outerBrass = [
    ringBandGeo(0.95, 0.062, 0.032, 96), ringBandGeo(0.95, 0.062, 0.032, 96).rotateZ(Math.PI * 0.5),
    rod(0.036, 0.048, 0.16, 24, [0, 1.02, 0]), new THREE.TorusGeometry(0.065, 0.016, 14, 32).translate(0, 1.12, 0),
  ];
  for (let d = 0; d < 24; d += 1) {
    const a = (d / 24) * Math.PI * 2;
    outerBrass.push(block(0.014, 0.042, 0.072, [Math.cos(a) * 0.95, 0, Math.sin(a) * 0.95], [0, -a, 0]));
  }
  root.add(Object.assign(new THREE.Mesh(weldParts(outerBrass), mats.brassMat), { name: "outer_equatorial_and_meridian_rings" }));

  const ecliptic = Object.assign(new THREE.Group(), { name: "ecliptic_zodiac_ring_pivot" });
  ecliptic.rotation.set(0.409, 0.22, 0.08);
  const zodiacSilver = [ringBandGeo(0.835, 0.105, 0.024, 96)];
  const zodiacBrass = [ringBandGeo(0.848, 0.018, 0.034, 96).translate(0, 0.052, 0), ringBandGeo(0.848, 0.018, 0.034, 96).translate(0, -0.052, 0)];
  for (let z = 0; z < 12; z += 1) {
    const a = (z / 12) * Math.PI * 2;
    zodiacBrass.push(
      block(0.036, 0.082, 0.14, [Math.cos(a) * 0.842, 0, Math.sin(a) * 0.842], [0, -a + Math.PI * 0.5, 0]),
      involuteGear(12, 0.032, 0.01, 0.01, 0).rotateY(-a + Math.PI * 0.5).translate(Math.cos(a) * 0.858, 0, Math.sin(a) * 0.858),
    );
  }
  ecliptic.add(
    Object.assign(new THREE.Mesh(weldParts(zodiacSilver), mats.silverScaleMat), { name: "ecliptic_engraved_zodiac_band" }),
    Object.assign(new THREE.Mesh(weldParts(zodiacBrass), mats.brassMat), { name: "zodiac_cartouche_medallions" }),
  );

  const studGeo = turnProfile([[0.002, 0], [0.021, 0.006], [0.015, 0.022], [0.024, 0.034], [0.002, 0.052]], 18);
  const studCount = 24;
  const studs = Object.assign(new THREE.InstancedMesh(studGeo, mats.studMat, studCount), { name: "celestial_zodiac_star_studs" });
  const dummy = new THREE.Object3D();
  for (let i = 0; i < studCount; i += 1) {
    const a = (i / studCount) * Math.PI * 2 + 0.13;
    dummy.position.set(Math.cos(a) * 0.848, i % 2 === 0 ? 0.062 : -0.062, Math.sin(a) * 0.848);
    dummy.rotation.set(i % 2 === 0 ? 0 : Math.PI, -a, 0);
    dummy.updateMatrix();
    studs.setMatrixAt(i, dummy.matrix);
  }
  studs.instanceMatrix.needsUpdate = true;
  ecliptic.add(studs);

  const colure = Object.assign(new THREE.Group(), { name: "colure_solstice_ring_pivot" });
  colure.rotation.set(-0.28, 0.54, 0.31);
  const colureSteel = [ringBandGeo(0.705, 0.044, 0.024, 88), ringBandGeo(0.705, 0.044, 0.024, 88).rotateX(Math.PI * 0.5), rod(0.011, 0.011, 1.44, 16, [0, 0, 0])];
  colure.add(Object.assign(new THREE.Mesh(weldParts(colureSteel), mats.bluedSteelMat), { name: "blued_solstice_colure_cage" }));
  ecliptic.add(colure);
  root.add(ecliptic);

  const orrery = Object.assign(new THREE.Group(), { name: "orrery_sun_hub" });
  const sunRays = Array.from({ length: 14 }, (_, r) => {
    const phi = Math.acos(1 - (2 * (r + 0.5)) / 14);
    const theta = Math.PI * (1 + Math.sqrt(5)) * r;
    const dir = v3(Math.sin(phi) * Math.cos(theta), Math.cos(phi), Math.sin(phi) * Math.sin(theta));
    const e = new THREE.Euler().setFromQuaternion(new THREE.Quaternion().setFromUnitVectors(v3(0, 1, 0), dir));
    return xform(new THREE.ConeGeometry(0.024, 0.095, 10), [dir.x * 0.17, dir.y * 0.17, dir.z * 0.17], [e.x, e.y, e.z]);
  });
  orrery.add(
    Object.assign(new THREE.Mesh(new THREE.IcosahedronGeometry(0.145, 4), mats.sunMat), { name: "helios_displaced_sun_sphere" }),
    Object.assign(new THREE.Mesh(weldParts(sunRays), mats.brassMat), { name: "solar_prominence_spokes" }),
  );

  const armBrass = [turnProfile([[0.015, -0.22], [0.068, -0.2], [0.052, -0.11], [0.044, 0], [0.055, 0.09], [0.015, 0.12]], 36)];
  const planets = [
    { r: 0.26, ang: 0.4, y: -0.06, rad: 0.032, mat: mats.castBronzeMat, name: "planet_mercury" },
    { r: 0.35, ang: 1.75, y: 0.04, rad: 0.048, mat: mats.gasPlanetMat, name: "planet_venus" },
    { r: 0.46, ang: 3.05, y: 0.09, rad: 0.058, mat: mats.earthMat, name: "planet_tellurion_earth", moon: true },
    { r: 0.55, ang: 4.35, y: -0.08, rad: 0.042, mat: mats.rubyMat, name: "planet_mars" },
    { r: 0.63, ang: 5.55, y: 0.02, rad: 0.072, mat: mats.gasPlanetMat, name: "planet_saturn", ring: true },
  ];
  for (const p of planets) {
    const [px, pz] = [Math.cos(p.ang) * p.r, Math.sin(p.ang) * p.r];
    armBrass.push(
      sweepSpline([v3(Math.cos(p.ang) * 0.05, -0.14, Math.sin(p.ang) * 0.05), v3(px * 0.52, -0.17, pz * 0.52), v3(px * 0.88, p.y - 0.09, pz * 0.88), v3(px, p.y - p.rad * 0.9, pz)], 26, 0.011, 10),
      new THREE.TorusGeometry(p.rad * 1.24, 0.005, 10, 32).rotateX(Math.PI * 0.5).translate(px, p.y, pz),
    );
    const sphere = Object.assign(new THREE.Mesh(new THREE.SphereGeometry(p.rad, 36, 26), p.mat), { name: p.name });
    sphere.position.set(px, p.y, pz);
    orrery.add(sphere);
    if (p.moon) {
      const [mx, mz] = [px + 0.095, pz + 0.045];
      armBrass.push(sweepSpline([v3(px, p.y - 0.05, pz), v3(mx, p.y + 0.03, mz)], 14, 0.006, 8));
      const moon = Object.assign(new THREE.Mesh(new THREE.SphereGeometry(0.019, 22, 16), mats.silverScaleMat), { name: "tellurion_lunar_orb" });
      moon.position.set(mx, p.y + 0.045, mz);
      orrery.add(moon);
    }
    if (p.ring) {
      const ringMesh = Object.assign(new THREE.Mesh(turnProfile([[0.094, -0.003], [0.132, -0.003], [0.132, 0.003], [0.094, 0.003], [0.094, -0.003]], 56), mats.brassMat), { name: "saturn_cassini_ring" });
      ringMesh.position.set(px, p.y, pz);
      ringMesh.rotation.set(0.38, 0.2, -0.24);
      orrery.add(ringMesh);
    }
  }
  orrery.add(Object.assign(new THREE.Mesh(weldParts(armBrass), mats.brassMat), { name: "orrery_swan_neck_arms" }));
  root.add(orrery);

  const alidade = Object.assign(new THREE.Group(), { name: "alidade_telescope_pivot" });
  alidade.rotation.set(-0.34, 0.62, 0.18);
  const scopeParts = [
    turnProfile([[0.018, -0.56], [0.032, -0.55], [0.026, -0.34], [0.034, -0.33], [0.034, 0.28], [0.046, 0.3], [0.048, 0.52], [0.054, 0.54], [0.042, 0.56]], 36).rotateX(Math.PI * 0.5),
    rod(0.008, 0.008, 1.92, 14, [0, 0, 0], [0, 0, Math.PI * 0.5]),
  ];
  alidade.add(Object.assign(new THREE.Mesh(weldParts(scopeParts), mats.brassMat), { name: "brass_sighting_alidade_telescope" }));
  root.add(alidade);
  return root;
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "grand_celestial_armillary_chronometer_scene" });
  const root = Object.assign(new THREE.Group(), { name: "celestial_armillary_chronometer_root" });
  const mats = createChronometerMaterials();
  root.add(buildOctagonalPlinth(mats), buildTourbillonVault(mats), buildMeridianCradleAndVernier(mats), buildGimbalArmillaryAndOrrery(mats));
  scene.add(root);
  const key = new THREE.DirectionalLight(0xfff4e2, 2.5);
  key.position.set(4.6, 7.8, 5.2);
  const fill = new THREE.DirectionalLight(0x9ec4f8, 1.05);
  fill.position.set(-4.8, 4.2, -4.4);
  scene.add(key, fill, new THREE.HemisphereLight(0xeaf3ff, 0x382f27, 0.85));
  return scene;
}

export default createScene;
