import * as THREE from "three/webgpu";
import {
  abs, clamp, cos, float, mix, mx_fractal_noise_float, mx_noise_float,
  mx_worley_noise_float, normalWorld, positionLocal, positionWorld, pow, sin, smoothstep, vec3,
} from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";

const pt3 = (x, y, z) => new THREE.Vector3(x, y, z);
const revolve = (pts, segs) => new THREE.LatheGeometry(pts.map(([r, y]) => new THREE.Vector2(r, y)), segs);
const pipeCurve = (pts, segs, rad, rSegs = 10) => new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), segs, rad, rSegs, false);
const slab = (w, h, d, pos, rot = [0, 0, 0]) => new THREE.BoxGeometry(w, h, d)
  .applyMatrix4(new THREE.Matrix4().compose(pt3(pos[0], pos[1], pos[2]), new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])), pt3(1, 1, 1)));
const pbrMat = (opts, colorNode, roughnessNode, metalnessNode, emissiveNode = null) => Object.assign(
  new THREE.MeshPhysicalNodeMaterial(opts),
  { colorNode, roughnessNode, metalnessNode },
  emissiveNode ? { emissiveNode } : {},
);

function combineGeos(items) {
  const list = [];
  for (const raw of items) {
    if (!raw) continue;
    const g = raw.index ? raw.toNonIndexed() : raw.clone();
    if (!g.getAttribute("normal")) g.computeVertexNormals();
    if (!g.getAttribute("uv")) g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(g.getAttribute("position").count * 2), 2));
    for (const attr of Object.keys(g.attributes)) if (attr !== "position" && attr !== "normal" && attr !== "uv") g.deleteAttribute(attr);
    list.push(g);
  }
  const merged = mergeGeometries(list, false);
  list.forEach((g) => g.dispose());
  merged.computeBoundingBox();
  merged.computeBoundingSphere();
  return merged;
}

function extrudePoly(xyPts, depth, bevel = 0.012, segs = 2) {
  const sh = new THREE.Shape();
  sh.moveTo(xyPts[0][0], xyPts[0][1]);
  for (let i = 1; i < xyPts.length; i += 1) sh.lineTo(xyPts[i][0], xyPts[i][1]);
  sh.closePath();
  return new THREE.ExtrudeGeometry(sh, { depth, bevelEnabled: bevel > 0, bevelSize: bevel, bevelThickness: bevel, bevelSegments: segs, steps: 1 });
}

function coilHelix(a, b, coils, rad, wireRad, segs = 68) {
  const axis = b.clone().sub(a);
  const [len, dir] = [axis.length(), axis.clone().normalize()];
  const u = new THREE.Vector3().crossVectors(dir, Math.abs(dir.y) < 0.9 ? pt3(0, 1, 0) : pt3(1, 0, 0)).normalize();
  const v = new THREE.Vector3().crossVectors(dir, u).normalize();
  const pts = Array.from({ length: segs + 1 }, (_, i) => {
    const [t, ang] = [i / segs, (i / segs) * coils * Math.PI * 2];
    const r = rad * (0.4 + 0.6 * Math.sin(Math.min(1, t * 7) * Math.PI * 0.5) * Math.sin(Math.min(1, (1 - t) * 7) * Math.PI * 0.5));
    return a.clone().addScaledVector(dir, t * len).addScaledVector(u, Math.cos(ang) * r).addScaledVector(v, Math.sin(ang) * r);
  });
  return pipeCurve(pts, segs, wireRad, 7);
}

function buildMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(3.2), 4, 2.1, 0.5).mul(0.5).add(0.5);
  const chips = smoothstep(0.64, 0.8, clamp(mx_worley_noise_float(positionWorld.mul(8.5)), 0.0, 1.0));
  const rustStreak = smoothstep(0.46, 0.78, mx_fractal_noise_float(vec3(positionWorld.x.mul(7.0), positionWorld.y.mul(1.8), positionWorld.z.mul(7.0)), 3, 2.0, 0.5).mul(0.5).add(0.5));
  const dust = smoothstep(0.42, 0.88, normalWorld.y.add(fbm.mul(0.28)));
  const armorCol = mix(mix(mix(vec3(0.59, 0.39, 0.18), vec3(0.35, 0.13, 0.05), rustStreak.mul(0.75)), vec3(0.18, 0.2, 0.23), chips.mul(0.85)), vec3(0.64, 0.52, 0.36), dust.mul(0.58));
  const weld = mx_noise_float(positionWorld.mul(9.0)).mul(0.5).add(0.5);
  const blueTemper = smoothstep(0.28, 0.72, sin(positionWorld.z.mul(6.5).add(fbm.mul(2.5))).mul(0.5).add(0.5));
  const exhBase = mix(vec3(0.54, 0.49, 0.42), mix(vec3(0.26, 0.34, 0.62), vec3(0.72, 0.52, 0.26), blueTemper), 0.55);
  const turboGlow = pow(clamp(float(1.0).sub(abs(positionWorld.z.sub(1.12)).mul(1.25)), 0.0, 1.0), float(2.4));
  const tireDust = smoothstep(0.42, 0.82, mx_fractal_noise_float(positionWorld.mul(6.0), 3, 2.0, 0.5).mul(0.5).add(0.5));
  const ledRibs = smoothstep(0.18, 0.75, abs(sin(positionLocal.x.mul(44.0))));
  return {
    armorMat: pbrMat({ clearcoat: 0.42, clearcoatRoughness: 0.46, ior: 1.5 }, armorCol, clamp(float(0.4).add(rustStreak.mul(0.34)).add(dust.mul(0.22)).sub(chips.mul(0.18)), 0.24, 0.94), clamp(float(0.12).add(chips.mul(0.68)).sub(dust.mul(0.1)), 0.04, 0.84)),
    cageSteelMat: pbrMat({ clearcoat: 0.16, clearcoatRoughness: 0.62 }, mix(vec3(0.14, 0.15, 0.17), vec3(0.36, 0.31, 0.24), dust.mul(0.45).add(weld.mul(0.15))), clamp(float(0.36).add(dust.mul(0.32)), 0.28, 0.78), clamp(float(0.84).sub(dust.mul(0.32)), 0.38, 0.9)),
    chromeMat: pbrMat({ clearcoat: 0.88, clearcoatRoughness: 0.1 }, mix(vec3(0.74, 0.77, 0.82), vec3(0.9, 0.91, 0.94), weld), clamp(float(0.15).add(weld.mul(0.12)), 0.1, 0.32), float(0.94)),
    exhaustMat: pbrMat({ clearcoat: 0.3, clearcoatRoughness: 0.35 }, exhBase, clamp(float(0.22).add(fbm.mul(0.14)), 0.16, 0.42), float(0.91), vec3(1.0, 0.26, 0.04).mul(turboGlow.mul(2.8))),
    rubberMat: pbrMat({ clearcoat: 0.06, clearcoatRoughness: 0.82 }, mix(vec3(0.08, 0.085, 0.092), vec3(0.44, 0.35, 0.24), tireDust.mul(0.42)), clamp(float(0.78).add(tireDust.mul(0.14)), 0.72, 0.96), float(0.02)),
    nitroMat: pbrMat({ clearcoat: 0.94, clearcoatRoughness: 0.08 }, mix(vec3(0.04, 0.22, 0.72), vec3(0.14, 0.48, 0.98), weld.mul(0.6).add(0.2)), float(0.2), float(0.76)),
    crimsonMat: pbrMat({ clearcoat: 0.72, clearcoatRoughness: 0.18 }, mix(vec3(0.56, 0.06, 0.05), vec3(0.86, 0.14, 0.08), weld), float(0.26), float(0.68)),
    halogenMat: pbrMat({ clearcoat: 0.96, clearcoatRoughness: 0.06 }, vec3(1.0, 0.96, 0.86), float(0.08), float(0.05), vec3(1.0, 0.9, 0.7).mul(3.4)),
    brakeLedMat: pbrMat({ clearcoat: 0.9, clearcoatRoughness: 0.1 }, vec3(0.88, 0.05, 0.04), float(0.12), float(0.06), vec3(1.0, 0.09, 0.04).mul(ledRibs.mul(3.2).add(0.9))),
  };
}

