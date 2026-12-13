import * as THREE from "three/webgpu";
import {
  abs, clamp, cos, float, mix, mx_fractal_noise_float, mx_worley_noise_float,
  normalLocal, positionLocal, positionWorld, sin, smoothstep, vec3,
} from "three/tsl";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { makeGeomKit } from "./detail/geom_kit";
import { makeTslMicroMaterial } from "./detail/tsl_kit";

const G = makeGeomKit(THREE, mergeGeometries);

function createMaterials() {
  const fbm = mx_fractal_noise_float(positionWorld.mul(3.6), 4, 2.0, 0.5).mul(0.5).add(0.5);
  const goldVein = smoothstep(0.77, 0.94, float(1.0).sub(abs(sin(positionWorld.x.mul(4.8).add(positionWorld.z.mul(4.1)).add(fbm.mul(3.8))))));
  const whiteVein = smoothstep(0.73, 0.92, float(1.0).sub(abs(cos(positionWorld.z.mul(5.5).sub(fbm.mul(2.9))))));

  const marble = makeTslMicroMaterial(
    "nero_marquina_honed_marble",
    { clearcoat: 0.72, clearcoatRoughness: 0.12 },
    {
      preset: "raku_crackle_glaze", size: 1536, repeat: [5, 5], normalStrength: 1.6, normalScale: 0.65,
      primaryRgb: [0.06, 0.065, 0.08], secondaryRgb: [0.22, 0.20, 0.16], baseRoughness: 0.18, baseMetalness: 0.02, seed: 101,
    },
  );
  const baseMarbleColor = marble.colorNode;
  marble.colorNode = mix(mix(baseMarbleColor, vec3(0.86, 0.85, 0.82), whiteVein.mul(0.75)), vec3(0.86, 0.66, 0.24), goldVein.mul(0.85));

  const rosewood = makeTslMicroMaterial(
    "burled_cocobolo_rosewood",
    { clearcoat: 0.64, clearcoatRoughness: 0.16 },
    {
      preset: "walnut_checkering", size: 1536, repeat: [8, 8], normalStrength: 2.6, normalScale: 0.85,
      primaryRgb: [0.34, 0.12, 0.06], secondaryRgb: [0.14, 0.04, 0.02], baseRoughness: 0.32, baseMetalness: 0.02, seed: 203,
    },
  );

  const guillocheBrass = makeTslMicroMaterial(
    "guilloche_engine_turned_brass",
    { clearcoat: 0.28, clearcoatRoughness: 0.2 },
    {
      preset: "guilloche_brass", size: 2048, repeat: [7, 7], normalStrength: 3.8, normalScale: 1.25,
      primaryRgb: [0.84, 0.65, 0.26], secondaryRgb: [0.46, 0.33, 0.11], accentRgb: [0.96, 0.82, 0.44],
      baseRoughness: 0.24, baseMetalness: 0.94, seed: 307,
    },
  );

  const engravedRingBrass = makeTslMicroMaterial(
    "engraved_zodiac_degree_brass",
    { clearcoat: 0.24, clearcoatRoughness: 0.22 },
    {
      preset: "engraved_dial", size: 2048, repeat: [6, 2], normalStrength: 4.2, normalScale: 1.35,
      primaryRgb: [0.88, 0.70, 0.30], secondaryRgb: [0.18, 0.13, 0.05], accentRgb: [0.98, 0.88, 0.56],
      baseRoughness: 0.22, baseMetalness: 0.92, seed: 409,
    },
  );

  const antiqueBronze = makeTslMicroMaterial(
    "baroque_chased_patina_bronze",
    {},
    {
      preset: "baroque_acanthus", size: 1536, repeat: [6, 6], normalStrength: 3.6, normalScale: 1.2,
      primaryRgb: [0.45, 0.31, 0.16], secondaryRgb: [0.16, 0.24, 0.20], accentRgb: [0.74, 0.54, 0.24],
      baseRoughness: 0.38, baseMetalness: 0.86, seed: 511,
    },
  );

  const bluedSteel = makeTslMicroMaterial(
    "thermal_blued_horological_steel",
    { iridescence: 0.48, iridescenceIOR: 1.34 },
    {
      preset: "cnc_billet_metal", size: 1536, repeat: [8, 8], normalStrength: 2.4, normalScale: 0.9,
      primaryRgb: [0.12, 0.25, 0.56], secondaryRgb: [0.06, 0.12, 0.30], baseRoughness: 0.18, baseMetalness: 0.96, seed: 613,
    },
  );

  const sterlingVernier = makeTslMicroMaterial(
    "sterling_vernier_engraved_silver",
    {},
    {
      preset: "engraved_dial", size: 2048, repeat: [5, 3], normalStrength: 3.6, normalScale: 1.2,
      primaryRgb: [0.90, 0.92, 0.95], secondaryRgb: [0.14, 0.16, 0.20], baseRoughness: 0.20, baseMetalness: 0.95, seed: 719,
    },
  );

  const ruby = new THREE.MeshPhysicalNodeMaterial({
    name: "corundum_pivot_jewel", transmission: 0.72, ior: 1.77, thickness: 0.12,
    attenuationColor: new THREE.Color(0xb80b2c), attenuationDistance: 0.16, clearcoat: 1.0, clearcoatRoughness: 0.04,
  });
  ruby.colorNode = vec3(0.86, 0.07, 0.20);
  ruby.roughnessNode = float(0.06);
  ruby.metalnessNode = float(0.02);
  ruby.emissiveNode = vec3(0.28, 0.02, 0.06);

  const glass = new THREE.MeshPhysicalNodeMaterial({
    name: "beveled_crown_crystal_lens", transmission: 0.88, ior: 1.53, thickness: 0.06,
    attenuationColor: new THREE.Color(0xdcf5ff), attenuationDistance: 0.65, clearcoat: 1.0, clearcoatRoughness: 0.03,
  });
  glass.colorNode = vec3(0.92, 0.98, 1.0);
  glass.roughnessNode = float(0.04);
  glass.metalnessNode = float(0.0);

  const granules = float(1.0).sub(clamp(mx_worley_noise_float(positionLocal.mul(22.0)), 0.0, 1.0));
  const sun = makeTslMicroMaterial(
    "helios_granulated_corona_gold",
    { clearcoat: 0.55, clearcoatRoughness: 0.16 },
    {
      preset: "tsuchime_copper", size: 1536, repeat: [6, 6], normalStrength: 3.4, normalScale: 1.15,
      primaryRgb: [0.96, 0.54, 0.10], secondaryRgb: [0.68, 0.18, 0.03], baseRoughness: 0.20, baseMetalness: 0.45, seed: 821,
    },
  );
  sun.colorNode = mix(vec3(0.90, 0.32, 0.05), vec3(1.0, 0.90, 0.46), granules);
  sun.emissiveNode = mix(vec3(0.96, 0.30, 0.04), vec3(1.0, 0.86, 0.34), granules).mul(granules.mul(2.3).add(1.1));
  const flare = sin(positionLocal.x.mul(30.0)).mul(cos(positionLocal.y.mul(28.0))).mul(sin(positionLocal.z.mul(30.0))).mul(0.012);
  sun.positionNode = positionLocal.add(normalLocal.mul(flare));

  const planetStone = makeTslMicroMaterial(
    "banded_lapis_malachite_orrery",
    { clearcoat: 0.62, clearcoatRoughness: 0.14 },
    {
      preset: "damascus_steel", size: 1536, repeat: [4, 4], normalStrength: 2.2, normalScale: 0.8,
      primaryRgb: [0.12, 0.36, 0.72], secondaryRgb: [0.08, 0.46, 0.36], accentRgb: [0.86, 0.70, 0.32],
      baseRoughness: 0.22, baseMetalness: 0.14, seed: 929,
    },
  );

  return { marble, rosewood, guillocheBrass, engravedRingBrass, antiqueBronze, bluedSteel, sterlingVernier, ruby, glass, sun, planetStone };
}

