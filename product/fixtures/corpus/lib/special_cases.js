import * as THREE from "three";
import { ParametricGeometry } from "three/examples/jsm/geometries/ParametricGeometry.js";
import { ConvexGeometry } from "three/examples/jsm/geometries/ConvexGeometry.js";
import { TrefoilKnot, GrannyKnot } from "three/examples/jsm/curves/CurveExtras.js";
import { addPart, addStudioLights, cylGeo, makeRng } from "./geom_kit.js";

export function buildSpecialFeatureScene(cfg, mats) {
  const scene = new THREE.Scene();
  scene.name = cfg.name || "special_scene";
  const root = new THREE.Group();
  root.name = `${cfg.kind || "batched"}_root`;

  if (cfg.kind === "batched") {
    addPart(root, cylGeo(0.76, 0.82, 0.14, 24), mats.secondary, "batched_pedestal", [0, 0.07, 0]);
    addPart(root, new THREE.TorusGeometry(0.52, 0.09, 10, 24).rotateX(Math.PI * 0.5), mats.accent, "batched_support_ring", [0, 0.34, 0]);
    const gA = new THREE.BoxGeometry(0.42, 0.42, 0.42);
    const gB = new THREE.CylinderGeometry(0.22, 0.28, 0.56, 16);
    const gC = new THREE.SphereGeometry(0.28, 14, 10);
    const maxV = gA.attributes.position.count + gB.attributes.position.count + gC.attributes.position.count + 64;
    const maxI = (gA.index?.count ?? 0) + (gB.index?.count ?? 0) + (gC.index?.count ?? 0) + 128;
    const batch = new THREE.BatchedMesh(8, maxV, maxI, mats.primary);
    batch.name = "batched_kitbash_mesh";
    const idA = batch.addGeometry(gA);
    const idB = batch.addGeometry(gB);
    const idC = batch.addGeometry(gC);
    const ids = [idA, idB, idC];
    const m = new THREE.Matrix4();
    const c = new THREE.Color();
    for (let i = 0; i < 6; i += 1) {
      const a = (i / 6) * Math.PI * 2;
      const instId = batch.addInstance(ids[i % 3]);
      m.makeTranslation(Math.cos(a) * 0.52, 0.24 + (i % 2) * 0.18, Math.sin(a) * 0.52);
      batch.setMatrixAt(instId, m);
      batch.setColorAt(instId, c.setHSL((i * 0.14 + (cfg.seed ?? 0) * 0.05) % 1, 0.55, 0.58));
    }
    root.add(batch);
  } else if (cfg.kind === "multimat") {
    const box = new THREE.BoxGeometry(0.92, 0.92, 0.92);
    const multi = new THREE.Mesh(box, [mats.primary, mats.secondary, mats.accent, mats.primary, mats.accent, mats.secondary]);
    multi.name = "multimat_monolith";
    multi.position.y = 0.46;
    root.add(multi);
    addPart(root, cylGeo(0.22, 0.32, 0.34, 18), mats.glow, "monolith_cap", [0, 1.08, 0]);
  } else if (cfg.kind === "parametric") {
    const fn = (u, v, target) => {
      const a = -u * Math.PI * 2;
      const b = v * Math.PI * 2;
      const r = 0.56 + 0.22 * Math.cos(b);
      target.set(r * Math.cos(a), 0.72 + 0.26 * Math.sin(b) + 0.08 * Math.sin(-a * 3), r * Math.sin(a));
    };
    const pGeo = new ParametricGeometry(fn, 32, 24);
    addPart(root, pGeo, mats.primary, "parametric_torus_sculpture");
    addPart(root, cylGeo(0.42, 0.5, 0.14, 24), mats.secondary, "sculpture_base", [0, 0.07, 0]);
    for (const s of [-1, 1]) {
      addPart(root, cylGeo(0.045, 0.055, 0.7, 12, [s * 0.27, 0.39, 0], [0, 0, -s * 0.72]), mats.accent, `sculpture_strut_${s}`);
    }
  } else if (cfg.kind === "convex") {
    const rng = makeRng(cfg.seed ?? 17);
    const pts = Array.from({ length: 28 }, () => {
      const th = rng() * Math.PI * 2;
      const ph = Math.acos(2 * rng() - 1);
      const r = 0.42 + rng() * 0.28;
      return new THREE.Vector3(Math.sin(ph) * Math.cos(th) * r, Math.cos(ph) * r * 1.15 + 0.58, Math.sin(ph) * Math.sin(th) * r);
    });
    addPart(root, new ConvexGeometry(pts), mats.primary, "convex_faceted_crystal");
    addPart(root, cylGeo(0.14, 0.18, 0.36, 12), mats.secondary, "convex_stem", [0, 0.26, 0]);
    addPart(root, cylGeo(0.36, 0.44, 0.14, 12), mats.secondary, "convex_plinth", [0, 0.07, 0]);
  } else if (cfg.kind === "knot") {
    const curve = cfg.granny ? new GrannyKnot() : new TrefoilKnot();
    const knot = new THREE.TubeGeometry(curve, 96, 2.2, 12, true).scale(0.014, 0.014, 0.014);
    knot.computeBoundingBox();
    knot.translate(0, 0.11 - knot.boundingBox.min.y, 0);
    addPart(root, knot, mats.accent, "curve_extras_knot");
    addPart(root, cylGeo(0.38, 0.44, 0.14, 18), mats.secondary, "knot_plinth", [0, 0.07, 0]);
  } else {
    const tag = String(cfg.name || "");
    const isVeh = tag.includes("vehicles");
    const isEnv = tag.includes("environments");
    const isAni = tag.includes("animals");
    const coreGeo = isVeh
      ? new THREE.OctahedronGeometry(0.5, 1).scale(1.25, 0.62, 1.55)
      : isEnv
        ? new THREE.CylinderGeometry(0.18, 0.62, 0.92, 7)
        : isAni
          ? new THREE.DodecahedronGeometry(0.5, 1).scale(0.95, 0.85, 1.25)
          : new THREE.IcosahedronGeometry(0.5, 1).scale(0.92, 1.18, 0.92);
    const cageBase = isVeh
      ? new THREE.OctahedronGeometry(0.51, 0).scale(1.26, 0.63, 1.56)
      : isEnv
        ? new THREE.CylinderGeometry(0.19, 0.63, 0.93, 7)
        : isAni
          ? new THREE.DodecahedronGeometry(0.51, 0).scale(0.96, 0.86, 1.26)
          : new THREE.IcosahedronGeometry(0.51, 1).scale(0.93, 1.19, 0.93);
    addPart(root, coreGeo, mats.primary, "core_solid", [0, 0.62, 0]);
    const edgeGeo = new THREE.EdgesGeometry(cageBase);
    const lines = new THREE.LineSegments(edgeGeo, new THREE.LineBasicMaterial({ color: cfg.lineHex || "#38bdf8" }));
    lines.name = "wire_cage_lines";
    lines.position.y = 0.62;
    root.add(lines);
    const seen = new Set();
    const ptPos = [];
    const ePos = edgeGeo.getAttribute("position");
    for (let i = 0; i < ePos.count; i += 1) {
      const x = ePos.getX(i);
      const y = ePos.getY(i) + 0.62;
      const z = ePos.getZ(i);
      const key = `${Math.round(x * 200)},${Math.round(y * 200)},${Math.round(z * 200)}`;
      if (!seen.has(key)) {
        seen.add(key);
        ptPos.push(x, y, z);
      }
    }
    const ptGeo = new THREE.BufferGeometry();
    ptGeo.setAttribute("position", new THREE.Float32BufferAttribute(ptPos, 3));
    const pts = new THREE.Points(ptGeo, new THREE.PointsMaterial({ color: cfg.pointHex || "#fbbf24", size: 0.05 }));
    pts.name = "orbital_points";
    root.add(pts);
  }
  scene.add(root);
  return addStudioLights(scene);
}