function buildChassisAndCage() {
  const [cage, trim] = [[], []];
  for (const s of [-1, 1]) {
    cage.push(
      pipeCurve([pt3(s * 0.46, 0.42, -1.82), pt3(s * 0.48, 0.38, -0.5), pt3(s * 0.48, 0.38, 0.85), pt3(s * 0.44, 0.44, 1.88)], 24, 0.04, 10),
      pipeCurve([pt3(s * 0.56, 0.84, 0.78), pt3(s * 0.47, 1.44, 0.22), pt3(s * 0.47, 1.44, -0.72), pt3(s * 0.54, 0.92, -1.72)], 28, 0.034, 10),
      pipeCurve([pt3(s * 0.48, 0.39, 0.68), pt3(s * 0.56, 0.84, 0.78), pt3(s * 0.56, 0.78, 1.68), pt3(s * 0.44, 0.46, 1.88)], 20, 0.03, 9),
      pipeCurve([pt3(s * 0.48, 0.4, -0.68), pt3(s * 0.57, 0.82, -0.68), pt3(s * 0.47, 1.44, -0.72)], 16, 0.032, 9),
      pipeCurve([pt3(s * 0.57, 0.82, -0.68), pt3(s * 0.58, 0.62, 0.02), pt3(s * 0.56, 0.84, 0.78)], 14, 0.026, 8),
      pipeCurve([pt3(s * 0.48, 0.42, -1.78), pt3(s * 0.54, 0.92, -1.72)], 10, 0.032, 9),
      extrudePoly([[0, 0], [0.15, 0], [0, 0.15]], 0.016, 0, 1).rotateY(Math.PI * 0.5).translate(s * 0.47 - 0.008, 1.24, -0.71),
    );
  }
  for (const [y, z, w] of [[0.38, -1.68, 0.96], [0.38, -0.72, 0.98], [0.38, 0.15, 0.98], [0.38, 0.88, 0.96], [0.42, 1.62, 0.92], [1.44, 0.22, 0.94], [1.44, -0.72, 0.94], [0.92, -1.72, 1.08], [0.84, 0.78, 1.12]]) {
    cage.push(pipeCurve([pt3(-w * 0.5, y, z), pt3(0, y + 0.015, z), pt3(w * 0.5, y, z)], 10, 0.028, 8));
  }
  cage.push(pipeCurve([pt3(-0.46, 1.42, -0.72), pt3(0.46, 0.82, -1.68)], 14, 0.024, 8), pipeCurve([pt3(0.46, 1.42, -0.72), pt3(-0.46, 0.82, -1.68)], 14, 0.024, 8), slab(0.90, 0.04, 2.72, [0, 0.330, -0.2]), slab(0.86, 0.04, 0.62, [0, 0.48, 1.88], [-0.46, 0, 0]));
  for (const sx of [-0.24, 0.24]) trim.push(slab(0.36, 0.08, 0.42, [sx, 0.46, -0.18]), slab(0.36, 0.54, 0.08, [sx, 0.76, -0.44], [-0.26, 0, 0]), slab(0.06, 0.44, 0.16, [sx - 0.18, 0.7, -0.36], [-0.24, 0, 0.1]), slab(0.06, 0.44, 0.16, [sx + 0.18, 0.7, -0.36], [-0.24, 0, -0.1]));
  trim.push(slab(0.98, 0.16, 0.24, [0, 0.88, 0.58], [0.22, 0, 0]), new THREE.TorusGeometry(0.145, 0.018, 10, 22).rotateX(0.32).translate(-0.24, 0.94, 0.34), pipeCurve([pt3(-0.24, 0.86, 0.62), pt3(-0.24, 0.94, 0.34)], 8, 0.02, 8), pipeCurve([pt3(0, 0.34, 0.12), pt3(0.02, 0.76, 0.08)], 8, 0.014, 8));
  return { cageGeo: combineGeos(cage), interiorGeo: combineGeos(trim) };
}

