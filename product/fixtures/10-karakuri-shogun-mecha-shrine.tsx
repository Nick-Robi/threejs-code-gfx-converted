import { useMemo } from "react";
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Instance, Instances, Lightformer, OrbitControls, RoundedBox, TransformControls } from "@react-three/drei";
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";

const p3 = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
const placeGeo = (geo: THREE.BufferGeometry, pos: [number, number, number] = [0, 0, 0], rot: [number, number, number] = [0, 0, 0], scl: [number, number, number] = [1, 1, 1]) =>
  geo.applyMatrix4(new THREE.Matrix4().compose(p3(pos[0], pos[1], pos[2]), new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])), p3(scl[0], scl[1], scl[2])));
const lathe = (pts: [number, number][], segs = 64) => new THREE.LatheGeometry(pts.map(([r, y]) => new THREE.Vector2(Math.max(0.001, r), y)), segs);
const splineTube = (pts: THREE.Vector3[], segs = 44, rad = 0.02, rSegs = 16) => new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), segs, rad, rSegs, false);
const boxPart = (w: number, h: number, d: number, pos: [number, number, number], rot: [number, number, number] = [0, 0, 0]) => placeGeo(new THREE.BoxGeometry(w, h, d), pos, rot);
const cylPart = (rt: number, rb: number, h: number, segs: number, pos: [number, number, number], rot: [number, number, number] = [0, 0, 0]) => placeGeo(new THREE.CylinderGeometry(rt, rb, h, segs), pos, rot);

function extrudeContour(pts: [number, number][], depth: number, bevel = 0.008, curveSegs = 6): THREE.BufferGeometry {
  const sh = new THREE.Shape();
  sh.moveTo(pts[0][0], pts[0][1]);
  for (let i = 1; i < pts.length; i += 1) sh.lineTo(pts[i][0], pts[i][1]);
  sh.closePath();
  return new THREE.ExtrudeGeometry(sh, { depth, bevelEnabled: bevel > 0, bevelSize: bevel, bevelThickness: bevel, bevelSegments: 2, curveSegments: curveSegs, steps: 1 }).translate(0, 0, -depth * 0.5);
}

function curvedArmorLame(width: number, height: number, arcRad: number, arcAngle: number, thick: number, segs = 32): THREE.BufferGeometry {
  const pts: [number, number][] = [];
  for (let i = 0; i <= segs; i += 1) {
    const a = -arcAngle * 0.5 + (arcAngle * i) / segs;
    pts.push([Math.sin(a) * arcRad, Math.cos(a) * arcRad - arcRad]);
  }
  for (let i = segs; i >= 0; i -= 1) {
    const a = -arcAngle * 0.5 + (arcAngle * i) / segs;
    pts.push([Math.sin(a) * (arcRad - thick), Math.cos(a) * (arcRad - thick) - arcRad]);
  }
  const g = extrudeContour(pts, height, Math.min(0.004, thick * 0.22), 4).rotateX(Math.PI * 0.5);
  return g.scale(width / Math.max(0.02, 2 * Math.sin(arcAngle * 0.5) * arcRad), 1, 1);
}

function fuseGeos(items: THREE.BufferGeometry[]): THREE.BufferGeometry {
  const clean: THREE.BufferGeometry[] = [];
  for (const raw of items) {
    const g = raw.index ? raw.toNonIndexed() : raw.clone();
    if (!g.getAttribute("normal")) g.computeVertexNormals();
    if (!g.getAttribute("uv")) g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(g.getAttribute("position").count * 2), 2));
    for (const k of Object.keys(g.attributes)) if (k !== "position" && k !== "normal" && k !== "uv") g.deleteAttribute(k);
    clean.push(g);
  }
  const out = mergeGeometries(clean, false);
  for (const g of clean) g.dispose();
  out.computeBoundingBox();
  out.computeBoundingSphere();
  return out;
}