function buildPedestal(mats) {
  const grp = new THREE.Group();
  grp.name = "octagonal_pedestal_base";
  const marbleParts = [
    G.cyl(1.42, 1.50, 0.13, 8, [0, 0.095, 0]),
    G.cyl(1.24, 1.32, 0.11, 8, [0, 0.205, 0]),
    G.lathe([[0.01, 0.25], [1.14, 0.25], [1.18, 0.285], [1.08, 0.33], [1.02, 0.365], [0.01, 0.365]], 96),
  ];
  const woodParts = [G.lathe([[0.76, 0.365], [0.98, 0.365], [0.95, 0.43], [0.89, 0.53], [0.93, 0.59], [0.76, 0.59]], 96)];
  const bronzeParts = [G.ringBand(1.03, 0.055, 0.048, 96, [0, 0.365, 0]), G.ringBand(0.89, 0.048, 0.042, 96, [0, 0.59, 0])];
  const dialParts = [G.cyl(0.755, 0.755, 0.022, 96, [0, 0.601, 0]), G.ringBand(0.72, 0.03, 0.026, 96, [0, 0.616, 0])];

  for (let i = 0; i < 8; i += 1) {
    const a = (i / 8) * Math.PI * 2 + Math.PI / 8;
    const [fx, fz] = [Math.cos(a) * 1.41, Math.sin(a) * 1.41];
    bronzeParts.push(
      G.lathe([[0.01, 0.0], [0.085, 0.0], [0.10, 0.045], [0.078, 0.11], [0.055, 0.16], [0.01, 0.16]], 36, [fx, 0.0, fz]),
      G.cyl(0.052, 0.062, 0.23, 28, [Math.cos(a) * 0.96, 0.478, Math.sin(a) * 0.96]),
      G.box(0.036, 0.03, 0.12, [Math.cos(a) * 1.18, 0.25, Math.sin(a) * 1.18], [0, -a, 0]),
    );
    woodParts.push(G.box(0.22, 0.12, 0.034, [Math.cos(a - Math.PI / 8) * 0.915, 0.478, Math.sin(a - Math.PI / 8) * 0.915], [0, -(a - Math.PI / 8) + Math.PI * 0.5, 0]));
  }
  for (let k = 0; k < 24; k += 1) {
    const a = (k / 24) * Math.PI * 2;
    const len = k % 6 === 0 ? 0.22 : k % 2 === 0 ? 0.13 : 0.07;
    const rMid = 0.68 - len * 0.5;
    dialParts.push(G.box(k % 6 === 0 ? 0.024 : 0.012, 0.012, len, [Math.cos(a) * rMid, 0.618, Math.sin(a) * rMid], [0, -a, 0]));
  }

  grp.add(
    new THREE.Mesh(G.weld(marbleParts), mats.marble),
    new THREE.Mesh(G.weld(woodParts), mats.rosewood),
    new THREE.Mesh(G.weld(bronzeParts), mats.antiqueBronze),
    new THREE.Mesh(G.weld(dialParts), mats.engravedRingBrass),
  );
  return grp;
}