function buildArmorAndBullBar() {
  const [armor, steel] = [[], []];
  for (const s of [-1, 1]) {
    armor.push(
      slab(0.24, 0.045, 1.24, [s * 0.43, 0.82, 1.24], [0.16, 0, s * -0.08]), slab(0.055, 0.36, 2.52, [s * 0.6, 0.62, -0.32], [0, 0, s * -0.14]),
      slab(0.12, 0.06, 1.56, [s * 0.64, 0.42, 0.05]), slab(0.26, 0.045, 1.18, [s * 0.46, 0.96, -1.24], [-0.14, 0, s * -0.1]),
      slab(0.038, 0.36, 0.18, [s * 0.42, 1.06, -1.78], [-0.28, 0, 0]),
      extrudePoly([[-0.22, -0.06], [0.22, -0.02], [0.16, 0.24], [-0.26, 0.16]], 0.022, 0.005, 1).rotateY(Math.PI * 0.5).translate(s * 0.68 - 0.011, 1.18, -1.84),
    );
    for (let lv = 0; lv < 5; lv += 1) armor.push(slab(0.19, 0.018, 0.08, [s * 0.44, 0.88 - lv * 0.026, 0.92 + lv * 0.17], [0.46, 0, s * -0.08]));
    for (const [zAx, rArch, wArch] of [[1.42, 0.55, 0.46], [-1.32, 0.62, 0.56]]) for (let k = 0; k < 6; k += 1) {
      const a = -0.95 + (k / 5) * 1.9;
      armor.push(slab(wArch, 0.036, 0.30, [s * (0.72 + (zAx < 0 ? 0.03 : 0)), (zAx < 0 ? 0.5 : 0.44) + Math.cos(a) * rArch, zAx + Math.sin(a) * rArch], [-a, 0, s * -0.12]));
    }
    for (let rv = 0; rv < 8; rv += 1) steel.push(new THREE.CylinderGeometry(0.016, 0.016, 0.022, 6).rotateZ(Math.PI * 0.5).translate(s * 0.64, 0.72, -1.35 + rv * 0.32));
  }
  armor.push(slab(0.96, 0.05, 0.38, [0, 0.74, 1.76], [0.24, 0, 0]), slab(1.12, 0.28, 0.07, [0, 0.78, -1.88], [0.12, 0, 0]), slab(1.38, 0.036, 0.24, [0, 1.24, -1.84], [-0.24, 0, 0]), slab(1.36, 0.032, 0.17, [0, 1.38, -1.94], [-0.34, 0, 0]));
  steel.push(
    extrudePoly([[-0.82, 0], [0, 0.38], [0.82, 0], [0.76, -0.16], [0, 0.14], [-0.76, -0.16]], 0.22, 0.014, 2).rotateX(Math.PI * 0.5).translate(0, 0.68, 2.02),
    pipeCurve([pt3(-0.76, 0.58, 1.96), pt3(-0.56, 0.92, 2.12), pt3(0, 0.96, 2.26), pt3(0.56, 0.92, 2.12), pt3(0.76, 0.58, 1.96)], 24, 0.032, 9),
    pipeCurve([pt3(-0.42, 0.44, 1.88), pt3(-0.42, 0.92, 2.15)], 8, 0.026, 8),
    pipeCurve([pt3(0.42, 0.44, 1.88), pt3(0.42, 0.92, 2.15)], 8, 0.026, 8),
    ...Array.from({ length: 9 }, (_, n) => {
      const [i, f] = [n - 4, Math.abs(n - 4) / 4];
      return new THREE.ConeGeometry(0.034, 0.24 - f * 0.04, 8).rotateX(Math.PI * 0.5).translate(i * 0.18, 0.58 + (1 - f) * 0.08, 2.38 - f * 0.32);
    }),
  );
  return { armorGeo: combineGeos(armor), bullbarSteelGeo: combineGeos(steel) };
}