function createHeraldicCrestTexture(): THREE.CanvasTexture {
  const c = Object.assign(document.createElement("canvas"), { width: 1024, height: 1024 });
  const ctx = c.getContext("2d");
  if (ctx) {
    const bg = ctx.createRadialGradient(512, 512, 60, 512, 512, 680);
    bg.addColorStop(0, "#231216"); bg.addColorStop(0.65, "#150c10"); bg.addColorStop(1, "#0c090c");
    ctx.fillStyle = bg; ctx.fillRect(0, 0, 1024, 1024);
    ctx.strokeStyle = "rgba(218, 172, 74, 0.22)"; ctx.lineWidth = 3;
    for (let y = 0; y < 1024; y += 48) for (let x = 0; x < 1024; x += 48) { ctx.beginPath(); ctx.arc(x + (y % 96 === 0 ? 24 : 0), y, 22, 0, Math.PI * 2); ctx.stroke(); }
    ctx.strokeStyle = "#e2b24a"; ctx.lineWidth = 16; ctx.strokeRect(44, 44, 936, 936);
    ctx.lineWidth = 10;
    for (const rad of [310, 274]) { ctx.beginPath(); ctx.arc(512, 512, rad, 0, Math.PI * 2); ctx.stroke(); }
    ctx.fillStyle = "#e6b84f";
    for (let p = 0; p < 16; p += 1) {
      const a = (p / 16) * Math.PI * 2;
      ctx.save(); ctx.translate(512 + Math.cos(a) * 155, 512 + Math.sin(a) * 155); ctx.rotate(a);
      ctx.beginPath(); ctx.ellipse(0, 0, 88, 28, 0, 0, Math.PI * 2); ctx.fill(); ctx.restore();
    }
    ctx.fillStyle = "#8e161a"; ctx.beginPath(); ctx.arc(512, 512, 74, 0, Math.PI * 2); ctx.fill();
    ctx.strokeStyle = "#f4cf72"; ctx.lineWidth = 8; ctx.stroke();
  }
  const tex = new THREE.CanvasTexture(c); tex.colorSpace = THREE.SRGBColorSpace; tex.needsUpdate = true;
  return tex;
}