function buildTourbillonVault(mats) {
  const grp = new THREE.Group();
  grp.name = "tourbillon_escapement_vault";
  const brass = [
    G.ringBand(0.80, 0.055, 0.044, 96, [0, 0.635, 0]),
    G.ringBand(0.76, 0.052, 0.042, 96, [0, 0.985, 0]),
    G.lathe([[0.01, 0.96], [0.23, 0.96], [0.20, 1.03], [0.16, 1.13], [0.19, 1.18], [0.01, 1.18]], 72),
  ];
  const steel = [G.cyl(0.036, 0.036, 0.62, 32, [0, 0.91, 0])];
  const rubies = [];

  const gearSpecs = [
    [40, 0.35, 0.030, 0.075, 6, 0, 0.70, 0],
    [28, 0.23, 0.026, 0.055, 5, 0.31, 0.755, 0.14],
    [26, 0.21, 0.026, 0.052, 5, -0.29, 0.755, 0.16],
    [22, 0.175, 0.024, 0.045, 4, 0.17, 0.82, -0.27],
    [20, 0.155, 0.024, 0.042, 4, -0.21, 0.82, -0.24],
    [34, 0.27, 0.026, 0.062, 6, 0, 0.885, 0],
    [18, 0.135, 0.022, 0.038, 3, 0.24, 0.925, 0.05],
    [16, 0.115, 0.022, 0.034, 3, -0.23, 0.925, -0.04],
  ];
  for (let idx = 0; idx < gearSpecs.length; idx += 1) {
    const [teeth, pr, th, hr, sp, gx, gy, gz] = gearSpecs[idx];
    const gGeo = G.xform(G.involuteGear(teeth, pr, th, hr, sp), [gx, gy, gz], [Math.PI * 0.5, idx * 0.35, 0]);
    (idx % 3 === 1 ? steel : brass).push(gGeo);
    steel.push(G.cyl(hr * 0.34, hr * 0.34, 0.34, 20, [gx, 0.79, gz]));
    brass.push(G.cyl(hr * 0.72, hr * 0.80, 0.026, 28, [gx, 0.625, gz]));
    rubies.push(G.xform(new THREE.OctahedronGeometry(hr * 0.44, 2), [gx, gy + th * 0.85, gz], [0, 0, 0], [1, 0.62, 1]));
  }
  for (let p = 0; p < 6; p += 1) {
    const a = (p / 6) * Math.PI * 2;
    const [px, pz] = [Math.cos(a) * 0.77, Math.sin(a) * 0.77];
    brass.push(G.lathe([[0.01, 0.62], [0.05, 0.62], [0.036, 0.68], [0.032, 0.93], [0.05, 0.985], [0.01, 0.985]], 28, [px, 0, pz]));
    steel.push(G.helicalCoil([Math.cos(a) * 0.55, 0.64, Math.sin(a) * 0.55], [Math.cos(a) * 0.55, 0.96, Math.sin(a) * 0.55], 8.5, 0.032, 0.0065, 96));
  }

  const dome = new THREE.SphereGeometry(0.755, 72, 32, 0, Math.PI * 2, 0, Math.PI * 0.46);
  dome.scale(1, 0.46, 1);
  dome.translate(0, 0.635, 0);

  grp.add(
    new THREE.Mesh(G.weld(brass), mats.guillocheBrass),
    new THREE.Mesh(G.weld(steel), mats.bluedSteel),
    new THREE.Mesh(G.weld(rubies), mats.ruby),
    new THREE.Mesh(dome, mats.glass),
  );
  return grp;
}