function buildSuperchargedV8(mats) {
  const group = Object.assign(new THREE.Group(), { name: "v8_supercharger_engine" });
  const alParts = [
    slab(0.44, 0.34, 0.72, [0, 0.64, 1.16]), slab(0.36, 0.24, 0.56, [0, 0.98, 1.18]),
    new THREE.CylinderGeometry(0.065, 0.075, 0.36, 14).rotateX(Math.PI * 0.5).translate(0, 0.98, 1.54),
    pipeCurve([pt3(-0.08, 0.62, 1.68), pt3(0.08, 0.62, 1.68), pt3(0.07, 0.98, 1.7), pt3(-0.07, 0.98, 1.7), pt3(-0.08, 0.62, 1.68)], 24, 0.014, 6),
    ...Array.from({ length: 8 }, (_, fin) => slab(0.4, 0.012, 0.032, [0, 0.89 + fin * 0.026, 1.18])),
  ];
  const chParts = [
    extrudePoly([[-0.22, -0.09], [0.22, -0.09], [0.26, 0.08], [-0.26, 0.08]], 0.42, 0.018, 2).translate(0, 1.24, 1.0),
    slab(0.46, 0.04, 0.46, [0, 1.114, 1.18]),
    ...[-0.14, 0, 0.14].map((bx) => new THREE.TorusGeometry(0.062, 0.014, 10, 20).translate(bx, 1.24, 1.44)),
  ];
  const exParts = [];
  for (const s of [-1, 1]) {
    alParts.push(slab(0.18, 0.16, 0.68, [s * 0.26, 0.76, 1.16], [0, 0, s * -0.72]));
    for (let c = 0; c < 4; c += 1) exParts.push(pipeCurve([pt3(s * 0.3, 0.74, 0.92 + c * 0.16), pt3(s * 0.58, 0.845, 0.88 + c * 0.16), pt3(s * 0.725, 0.62, 0.78 + c * 0.12), pt3(s * (0.705 + c * 0.004), 0.45 + (c % 2) * 0.11, 0.66 - c * 0.05)], 18, 0.025, 9));
    exParts.push(
      pipeCurve([pt3(s * 0.76, 0.44, 0.74), pt3(s * 0.795, 0.435, -0.25), pt3(s * 0.815, 0.475, -1.24), pt3(s * 0.935, 0.535, -1.42)], 24, 0.046, 12),
      pipeCurve([pt3(s * 0.70, 0.58, 0.66), pt3(s * 0.745, 0.555, -0.28), pt3(s * 0.77, 0.59, -1.22), pt3(s * 0.89, 0.65, -1.38)], 24, 0.040, 12),
    );
  }
  const exhaustMesh = Object.assign(new THREE.Mesh(combineGeos(exParts), mats.exhaustMat), { name: "v8_exhaust_headers_and_sidepipes" });
  const butterflies = Object.assign(new THREE.Group(), { name: "blower_butterflies" });
  butterflies.position.set(0, 1.24, 1.43);
  butterflies.add(Object.assign(new THREE.Mesh(combineGeos([-0.14, 0, 0.14].map((bx) => new THREE.CylinderGeometry(0.052, 0.052, 0.012, 16).rotateX(Math.PI * 0.5).translate(bx, 0, 0))), mats.crimsonMat), { name: "blower_throttle_discs" }));
  const pulley = Object.assign(new THREE.Mesh(revolve([[0.01, -0.03], [0.085, -0.03], [0.085, -0.01], [0.068, 0], [0.085, 0.01], [0.085, 0.03], [0.01, 0.03]], 20).rotateX(Math.PI * 0.5), mats.chromeMat), { name: "blower_drive_pulley" });
  pulley.position.set(0, 0.98, 1.72);
  group.add(Object.assign(new THREE.Mesh(combineGeos(alParts), mats.cageSteelMat), { name: "v8_blower_housing" }), Object.assign(new THREE.Mesh(combineGeos(chParts), mats.chromeMat), { name: "v8_chrome_intake_scoop" }), exhaustMesh, butterflies, pulley);
  return { group, butterflies, pulley, exhaustMesh };
}