function createDamascusHamonTexture(): THREE.CanvasTexture {
  const c = Object.assign(document.createElement("canvas"), { width: 1024, height: 1024 });
  const ctx = c.getContext("2d");
  if (ctx) {
    const g = ctx.createLinearGradient(0, 0, 1024, 0);
    g.addColorStop(0, "#4c535e");
    g.addColorStop(0.62, "#8c96a4");
    g.addColorStop(0.78, "#dce6f2");
    g.addColorStop(1, "#eef6ff");
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 1024, 1024);
    for (let w = 0; w < 90; w += 1) {
      ctx.strokeStyle = w % 2 === 0 ? "rgba(38,44,54,0.22)" : "rgba(235,244,255,0.18)";
      ctx.lineWidth = 3;
      ctx.beginPath();
      for (let y = 0; y <= 1024; y += 16) {
        const x = w * 8 + Math.sin(y * 0.025 + w * 0.6) * 18;
        if (y === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
    }
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 10;
    ctx.beginPath();
    for (let y = 0; y <= 1024; y += 8) {
      const x = 740 + Math.sin(y * 0.055) * 34 + Math.cos(y * 0.13) * 12;
      if (y === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

function createUrushiLacquerMaterial(keyId: string, baseHex: string, fleckHex: string): THREE.MeshPhysicalMaterial {
  const mat = new THREE.MeshPhysicalMaterial({ color: new THREE.Color(baseHex), roughness: 0.2, metalness: 0.18, clearcoat: 0.92, clearcoatRoughness: 0.08, ior: 1.54 });
  const fleck = new THREE.Color(fleckHex);
  mat.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", "#include <common>\nvarying vec3 vUrushiWorld;")
      .replace("#include <worldpos_vertex>", "#include <worldpos_vertex>\nvUrushiWorld = (modelMatrix * vec4(transformed, 1.0)).xyz;");
    shader.fragmentShader = shader.fragmentShader
      .replace(
        "#include <common>",
        `#include <common>
        varying vec3 vUrushiWorld;
        float urushiHash(vec3 p) { p = fract(p * 0.3183099 + vec3(0.11, 0.17, 0.23)); p *= 19.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
        float urushiNoise(vec3 x) {
          vec3 i = floor(x); vec3 f = fract(x); f = f * f * (3.0 - 2.0 * f);
          return mix(
            mix(mix(urushiHash(i), urushiHash(i + vec3(1,0,0)), f.x), mix(urushiHash(i + vec3(0,1,0)), urushiHash(i + vec3(1,1,0)), f.x), f.y),
            mix(mix(urushiHash(i + vec3(0,0,1)), urushiHash(i + vec3(1,0,1)), f.x), mix(urushiHash(i + vec3(0,1,1)), urushiHash(i + vec3(1,1,1)), f.x), f.y), f.z
          );
        }`,
      )
      .replace(
        "#include <color_fragment>",
        `#include <color_fragment>
        float makie = smoothstep(0.76, 0.93, urushiNoise(vUrushiWorld * 26.0));
        float cloud = urushiNoise(vUrushiWorld * 4.5);
        diffuseColor.rgb = mix(diffuseColor.rgb * (0.78 + 0.35 * cloud), vec3(${fleck.r.toFixed(3)}, ${fleck.g.toFixed(3)}, ${fleck.b.toFixed(3)}), makie * 0.75);`,
      )
      .replace(
        "#include <metalnessmap_fragment>",
        `#include <metalnessmap_fragment>
        float mDust = smoothstep(0.76, 0.93, urushiNoise(vUrushiWorld * 26.0));
        metalnessFactor = clamp(mix(metalnessFactor, 0.94, mDust), 0.04, 0.96);`,
      );
  };
  mat.customProgramCacheKey = () => keyId;
  return mat;
}

function buildShrineAndToriiGeos() {
  const basalt: THREE.BufferGeometry[] = [cylPart(1.36, 1.48, 0.12, 8, [0, 0.06, 0], [0, Math.PI / 8, 0]), cylPart(1.14, 1.24, 0.1, 8, [0, 0.17, 0], [0, Math.PI / 8, 0])];
  const brass: THREE.BufferGeometry[] = [lathe([[0.86, 0.215], [1.06, 0.215], [1.08, 0.24], [0.85, 0.245], [0.84, 0.22]], 64)];
  const [cables, spiritCores]: [THREE.BufferGeometry[], THREE.BufferGeometry[]] = [[], []];
  for (let i = 0; i < 8; i += 1) {
    const a = (i / 8) * Math.PI * 2;
    const [cx, cz] = [Math.cos(a), Math.sin(a)];
    brass.push(boxPart(0.055, 0.025, 0.34, [cx * 0.96, 0.232, cz * 0.96], [0, -a, 0]));
    if (i % 2 === 0) {
      const [lx, lz] = [cx * 1.18, cz * 1.18];
      basalt.push(cylPart(0.085, 0.11, 0.22, 6, [lx, 0.23, lz]), boxPart(0.19, 0.04, 0.19, [lx, 0.36, lz]), cylPart(0.15, 0.04, 0.11, 6, [lx, 0.56, lz]));
      spiritCores.push(cylPart(0.052, 0.052, 0.13, 16, [lx, 0.44, lz]));
    } else {
      cables.push(splineTube([p3(cx * 1.04, 0.23, cz * 1.04), p3(cx * 0.74, 0.29, cz * 0.74), p3(cx * 0.46, 0.24, cz * 0.46), p3(cx * 0.28, 0.36, cz * 0.28)], 28, 0.024, 12));
    }
  }
  const toriiCrimson: THREE.BufferGeometry[] = [boxPart(1.92, 0.11, 0.095, [0, 2.26, -0.78]), cylPart(0.045, 0.052, 0.32, 16, [0, 2.42, -0.78])];
  const toriiObsidian: THREE.BufferGeometry[] = [];
  for (const s of [-1, 1]) {
    toriiCrimson.push(cylPart(0.078, 0.096, 2.38, 32, [s * 0.76, 1.38, -0.78], [0, 0, -s * 0.03]));
    toriiObsidian.push(cylPart(0.125, 0.145, 0.22, 24, [s * 0.79, 0.31, -0.78]), boxPart(0.18, 0.07, 0.18, [s * 0.73, 2.26, -0.78]));
  }
  const kasagiCurve = Array.from({ length: 25 }, (_, i) => p3((i / 24 - 0.5) * 2.46, 2.58 + Math.pow(Math.abs(i / 24 - 0.5) * 2, 2.2) * 0.19, -0.78));
  toriiCrimson.push(splineTube(kasagiCurve, 44, 0.074, 16));
  toriiObsidian.push(splineTube(kasagiCurve.map((pt) => p3(pt.x * 0.94, pt.y - 0.085, pt.z)), 40, 0.052, 14));

  const ringMulti = new THREE.CylinderGeometry(0.83, 0.83, 0.04, 48, 1, false);
  ringMulti.clearGroups();
  const totalIdx = ringMulti.index ? ringMulti.index.count : 0;
  const halfIdx = Math.floor(totalIdx / 6) * 3;
  ringMulti.addGroup(0, halfIdx, 0);
  ringMulti.addGroup(halfIdx, totalIdx - halfIdx, 1);

  return {
    basaltGeo: fuseGeos(basalt), shrineBrassGeo: fuseGeos(brass), cableGeo: fuseGeos(cables), spiritCoreGeo: fuseGeos(spiritCores),
    toriiCrimsonGeo: fuseGeos(toriiCrimson), toriiObsidianGeo: fuseGeos(toriiObsidian), calibMultiGeo: ringMulti,
  };
}

function buildShogunMechaGeos() {
  const crimsonArmor: THREE.BufferGeometry[] = [];
  const obsidianFrame: THREE.BufferGeometry[] = [];
  const giltTrim: THREE.BufferGeometry[] = [];
  const plasmaGlow: THREE.BufferGeometry[] = [];
  const thrusterIridescent: THREE.BufferGeometry[] = [];

  for (let v = 0; v < 10; v += 1) obsidianFrame.push(cylPart(0.062, 0.07, 0.05, 18, [0, 1.08 + v * 0.068, -0.11 - Math.sin((v / 9) * Math.PI) * 0.03]));
  for (let rib = 0; rib < 5; rib += 1) {
    crimsonArmor.push(
      placeGeo(curvedArmorLame(0.54 - rib * 0.015, 0.068, 0.34, 1.55, 0.032, 24), [0, 1.24 + rib * 0.064, 0.19], [0.06, 0, 0]),
      placeGeo(curvedArmorLame(0.48 - rib * 0.015, 0.064, 0.32, 1.4, 0.028, 20), [0, 1.24 + rib * 0.064, -0.19], [-0.06, Math.PI, 0]),
    );
  }
  giltTrim.push(lathe([[0.09, -0.02], [0.135, -0.01], [0.145, 0.02], [0.115, 0.04], [0.09, 0.035]], 36).rotateX(Math.PI * 0.5).translate(0, 1.44, 0.21), boxPart(0.18, 0.32, 0.14, [0, 2.46, -0.78]));
  for (let vane = 0; vane < 12; vane += 1) {
    const a = (vane / 12) * Math.PI * 2;
    plasmaGlow.push(boxPart(0.014, 0.065, 0.024, [Math.cos(a) * 0.052, 1.44 + Math.sin(a) * 0.052, 0.19], [0, 0, a]));
  }
  plasmaGlow.push(new THREE.IcosahedronGeometry(0.042, 2).translate(0, 1.44, 0.18));

  for (let t = 0; t < 6; t += 1) {
    const a = (t / 6) * Math.PI * 2 + Math.PI / 6;
    const [tx, tz] = [Math.cos(a) * 0.25, Math.sin(a) * 0.22];
    for (let l = 0; l < 4; l += 1) {
      crimsonArmor.push(placeGeo(curvedArmorLame(0.22 + l * 0.016, 0.058, 0.28, 0.85, 0.022, 16), [tx * (1 + l * 0.11), 1.07 - l * 0.056, tz * (1 + l * 0.11)], [0.22 * Math.sin(a), -a + Math.PI * 0.5, -0.22 * Math.cos(a)]));
    }
  }

  for (const s of [-1, 1]) {
    thrusterIridescent.push(lathe([[0.04, 0], [0.105, 0.03], [0.12, 0.16], [0.09, 0.28], [0.115, 0.34], [0.075, 0.36]], 36).rotateX(-2.65).translate(s * 0.22, 1.56, -0.32));
    for (let b = 0; b < 14; b += 1) {
      const ba = (b / 14) * Math.PI * 2;
      obsidianFrame.push(boxPart(0.008, 0.065, 0.024, [s * 0.22 + Math.cos(ba) * 0.048, 1.54 + Math.sin(ba) * 0.048, -0.34], [0.45, 0, ba]));
    }
    plasmaGlow.push(cylPart(0.058, 0.042, 0.04, 24, [s * 0.22, 1.28, -0.45], [0.48, 0, 0]));
    obsidianFrame.push(splineTube([p3(s * 0.16, 1.58, -0.24), p3(s * 0.24, 1.98, -0.34), p3(s * 0.27, 2.34, -0.38)], 24, 0.015, 10));
    crimsonArmor.push(placeGeo(curvedArmorLame(0.18, 0.44, 0.4, 0.5, 0.012, 14), [s * 0.26, 2.08, -0.44], [0, s * 0.25, 0]));

    const legX = s * 0.22;
    obsidianFrame.push(
      cylPart(0.078, 0.068, 0.42, 24, [legX, 0.84, 0.02], [0.08, 0, -s * 0.06]),
      new THREE.SphereGeometry(0.082, 22, 16).translate(legX * 1.06, 0.62, 0.05),
      cylPart(0.022, 0.022, 0.34, 14, [legX * 1.05 - s * 0.045, 0.46, -0.05], [-0.12, 0, 0]),
      cylPart(0.022, 0.022, 0.34, 14, [legX * 1.05 + s * 0.045, 0.46, -0.05], [-0.12, 0, 0]),
      cylPart(0.072, 0.055, 0.38, 24, [legX * 1.08, 0.43, 0.01], [-0.08, 0, s * 0.03]),
    );
    crimsonArmor.push(
      lathe([[0.068, 0], [0.096, 0.08], [0.104, 0.24], [0.086, 0.36]], 28).translate(legX * 1.08, 0.25, 0.03),
      extrudeContour([[0, 0], [0.06, 0.04], [0.04, 0.28], [0, 0.32]], 0.024, 0.005).rotateY(Math.PI * 0.5).translate(legX * 1.08, 0.42, 0.11),
    );
    for (const toe of [-0.048, 0, 0.048]) {
      obsidianFrame.push(extrudeContour([[0, 0], [0.14, 0], [0.18, 0.035], [0.08, 0.068], [0, 0.055]], 0.032, 0.005).rotateY(-Math.PI * 0.5 + toe * 2.2).translate(legX * 1.08 + toe, 0.23, 0.04));
    }

    const shX = s * 0.38;
    for (let sl = 0; sl < 6; sl += 1) {
      crimsonArmor.push(placeGeo(curvedArmorLame(0.28, 0.062, 0.24, 1.25, 0.022, 18), [shX + s * (0.04 + sl * 0.012), 1.56 - sl * 0.052, 0.01], [0, s * Math.PI * 0.5, -s * 0.26]));
    }
    giltTrim.push(new THREE.SphereGeometry(0.038, 18, 14).scale(0.5, 1, 1).translate(shX + s * 0.09, 1.54, 0.01));
    const armBend = s === 1 ? -0.58 : -0.28;
    obsidianFrame.push(
      cylPart(0.056, 0.048, 0.28, 22, [shX + s * 0.02, 1.33, 0.03], [0.15, 0, -s * 0.14]),
      new THREE.SphereGeometry(0.058, 20, 14).translate(shX + s * 0.05, 1.18, 0.07),
      cylPart(0.054, 0.044, 0.29, 22, [shX + s * 0.06, 1.05, 0.16], [armBend, 0, s * 0.08]),
    );
    crimsonArmor.push(placeGeo(curvedArmorLame(0.14, 0.24, 0.12, 1.7, 0.018, 16), [shX + s * 0.08, 1.06, 0.18], [armBend, s * 0.4, 0]));
    for (let f = 0; f < 5; f += 1) {
      obsidianFrame.push(cylPart(0.009, 0.007, 0.065, 10, [shX + s * (0.04 + (f - 2) * 0.012), 0.91, 0.25 + (f === 0 ? -0.02 : 0.01)], [armBend - 0.35, 0, 0]));
    }
  }

  const kabutoY = 1.73;
  crimsonArmor.push(lathe([[0.01, 0.19], [0.09, 0.18], [0.145, 0.11], [0.155, 0.02], [0.135, -0.02]], 36).translate(0, kabutoY, -0.01));
  for (let r = 0; r < 20; r += 1) {
    const a = (r / 20) * Math.PI * 2;
    giltTrim.push(splineTube([p3(Math.cos(a) * 0.148, kabutoY + 0.01, Math.sin(a) * 0.148 - 0.01), p3(Math.cos(a) * 0.12, kabutoY + 0.12, Math.sin(a) * 0.12 - 0.01), p3(Math.cos(a) * 0.03, kabutoY + 0.195, Math.sin(a) * 0.03 - 0.01)], 14, 0.0045, 6));
  }
  for (let sk = 0; sk < 4; sk += 1) {
    crimsonArmor.push(placeGeo(curvedArmorLame(0.34 + sk * 0.03, 0.038, 0.19 + sk * 0.016, 2.35, 0.014, 24), [0, kabutoY - 0.02 - sk * 0.034, -0.03], [-0.24, Math.PI, 0]));
  }
  for (const s of [-1, 1]) {
    giltTrim.push(splineTube([p3(s * 0.03, kabutoY + 0.08, 0.145), p3(s * 0.16, kabutoY + 0.17, 0.17), p3(s * 0.27, kabutoY + 0.34, 0.14), p3(s * 0.22, kabutoY + 0.51, 0.09)], 26, 0.015, 10));
  }
  giltTrim.push(cylPart(0.052, 0.052, 0.016, 28, [0, kabutoY + 0.16, 0.155], [Math.PI * 0.5, 0, 0]));
  obsidianFrame.push(lathe([[0.04, -0.11], [0.105, -0.07], [0.115, 0.01], [0.09, 0.04]], 24).translate(0, kabutoY - 0.01, 0.02));
  plasmaGlow.push(placeGeo(curvedArmorLame(0.15, 0.028, 0.12, 1.5, 0.012, 16), [0, kabutoY + 0.025, 0.125]));

  const bladePts = Array.from({ length: 28 }, (_, i) => p3(0.45 + (i / 27) * 0.18, 0.96 + (i / 27) * 0.88 + Math.pow(i / 27, 2.1) * 0.18, 0.34 + (i / 27) * 0.54));
  const bladeGeo = splineTube(bladePts, 40, 0.019, 8).scale(0.36, 1, 1);
  giltTrim.push(cylPart(0.056, 0.056, 0.014, 24, [0.45, 0.95, 0.33], [0.62, 0.2, -0.18]), splineTube([p3(-0.34, 1.06, 0.16), p3(-0.4, 0.88, -0.18), p3(-0.44, 0.72, -0.58)], 24, 0.024, 10));
  obsidianFrame.push(cylPart(0.018, 0.02, 0.28, 16, [0.42, 0.83, 0.24], [0.62, 0.2, -0.18]));

  return {
    crimsonGeo: fuseGeos(crimsonArmor), obsidianGeo: fuseGeos(obsidianFrame), giltGeo: fuseGeos(giltTrim),
    plasmaGeo: fuseGeos(plasmaGlow), thrusterGeo: fuseGeos(thrusterIridescent), katanaBladeGeo: bladeGeo,
  };
}

function ShogunMechaShrineAssembly() {
  const assets = useMemo(() => {
    const [shrine, mecha] = [buildShrineAndToriiGeos(), buildShogunMechaGeos()];
    const [crestMap, bladeMap] = [createHeraldicCrestTexture(), createDamascusHamonTexture()];
    const crimsonUrushi = createUrushiLacquerMaterial("t2a-shogun-crimson-urushi-v1", "#7e1217", "#eab949");
    const obsidianUrushi = createUrushiLacquerMaterial("t2a-shogun-obsidian-urushi-v1", "#181a20", "#c99b3b");
    const visibleBrass = new THREE.MeshStandardMaterial({ color: "#c99b3b", metalness: 0.92, roughness: 0.22 });
    const hiddenDiagnosticMat = new THREE.MeshBasicMaterial({ color: "#ff00ff", visible: false });
    const boltPositions: [number, number, number][] = Array.from({ length: 16 }, (_, i) => [Math.cos((i / 16) * Math.PI * 2) * 1.28, 0.13, Math.sin((i / 16) * Math.PI * 2) * 1.28]);
    const fanGeo = fuseGeos([lathe([[0.01, 0], [0.16, 0.01], [0.17, 0.03], [0.01, 0.04]], 32).rotateX(Math.PI * 0.5), cylPart(0.016, 0.02, 0.34, 16, [0, -0.18, 0.02])]);
    return { ...shrine, ...mecha, crestMap, bladeMap, crimsonUrushi, obsidianUrushi, calibMats: [visibleBrass, hiddenDiagnosticMat], boltPositions, fanGeo };
  }, []);

  return (
    <group name="shogun_shrine_root">
      <group name="docking_plinth_assembly">
        <mesh name="volcanic_basalt_docking_pad" geometry={assets.basaltGeo} userData={{ three2assetRole: "asset" }} castShadow receiveShadow>
          <meshStandardMaterial color="#2a2d33" roughness={0.84} metalness={0.08} />
        </mesh>
        <mesh name="docking_brass_conduit_tracks" geometry={assets.shrineBrassGeo} castShadow receiveShadow>
          <meshPhysicalMaterial color="#c89a3c" metalness={0.92} roughness={0.22} clearcoat={0.6} clearcoatRoughness={0.18} />
        </mesh>
        <mesh name="braided_umbilical_cables" geometry={assets.cableGeo} castShadow>
          <meshPhysicalMaterial color="#1e232b" roughness={0.48} metalness={0.35} sheen={0.4} sheenRoughness={0.6} />
        </mesh>
        <mesh name="lantern_spirit_cores" geometry={assets.spiritCoreGeo}>
          <meshStandardMaterial color="#b6fbff" emissive="#18e0ff" emissiveIntensity={3.4} roughness={0.15} />
        </mesh>
        <mesh name="dock_calibration_collar" geometry={assets.calibMultiGeo} material={assets.calibMats} position={[0, 0.22, 0]} />
        <Instances name="perimeter_dock_anchor_bolts" limit={16}>
          <cylinderGeometry args={[0.028, 0.032, 0.05, 12]} />
          <meshStandardMaterial color="#d4a647" metalness={0.94} roughness={0.2} />
          {assets.boltPositions.map((pos, idx) => <Instance key={idx} position={pos} />)}
        </Instances>
      </group>
      <group name="torii_calibration_gantry">
        <mesh name="torii_vermilion_lacquer_arch" geometry={assets.toriiCrimsonGeo} material={assets.crimsonUrushi} castShadow />
        <mesh name="torii_obsidian_caps_and_bases" geometry={assets.toriiObsidianGeo} material={assets.obsidianUrushi} castShadow />
      </group>
      <group name="shogun_mecha_root">
        <mesh name="shogun_crimson_lamellar_armor" geometry={assets.crimsonGeo} material={assets.crimsonUrushi} castShadow receiveShadow />
        <mesh name="shogun_obsidian_actuator_frame" geometry={assets.obsidianGeo} material={assets.obsidianUrushi} castShadow receiveShadow />
        <mesh name="shogun_gilded_kuwagata_and_trim" geometry={assets.giltGeo} castShadow>
          <meshPhysicalMaterial color="#e8bc54" metalness={0.95} roughness={0.16} clearcoat={0.78} clearcoatRoughness={0.1} />
        </mesh>
        <mesh name="shogun_cryo_iridescent_thrusters" geometry={assets.thrusterGeo} castShadow>
          <meshPhysicalMaterial color="#6d7b94" metalness={0.92} roughness={0.18} iridescence={0.88} iridescenceIOR={1.38} clearcoat={0.7} />
        </mesh>
        <mesh name="shogun_plasma_reactor_and_optics" geometry={assets.plasmaGeo}>
          <meshStandardMaterial color="#d8ffff" emissive="#00dcff" emissiveIntensity={3.8} roughness={0.12} />
        </mesh>
        <RoundedBox name="do_maru_heraldic_breastplate" args={[0.32, 0.26, 0.055]} radius={0.014} smoothness={4} position={[0, 1.44, 0.2]}>
          <meshPhysicalMaterial map={assets.crestMap} metalness={0.55} roughness={0.24} clearcoat={0.86} clearcoatRoughness={0.1} />
        </RoundedBox>
        <mesh name="reactor_quartz_shield" position={[0, 1.44, 0.245]} rotation={[Math.PI * 0.5, 0, 0]}>
          <cylinderGeometry args={[0.088, 0.088, 0.026, 24]} />
          <meshPhysicalMaterial color="#e6fbff" transmission={0.88} transparent opacity={1} ior={1.56} thickness={0.14} roughness={0.06} />
        </mesh>
        <mesh name="odachi_damascus_katana_blade" geometry={assets.katanaBladeGeo} castShadow>
          <meshPhysicalMaterial map={assets.bladeMap} metalness={0.96} roughness={0.12} clearcoat={0.65} clearcoatRoughness={0.08} />
        </mesh>
      </group>
      <TransformControls position={[-0.78, 1.72, 0.28]}>
        <group name="gunbai_escort_drone_pivot">
          <mesh name="gunbai_war_fan_drone" geometry={assets.fanGeo} castShadow>
            <meshPhysicalMaterial map={assets.crestMap} metalness={0.72} roughness={0.2} clearcoat={0.85} />
          </mesh>
        </group>
      </TransformControls>
    </group>
  );
}

export default function KarakuriShogunMechaShrineScene() {
  return (
    <Canvas shadows camera={{ position: [2.7, 1.9, 3.3], fov: 42 }}>
      <ambientLight intensity={0.5} />
      <directionalLight position={[4.5, 7.5, 5.0]} intensity={2.4} castShadow />
      <directionalLight position={[-4.0, 3.8, -4.2]} intensity={1.0} color="#9fc5ff" />
      <ShogunMechaShrineAssembly />
      <OrbitControls />
      <Environment resolution={64}>
        <Lightformer intensity={2.2} position={[0, 5, 3]} scale={[6, 6, 1]} />
        <Lightformer intensity={1.2} position={[-4, 3, -3]} scale={[5, 4, 1]} color="#a6ccff" />
      </Environment>
      <ContactShadows position={[0, 0, 0]} opacity={0.4} scale={6} blur={2} />
    </Canvas>
  );
}