function buildArmillarySphere(mats) {
  const centerY = 2.24;
  const root = new THREE.Group();
  root.name = "armillary_gimbal_assembly";

  const cradleBronze = [
    G.xform(new THREE.TorusGeometry(1.30, 0.044, 24, 108, Math.PI * 1.12), [0, centerY, 0], [0, 0, -Math.PI * 1.06]),
    G.lathe([[0.01, 1.17], [0.18, 1.17], [0.13, 1.24], [0.22, 1.28], [0.01, 1.28]], 48),
  ];
  for (const s of [-1, 1]) {
    cradleBronze.push(
      G.tube([[s * 0.16, 1.15, 0], [s * 0.72, 1.28, 0], [s * 1.18, 1.68, 0], [s * 1.30, centerY, 0]], 48, 0.036, 16, false),
      G.lathe([[0.01, -0.05], [0.088, -0.05], [0.10, 0], [0.088, 0.05], [0.01, 0.05]], 32, [s * 1.30, centerY, 0], [0, 0, Math.PI * 0.5]),
    );
  }
  root.add(new THREE.Mesh(G.weld(cradleBronze), mats.antiqueBronze));

  const vernierArc = G.ringBand(1.33, 0.044, 0.024, 96, [0, 0, 0], [Math.PI * 0.5, 0, 0]).toNonIndexed();
  const vCount = vernierArc.attributes.position.count;
  vernierArc.setDrawRange(0, Math.floor((vCount * 0.34) / 3) * 3);
  const vernierMesh = new THREE.Mesh(vernierArc, mats.sterlingVernier);
  vernierMesh.position.set(0, centerY, 0);
  const vernierClamp = G.weld([
    G.cyl(0.024, 0.024, 0.22, 20, [1.14, centerY + 0.52, 0], [0, 0, -1.14]),
    G.cyl(0.024, 0.024, 0.22, 20, [0.38, centerY + 1.20, 0], [0, 0, -0.30]),
  ]);
  root.add(vernierMesh, new THREE.Mesh(vernierClamp, mats.sterlingVernier));

  const meridian = new THREE.Group();
  meridian.position.set(0, centerY, 0);
  const merParts = [
    G.ringBand(1.19, 0.086, 0.036, 112, [0, 0, 0], [Math.PI * 0.5, 0, 0]),
    G.ringBand(1.14, 0.095, 0.030, 112),
    G.cyl(0.026, 0.026, 2.48, 24, [0, 0, 0], [0, 0, Math.PI * 0.5]),
  ];
  for (let t = 0; t < 72; t += 1) {
    const a = (t / 72) * Math.PI * 2;
    const h = t % 6 === 0 ? 0.056 : 0.038;
    merParts.push(G.box(0.012, h, 0.046, [Math.cos(a) * 1.202, Math.sin(a) * 1.202, 0], [0, 0, a - Math.PI * 0.5]));
  }
  const finial = G.lathe([[0.01, 1.18], [0.095, 1.18], [0.068, 1.26], [0.105, 1.33], [0.048, 1.44], [0.020, 1.56], [0.004, 1.66]], 48);
  meridian.add(new THREE.Mesh(G.weld(merParts), mats.engravedRingBrass), new THREE.Mesh(finial, mats.guillocheBrass));

  const ecliptic = new THREE.Group();
  ecliptic.rotation.set(0.41, 0.24, -0.18);
  const zodiacParts = [
    G.ringBand(1.01, 0.15, 0.026, 112),
    G.ringBand(0.95, 0.038, 0.028, 96, [0, 0, 0], [Math.PI * 0.5, 0, 0]),
    G.ringBand(0.946, 0.036, 0.026, 96, [0, 0, 0], [0, 0, Math.PI * 0.5]),
  ];
  for (let z = 0; z < 12; z += 1) {
    const a = (z / 12) * Math.PI * 2;
    zodiacParts.push(
      G.box(0.016, 0.17, 0.038, [Math.cos(a) * 1.015, 0, Math.sin(a) * 1.015], [0, -a, 0]),
      G.ringBand(0.046, 0.016, 0.014, 28, [Math.cos(a + Math.PI / 12) * 1.028, 0, Math.sin(a + Math.PI / 12) * 1.028], [Math.PI * 0.5, -(a + Math.PI / 12), 0]),
    );
  }

  const starStudGeo = new THREE.OctahedronGeometry(0.030, 1);
  const stars = new THREE.InstancedMesh(starStudGeo, mats.sterlingVernier, 48);
  const m4 = new THREE.Matrix4(), q = new THREE.Quaternion(), eul = new THREE.Euler(), sc = new THREE.Vector3();
  for (let i = 0; i < 48; i += 1) {
    const onColureA = i < 24;
    const theta = (((i % 24) + (onColureA ? 0 : 0.5)) / 24) * Math.PI * 2;
    const rad = onColureA ? 0.95 : 0.946;
    const pos = onColureA
      ? new THREE.Vector3(Math.cos(theta) * rad, Math.sin(theta) * rad, 0)
      : new THREE.Vector3(0, Math.sin(theta) * rad, Math.cos(theta) * rad);
    eul.set(theta, i * 0.35, theta * 0.5);
    const s = 0.82 + (i % 4) * 0.14;
    m4.compose(pos, q.setFromEuler(eul), sc.set(s, s, s));
    stars.setMatrixAt(i, m4);
  }
  stars.instanceMatrix.needsUpdate = true;
  ecliptic.add(new THREE.Mesh(G.weld(zodiacParts), mats.engravedRingBrass), stars);

  const orrery = new THREE.Group();
  orrery.rotation.set(-0.14, 0.48, 0.10);
  const sunCore = new THREE.Mesh(new THREE.IcosahedronGeometry(0.20, 5), mats.sun);
  const rayParts = [];
  for (let r = 0; r < 20; r += 1) {
    const a = (r / 20) * Math.PI * 2;
    const tilt = r % 2 === 0 ? 0.24 : -0.24;
    rayParts.push(G.xform(new THREE.ConeGeometry(0.022, 0.16, 12), [Math.cos(a) * 0.24, Math.sin(tilt) * 0.10, Math.sin(a) * 0.24], [tilt, -a, -Math.PI * 0.5]));
  }
  const armParts = [G.cyl(0.032, 0.038, 1.92, 28)];
  const planetMeshes = [], ringParts = [];
  const orbits = [
    [0.34, 0.036, 0.3, -0.05, false],
    [0.47, 0.050, 1.9, 0.04, false],
    [0.61, 0.056, 3.5, -0.03, true],
    [0.74, 0.044, 4.9, 0.06, false],
    [0.86, 0.072, 0.95, -0.04, true],
  ];
  for (const [oRad, pRad, ang, yOff, ringed] of orbits) {
    const [px, pz] = [Math.cos(ang) * oRad, Math.sin(ang) * oRad];
    armParts.push(
      G.tube([[0, yOff * 0.35, 0], [px * 0.55, yOff * 0.5 - 0.04, pz * 0.55], [px, yOff, pz]], 28, 0.011, 10, false),
      G.ringBand(oRad, 0.010, 0.009, 80, [0, yOff * 0.2, 0]),
    );
    planetMeshes.push(G.xform(new THREE.SphereGeometry(pRad, 40, 28), [px, yOff, pz]));
    if (ringed) ringParts.push(G.ringBand(pRad * 1.62, 0.007, pRad * 0.42, 56, [px, yOff, pz], [0.34, ang, 0.18]));
  }

  const scope = new THREE.Group();
  scope.rotation.set(0.32, -0.58, 0.22);
  const scopeBrass = G.weld([
    G.lathe([[0.016, -0.78], [0.034, -0.78], [0.038, -0.52], [0.048, -0.50], [0.046, 0.44], [0.062, 0.48], [0.064, 0.78], [0.052, 0.78], [0.052, 0.72], [0.016, 0.72]], 48, [0, 0, 0], [0, 0, Math.PI * 0.5]),
    G.ringBand(0.058, 0.026, 0.018, 36, [0, 0, 0], [0, 0, Math.PI * 0.5]),
    G.cyl(0.018, 0.022, 0.36, 18, [0, -0.16, 0]),
  ]);
  const lenses = G.weld([
    G.cyl(0.052, 0.052, 0.018, 36, [-0.75, 0, 0], [0, 0, Math.PI * 0.5]),
    G.cyl(0.032, 0.032, 0.018, 28, [0.76, 0, 0], [0, 0, Math.PI * 0.5]),
  ]);
  scope.add(new THREE.Mesh(scopeBrass, mats.guillocheBrass), new THREE.Mesh(lenses, mats.glass));

  orrery.add(
    sunCore,
    new THREE.Mesh(G.weld(rayParts), mats.guillocheBrass),
    new THREE.Mesh(G.weld(armParts.concat(ringParts)), mats.bluedSteel),
    new THREE.Mesh(G.weld(planetMeshes), mats.planetStone),
    scope,
  );
  ecliptic.add(orrery);
  meridian.add(ecliptic);
  root.add(meridian);
  return root;
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "grand_celestial_armillary_chronometer";
  const mats = createMaterials();
  const root = new THREE.Group();
  root.name = "chronometer_master_root";
  root.add(buildPedestal(mats), buildTourbillonVault(mats), buildArmillarySphere(mats));
  scene.add(root);

  const key = new THREE.DirectionalLight(0xfff3de, 3.2);
  key.position.set(4.5, 6.8, 5.2);
  const fill = new THREE.DirectionalLight(0x9ec5ff, 1.25);
  fill.position.set(-5.0, 3.4, -3.6);
  const rim = new THREE.PointLight(0xffb454, 4.2, 14);
  rim.position.set(0.4, 2.3, -2.6);
  scene.add(new THREE.AmbientLight(0x2c3548, 0.95), key, fill, rim);
  return scene;
}

export default createScene;