function buildSuspensionCorner([name, side, zPos, xHub, yHub], mats) {
  const corner = Object.assign(new THREE.Group(), { name: `suspension_${name}` });
  const [xIn, xKn, shockTop, shockBot] = [side * 0.46, side * (xHub - 0.14), pt3(side * 0.54, yHub + 0.52, zPos), pt3(side * (xHub - 0.24), yHub - 0.08, zPos)];
  const armParts = [
    pipeCurve([pt3(xIn, yHub + 0.16, zPos - 0.2), pt3(xKn, yHub + 0.12, zPos), pt3(xIn, yHub + 0.16, zPos + 0.2)], 16, 0.022, 8),
    pipeCurve([pt3(xIn, yHub - 0.06, zPos - 0.24), pt3(xKn, yHub - 0.1, zPos), pt3(xIn, yHub - 0.06, zPos + 0.24)], 16, 0.026, 8),
    pipeCurve([pt3(xIn, yHub + 0.02, zPos), pt3(xKn + side * 0.04, yHub, zPos)], 8, 0.028, 9),
    slab(0.11, 0.26, 0.16, [xKn, yHub + 0.01, zPos]),
    pipeCurve([pt3(side * 0.54, yHub + 0.44, zPos - 0.09), pt3(side * 0.58, yHub + 0.24, zPos - 0.09)], 8, 0.032, 10),
  ];
  const pistonGeo = combineGeos([pipeCurve([shockBot, shockTop], 10, 0.02, 10), revolve([[0.022, -0.014], [0.185, -0.014], [0.185, 0.014], [0.022, 0.014]], 24).rotateZ(Math.PI * 0.5).translate(side * (xHub - 0.08), yHub, zPos)]);
  const caliperGeo = combineGeos([slab(0.065, 0.14, 0.085, [side * (xHub - 0.08), yHub + 0.11, zPos - 0.11], [0.55, 0, 0]), coilHelix(shockBot, shockTop, 7.5, 0.062, 0.014, 64)]);
  corner.add(Object.assign(new THREE.Mesh(combineGeos(armParts), mats.cageSteelMat), { name: `wishbones_${name}` }), Object.assign(new THREE.Mesh(pistonGeo, mats.chromeMat), { name: `brake_disc_and_shock_${name}` }), Object.assign(new THREE.Mesh(caliperGeo, mats.crimsonMat), { name: `coilover_and_caliper_${name}` }));
  return corner;
}

function buildOffroadWheel([name, side, zPos, xHub, yHub, tireR, tireW], mats, treadLugGeo) {
  const wheel = Object.assign(new THREE.Group(), { name: `wheel_${name}` });
  wheel.position.set(side * xHub, yHub, zPos);
  const [rC, hw, rimR] = [tireR - 0.026, tireW * 0.5, tireR * 0.54];
  const tireMesh = Object.assign(new THREE.Mesh(revolve([[rimR, -hw * 0.82], [rimR + 0.06, -hw * 0.98], [rC - 0.05, -hw], [rC, -hw * 0.78], [rC, hw * 0.78], [rC - 0.05, hw], [rimR + 0.06, hw * 0.98], [rimR, hw * 0.82]], 38).rotateZ(Math.PI * 0.5), mats.rubberMat), { name: `tire_carcass_${name}` });
  const rimParts = [revolve([[0.012, -hw * 0.72], [rimR, -hw * 0.74], [rimR + 0.02, -hw * 0.8], [rimR + 0.02, hw * 0.8], [rimR, hw * 0.74], [rimR * 0.86, hw * 0.52], [rimR * 0.45, hw * 0.14], [0.012, hw * 0.24]], 28).rotateZ(side > 0 ? -Math.PI * 0.5 : Math.PI * 0.5)];
  const ringParts = [new THREE.TorusGeometry(rimR + 0.008, 0.022, 10, 28).rotateY(Math.PI * 0.5).translate(side * hw * 0.74, 0, 0)];
  for (let i = 0; i < 6; i += 1) {
    const a = (i / 6) * Math.PI * 2;
    rimParts.push(slab(0.04, rimR * 0.78, 0.052, [side * hw * 0.34, Math.cos(a) * rimR * 0.46, Math.sin(a) * rimR * 0.46], [a, 0, 0]));
    ringParts.push(new THREE.CylinderGeometry(0.015, 0.015, 0.04, 6).rotateZ(Math.PI * 0.5).translate(side * hw * 0.36, Math.cos(a) * 0.078, Math.sin(a) * 0.078));
  }
  for (let b = 0; b < 14; b += 1) {
    const a = (b / 14) * Math.PI * 2;
    ringParts.push(new THREE.CylinderGeometry(0.01, 0.01, 0.024, 6).rotateZ(Math.PI * 0.5).translate(side * hw * 0.84, Math.cos(a) * (rimR + 0.008), Math.sin(a) * (rimR + 0.008)));
  }
  const lugs = Object.assign(new THREE.InstancedMesh(treadLugGeo, mats.rubberMat, 72), { name: `mud_tread_lugs_${name}` });
  const [dummy, tint] = [new THREE.Object3D(), new THREE.Color()];
  for (let row = 0; row < 3; row += 1) for (let k = 0; k < 24; k += 1) {
    const [idx, ang] = [row * 24 + k, (k / 24) * Math.PI * 2 + row * 0.13];
    dummy.position.set((row - 1) * hw * 0.58, Math.cos(ang) * (rC - 0.008), Math.sin(ang) * (rC - 0.008));
    dummy.rotation.set(ang, row === 1 ? 0.24 : (row === 0 ? -0.34 : 0.34), 0);
    dummy.scale.set(row === 1 ? 1.15 : 0.92, 1, 1);
    dummy.updateMatrix();
    lugs.setMatrixAt(idx, dummy.matrix);
    lugs.setColorAt(idx, tint.setHSL(0.085, 0.18, 0.2 + ((k + row * 3) % 5) * 0.022));
  }
  lugs.instanceMatrix.needsUpdate = true;
  if (lugs.instanceColor) lugs.instanceColor.needsUpdate = true;
  wheel.add(tireMesh, Object.assign(new THREE.Mesh(combineGeos(rimParts), mats.cageSteelMat), { name: `beadlock_rim_${name}` }), Object.assign(new THREE.Mesh(combineGeos(ringParts), mats.chromeMat), { name: `beadlock_ring_${name}` }), lugs);
  return wheel;
}

function buildNitroAndLights(mats) {
  const [tanks, lines, shells, lenses] = [[], [], [], []];
  const tankProf = [[0.004, 0], [0.095, 0.015], [0.11, 0.08], [0.11, 0.56], [0.075, 0.68], [0.032, 0.72], [0.032, 0.78], [0.004, 0.79]];
  for (const s of [-1, 1]) {
    tanks.push(revolve(tankProf, 20).rotateX(0.46).translate(s * 0.22, 0.66, -1.32));
    lines.push(new THREE.TorusGeometry(0.116, 0.012, 8, 20).rotateX(Math.PI * 0.5 + 0.46).translate(s * 0.22, 0.84, -1.24), new THREE.TorusGeometry(0.116, 0.012, 8, 20).rotateX(Math.PI * 0.5 + 0.46).translate(s * 0.22, 1.04, -1.14), pipeCurve([pt3(s * 0.22, 1.35, -0.96), pt3(s * 0.16, 1.32, -0.55), pt3(s * 0.1, 0.94, 0.42), pt3(s * 0.12, 1.02, 0.95)], 24, 0.013, 7));
    shells.push(new THREE.CylinderGeometry(0.085, 0.068, 0.11, 16).rotateX(Math.PI * 0.5).translate(s * 0.26, 1.56, 0.26), new THREE.CylinderGeometry(0.072, 0.062, 0.09, 14).rotateX(Math.PI * 0.5).translate(s * 0.44, 0.72, 1.88));
    lenses.push(new THREE.CylinderGeometry(0.074, 0.074, 0.025, 16).rotateX(Math.PI * 0.5).translate(s * 0.26, 1.56, 0.32), new THREE.CylinderGeometry(0.06, 0.06, 0.022, 14).rotateX(Math.PI * 0.5).translate(s * 0.44, 0.72, 1.93));
  }
  shells.push(pipeCurve([pt3(-0.42, 1.44, 0.22), pt3(-0.34, 1.52, 0.24), pt3(0.34, 1.52, 0.24), pt3(0.42, 1.44, 0.22)], 16, 0.018, 8), slab(1.06, 0.1, 0.055, [0, 0.84, -1.91]));
  return [
    Object.assign(new THREE.Mesh(combineGeos(tanks), mats.nitroMat), { name: "rear_nitro_canisters" }),
    Object.assign(new THREE.Mesh(combineGeos(lines), mats.chromeMat), { name: "braided_nitro_fuel_lines" }),
    Object.assign(new THREE.Mesh(combineGeos(shells), mats.cageSteelMat), { name: "rally_spotlight_housings" }),
    Object.assign(new THREE.Mesh(combineGeos(lenses), mats.halogenMat), { name: "halogen_spotlight_lenses" }),
    Object.assign(new THREE.Mesh(slab(0.98, 0.062, 0.032, [0, 0.84, -1.94]), mats.brakeLedMat), { name: "rear_led_brake_bar" }),
  ];
}

export function createScene() {
  const scene = Object.assign(new THREE.Scene(), { name: "wasteland_war_interceptor_scene" });
  const [mats, root, chassis] = [buildMaterials(), Object.assign(new THREE.Group(), { name: "wasteland_war_interceptor_root" }), Object.assign(new THREE.Group(), { name: "interceptor_sprung_chassis" })];
  const { cageGeo, interiorGeo } = buildChassisAndCage();
  const { armorGeo, bullbarSteelGeo } = buildArmorAndBullBar();
  const v8 = buildSuperchargedV8(mats);
  chassis.add(
    Object.assign(new THREE.Mesh(cageGeo, mats.cageSteelMat), { name: "tubular_roll_cage_and_frame" }),
    Object.assign(new THREE.Mesh(interiorGeo, mats.rubberMat), { name: "cockpit_seats_and_controls" }),
    Object.assign(new THREE.Mesh(armorGeo, mats.armorMat), { name: "desert_armored_body_shell" }),
    Object.assign(new THREE.Mesh(bullbarSteelGeo, mats.cageSteelMat), { name: "spiked_ramming_bull_bar" }),
    ...buildNitroAndLights(mats),
    v8.group,
  );
  root.add(chassis);
  const treadLugGeo = extrudePoly([[-0.048, -0.022], [0.048, -0.014], [0.038, 0.022], [-0.038, 0.016]], 0.026, 0.005, 2).rotateX(-Math.PI * 0.5);
  const corners = [["fl", -1, 1.42, 0.98, 0.44, 0.44, 0.36], ["fr", 1, 1.42, 0.98, 0.44, 0.44, 0.36], ["rl", -1, -1.32, 1.04, 0.5, 0.5, 0.42], ["rr", 1, -1.32, 1.04, 0.5, 0.5, 0.42]].map((spec) => {
    const [susp, wheel] = [buildSuspensionCorner(spec, mats), buildOffroadWheel(spec, mats, treadLugGeo)];
    root.add(susp, wheel);
    return { susp, wheel, baseY: spec[4], radius: spec[5], phase: spec[1] * 0.4 + (spec[2] > 0 ? 0 : 1.4) };
  });
  scene.add(root);
  const desertSun = new THREE.DirectionalLight(0xffdfb8, 2.7);
  desertSun.position.set(5.0, 8.0, 4.5);
  const skyFill = new THREE.DirectionalLight(0x88b8e6, 1.0);
  skyFill.position.set(-4.5, 4.0, -5.0);
  scene.add(desertSun, skyFill, new THREE.HemisphereLight(0xffecd2, 0x4a3322, 0.85));

  const update = (t) => {
    chassis.position.y = Math.sin(t * 5.2) * 0.024;
    chassis.rotation.set(Math.cos(t * 5.2) * 0.016, 0, Math.sin(t * 2.6) * 0.018);
    v8.butterflies.rotation.x = 0.24 + Math.abs(Math.sin(t * 9.5)) * 0.48;
    v8.pulley.rotation.z = -t * 14.0;
    v8.exhaustMesh.position.y = Math.sin(t * 28.0) * 0.004;
    for (const c of corners) {
      const bump = Math.max(0, Math.sin(t * 5.2 + c.phase) * 0.018);
      c.wheel.rotation.x = (t * 2.2) / c.radius;
      c.wheel.position.y = c.baseY + bump;
      c.susp.position.y = bump * 0.5;
    }
  };
  scene.userData.t2aUpdate = update;
  update(0);
  if (typeof requestAnimationFrame === "function") {
    const tick = (nowMs) => { update(nowMs * 0.001); requestAnimationFrame(tick); };
    requestAnimationFrame(tick);
  }
  return scene;
}

export default createScene;
