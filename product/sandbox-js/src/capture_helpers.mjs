import { THREE, THREE_TSL, THREE_WEBGPU } from "./vendor_refs.mjs";
import { mappedIridescenceNode } from "./material_meta.mjs";

export const VIEW_SPECS = [
  { index: 0, view: "ortho-front", fileName: "view_00.png", projection: "orthographic", direction: [0, 0, 1], up: [0, 1, 0] },
  { index: 1, view: "ortho-back", fileName: "view_01.png", projection: "orthographic", direction: [0, 0, -1], up: [0, 1, 0] },
  { index: 2, view: "ortho-left", fileName: "view_02.png", projection: "orthographic", direction: [-1, 0, 0], up: [0, 1, 0] },
  { index: 3, view: "ortho-right", fileName: "view_03.png", projection: "orthographic", direction: [1, 0, 0], up: [0, 1, 0] },
  { index: 4, view: "ortho-top", fileName: "view_04.png", projection: "orthographic", direction: [0, 1, 0], up: [0, 0, -1] },
  { index: 5, view: "ortho-bottom", fileName: "view_05.png", projection: "orthographic", direction: [0, -1, 0], up: [0, 0, 1] },
  { index: 6, view: "persp-000", fileName: "view_06.png", projection: "perspective", direction: [0, 0.422618, 0.906308], up: [0, 1, 0], fovDeg: 35 },
  { index: 7, view: "persp-045", fileName: "view_07.png", projection: "perspective", direction: [0.640856, 0.422618, 0.640856], up: [0, 1, 0], fovDeg: 35 },
  { index: 8, view: "persp-090", fileName: "view_08.png", projection: "perspective", direction: [0.906308, 0.422618, 0], up: [0, 1, 0], fovDeg: 35 },
  { index: 9, view: "persp-135", fileName: "view_09.png", projection: "perspective", direction: [0.640856, 0.422618, -0.640856], up: [0, 1, 0], fovDeg: 35 },
  { index: 10, view: "persp-180", fileName: "view_10.png", projection: "perspective", direction: [0, 0.422618, -0.906308], up: [0, 1, 0], fovDeg: 35 },
  { index: 11, view: "persp-225", fileName: "view_11.png", projection: "perspective", direction: [-0.640856, 0.422618, -0.640856], up: [0, 1, 0], fovDeg: 35 },
  { index: 12, view: "persp-270", fileName: "view_12.png", projection: "perspective", direction: [-0.906308, 0.422618, 0], up: [0, 1, 0], fovDeg: 35 },
  { index: 13, view: "persp-315", fileName: "view_13.png", projection: "perspective", direction: [-0.640856, 0.422618, 0.640856], up: [0, 1, 0], fovDeg: 35 },
];

function khronosNeutralToneMap(r, g, b) {
  const m = Math.min(r, g, b);
  const off = m < 0.08 ? m - 6.25 * m * m : 0.04;
  r -= off; g -= off; b -= off;
  const peak = Math.max(r, g, b);
  if (peak < 0.76) return [r, g, b];
  const d = 1 - 0.76, np = 1 - (d * d) / (peak + d - 0.76), ratio = np / peak;
  r *= ratio; g *= ratio; b *= ratio;
  const desat = 1 - 1 / (0.15 * (peak - np) + 1);
  return [r + (np - r) * desat, g + (np - g) * desat, b + (np - b) * desat];
}

function linToSrgbByte(v) {
  const c = v <= 0 ? 0 : v >= 1 ? 1 : v;
  const s = c <= 0.0031308 ? c * 12.92 : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  return Math.max(0, Math.min(255, Math.round(s * 255)));
}

function linByte(v) {
  return Math.max(0, Math.min(255, Math.round((v <= 0 ? 0 : v >= 1 ? 1 : v) * 255)));
}

let halfLut = null;
function getHalfLut() {
  if (halfLut) return halfLut;
  halfLut = new Float32Array(65536);
  for (let i = 0; i < 65536; i += 1) halfLut[i] = THREE.DataUtils.fromHalfFloat(i);
  return halfLut;
}

const SRGB_TO_LIN = Float32Array.from({ length: 256 }, (_, i) => {
  const c = i / 255;
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
});

export function downsampleAlbedoSsaa2(src, w, h, opts = {}) {
  const { isFloat = false, flipY = false, useAlpha = true, coverageMask = null } = opts;
  const sw = w * 2, sh = h * 2;
  if (!isFloat && (!coverageMask || coverageMask.length !== src.length)) throw new Error("8-bit albedo SSAA needs a binary coverage mask.");
  const lut = isFloat && src instanceof Uint16Array ? getHalfLut() : null;
  const out = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y += 1) {
    for (let x = 0; x < w; x += 1) {
      let r = 0, g = 0, b = 0, cov = 0;
      for (let dy = 0; dy < 2; dy += 1) {
        const sy = flipY ? sh - 1 - (y * 2 + dy) : y * 2 + dy;
        for (let dx = 0; dx < 2; dx += 1) {
          const si = (sy * sw + (x * 2 + dx)) * 4;
          if (isFloat) {
            const a = lut ? lut[src[si + 3]] : src[si + 3];
            if (a > 0.5) {
              r += lut ? lut[src[si]] : src[si];
              g += lut ? lut[src[si + 1]] : src[si + 1];
              b += lut ? lut[src[si + 2]] : src[si + 2];
              cov += 1;
            }
          } else if (coverageMask[si] === 255) {
            const sa = src[si + 3];
            // WHY(invariant): `coverageMask` decides inclusion; MSAA resolve stores colour times coverage, so divide by alpha to undo it.
            const un = useAlpha && sa > 0 && sa < 255 ? 255 / sa : 1;
            if (!useAlpha || sa > 0) {
              r += SRGB_TO_LIN[Math.min(255, Math.round(src[si] * un))];
              g += SRGB_TO_LIN[Math.min(255, Math.round(src[si + 1] * un))];
              b += SRGB_TO_LIN[Math.min(255, Math.round(src[si + 2] * un))];
              cov += 1;
            }
          }
        }
      }
      const di = (y * w + x) * 4;
      if (cov > 0) {
        out[di] = linToSrgbByte(r / cov);
        out[di + 1] = linToSrgbByte(g / cov);
        out[di + 2] = linToSrgbByte(b / cov);
      }
      out[di + 3] = 255;
    }
  }
  return out;
}

export function encodeFloatFrameToPng(canvas, ctx, pixels, w, h, pass, bgHex, flipY, preserveBgHex = false) {
  const img = ctx.createImageData(w, h), d = img.data;
  const bgR = (bgHex >> 16) & 255, bgG = (bgHex >> 8) & 255, bgB = bgHex & 255;
  const bgLin = preserveBgHex ? new THREE.Color(bgHex) : null;
  const lut = pixels instanceof Uint16Array ? getHalfLut() : null;
  for (let y = 0; y < h; y += 1) {
    const sRow = (flipY ? h - 1 - y : y) * w * 4, dRow = y * w * 4;
    for (let x = 0; x < w; x += 1) {
      const si = sRow + x * 4, di = dRow + x * 4;
      const r = lut ? lut[pixels[si]] : pixels[si];
      const g = lut ? lut[pixels[si + 1]] : pixels[si + 1];
      const b = lut ? lut[pixels[si + 2]] : pixels[si + 2];
      const a = lut ? lut[pixels[si + 3]] : pixels[si + 3];
      if (pass === "lit") {
        const isSolidBg = bgLin && a >= 0.999 &&
          Math.abs(r - bgLin.r) < 1e-3 && Math.abs(g - bgLin.g) < 1e-3 && Math.abs(b - bgLin.b) < 1e-3;
        if (a <= 1e-4 || isSolidBg) { d[di] = bgR; d[di + 1] = bgG; d[di + 2] = bgB; }
        else if (a >= 0.999) {
          const tm = khronosNeutralToneMap(r, g, b);
          d[di] = linToSrgbByte(tm[0]); d[di + 1] = linToSrgbByte(tm[1]); d[di + 2] = linToSrgbByte(tm[2]);
        } else {
          const tm = khronosNeutralToneMap(r / a, g / a, b / a), invA = 1 - a;
          d[di] = Math.round(linToSrgbByte(tm[0]) * a + bgR * invA);
          d[di + 1] = Math.round(linToSrgbByte(tm[1]) * a + bgG * invA);
          d[di + 2] = Math.round(linToSrgbByte(tm[2]) * a + bgB * invA);
        }
      } else if (pass === "albedo") {
        d[di] = linToSrgbByte(r); d[di + 1] = linToSrgbByte(g); d[di + 2] = linToSrgbByte(b);
      } else {
        d[di] = linByte(r); d[di + 1] = linByte(g); d[di + 2] = linByte(b);
      }
      d[di + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);
  return canvas.toDataURL("image/png");
}

export function encodeFloatFrameSsaa2ToPng(canvas, ctx, pixels, w, h, flipY) {
  const img = ctx.createImageData(w, h);
  img.data.set(downsampleAlbedoSsaa2(pixels, w, h, { isFloat: true, flipY, useAlpha: true }));
  ctx.putImageData(img, 0, 0);
  return canvas.toDataURL("image/png");
}

export function readWebGlCanvasToPng(renderer, canvas, ctx, scratch, w, h) {
  const gl = renderer.getContext();
  gl.finish();
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, scratch);
  const img = ctx.createImageData(w, h), d = img.data, stride = w * 4;
  for (let y = 0; y < h; y += 1) {
    const sRow = (h - 1 - y) * stride, dRow = y * stride;
    for (let i = 0; i < stride; i += 4) {
      d[dRow + i] = scratch[sRow + i]; d[dRow + i + 1] = scratch[sRow + i + 1];
      d[dRow + i + 2] = scratch[sRow + i + 2]; d[dRow + i + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);
  return canvas.toDataURL("image/png");
}

export function readWebGlCanvasSsaa2ToPng(renderer, canvas, ctx, scratch2, w, h, hasAlpha, coverageMask) {
  const gl = renderer.getContext();
  gl.finish();
  gl.readPixels(0, 0, w * 2, h * 2, gl.RGBA, gl.UNSIGNED_BYTE, scratch2);
  const img = ctx.createImageData(w, h);
  img.data.set(downsampleAlbedoSsaa2(scratch2, w, h, { isFloat: false, flipY: true, useAlpha: hasAlpha, coverageMask }));
  ctx.putImageData(img, 0, 0);
  return canvas.toDataURL("image/png");
}

export function collectRenderableMeshes(scene, excluded) {
  const out = [];
  const walk = (obj) => {
    if (excluded.has(obj) || !obj.visible) return;
    if (obj.isMesh || obj.isInstancedMesh || obj.isBatchedMesh || obj.isLine || obj.isPoints || obj.isSprite) {
      if (obj.isSkinnedMesh && obj.skeleton) obj.skeleton.update();
      out.push(obj);
    }
    const ch = obj.children || [];
    for (let i = 0; i < ch.length; i += 1) walk(ch[i]);
  };
  walk(scene);
  return out;
}

export function computeAssetBounds(meshes, framingBounds) {
  if (framingBounds && Array.isArray(framingBounds.min) && Array.isArray(framingBounds.max)) {
    const b = new THREE.Box3(
      new THREE.Vector3(framingBounds.min[0], framingBounds.min[1], framingBounds.min[2]),
      new THREE.Vector3(framingBounds.max[0], framingBounds.max[1], framingBounds.max[2]),
    );
    if (!b.isEmpty() && Number.isFinite(b.min.x) && Number.isFinite(b.max.x)) return b;
  }
  const box = new THREE.Box3(), v = new THREE.Vector3(), im = new THREE.Matrix4(), wm = new THREE.Matrix4();
  for (const m of meshes) {
    const geo = m.geometry;
    if (!geo?.attributes?.position || m.isSprite) {
      box.union(new THREE.Box3().setFromObject(m, true));
      continue;
    }
    const pose = m.isInstancedMesh && m.morphTexture ? new THREE.Mesh(geo, m.material) : m;
    const include = (matrix, start, count) => {
      const end = Math.min(start + count, geo.index?.count ?? geo.attributes.position.count);
      for (let k = Math.max(0, start); k < end; k++) {
        const i = geo.index ? geo.index.getX(k) : k;
        if (pose.getVertexPosition) pose.getVertexPosition(i, v);
        else v.fromBufferAttribute(geo.attributes.position, i);
        v.applyMatrix4(matrix);
        if (Number.isFinite(v.x + v.y + v.z)) box.expandByPoint(v);
      }
    };
    const n = m.isBatchedMesh ? m.maxInstanceCount : m.isInstancedMesh ? m.count : 1;
    for (let i = 0; i < n; i++) {
      if (m.isBatchedMesh) {
        try { if (!m.getVisibleAt(i)) continue; } catch { continue; }
        const { start, count } = m.getGeometryRangeAt(m.getGeometryIdAt(i));
        m.getMatrixAt(i, im);
        include(wm.multiplyMatrices(m.matrixWorld, im), start, count);
        continue;
      }
      if (m.isInstancedMesh) {
        m.getMatrixAt(i, im);
        wm.multiplyMatrices(m.matrixWorld, im);
        if (pose !== m) m.getMorphAt(i, pose);
      } else wm.copy(m.matrixWorld);
      const { start, count } = geo.drawRange;
      if (Array.isArray(m.material)) {
        for (const g of geo.groups) {
          if (!m.material[g.materialIndex]?.visible) continue;
          const first = Math.max(start, g.start);
          include(wm, first, Math.min(start + count, g.start + g.count) - first);
        }
      } else if (m.material?.visible !== false) include(wm, start, count);
    }
  }
  if (box.isEmpty()) { box.min.set(-0.5, 0, -0.5); box.max.set(0.5, 1, 0.5); }
  return box;
}

export function findDenseMacroTarget(meshes, center, radius) {
  const cell = Math.max(0.02, radius * 0.16);
  const counts = new Map(), sums = new Map(), v = new THREE.Vector3(), im = new THREE.Matrix4(), wm = new THREE.Matrix4();
  const pushPt = (pt) => {
    const dx = pt.x - center.x, dy = pt.y - (center.y + radius * 0.08), dz = pt.z - center.z;
    const dist = Math.hypot(dx, dy, dz);
    if (!Number.isFinite(dist) || dist > radius * 0.72) return;
    const kx = Math.round(pt.x / cell), ky = Math.round(pt.y / cell), kz = Math.round(pt.z / cell);
    const key = `${kx},${ky},${kz}`;
    const w = 1 + (pt.z >= center.z - radius * 0.1 ? 0.35 : 0);
    counts.set(key, (counts.get(key) || 0) + w);
    let s = sums.get(key);
    if (!s) { s = [0, 0, 0, 0]; sums.set(key, s); }
    s[0] += pt.x; s[1] += pt.y; s[2] += pt.z; s[3] += 1;
  };
  for (const m of meshes) {
    const pos = m.geometry?.attributes?.position;
    if (!pos || pos.count === 0) continue;
    const step = Math.max(1, Math.floor(pos.count / 1200));
    if (m.isInstancedMesh && typeof m.count === "number") {
      const iStep = Math.max(1, Math.floor(m.count / 48));
      for (let i = 0; i < m.count; i += iStep) {
        m.getMatrixAt(i, im); wm.multiplyMatrices(m.matrixWorld, im);
        for (let k = 0; k < pos.count; k += step) pushPt(v.fromBufferAttribute(pos, k).applyMatrix4(wm));
      }
    } else {
      for (let k = 0; k < pos.count; k += step) pushPt(v.fromBufferAttribute(pos, k).applyMatrix4(m.matrixWorld));
    }
  }
  let bestKey = null, bestScore = -1;
  for (const [k, sc] of counts.entries()) if (sc > bestScore) { bestScore = sc; bestKey = k; }
  if (!bestKey) return center.clone();
  const s = sums.get(bestKey);
  return new THREE.Vector3(s[0] / s[3], s[1] / s[3], s[2] / s[3]);
}

export function buildViewCamera(spec, center, radius, w, h, fitWidth = true) {
  const dir = new THREE.Vector3(spec.direction[0], spec.direction[1], spec.direction[2]).normalize();
  const aspect = w / h;
  let cam;
  if (spec.projection === "orthographic") {
    const half = radius * 1.15 / Math.min(1, aspect);
    cam = new THREE.OrthographicCamera(-half * aspect, half * aspect, half, -half, Math.max(0.001, radius * 0.05), Math.max(20, radius * 12));
    cam.position.copy(center).addScaledVector(dir, radius * 4);
  } else {
    const fov = spec.fovDeg || 35, halfY = THREE.MathUtils.degToRad(fov / 2);
    const halfFit = aspect < 1 && fitWidth ? Math.atan(Math.tan(halfY) * aspect) : halfY;
    const dist = (radius * 1.15) / Math.sin(halfFit);
    cam = new THREE.PerspectiveCamera(fov, aspect, Math.max(0.005, dist - radius * 2.8), dist + radius * 4);
    cam.position.copy(center).addScaledVector(dir, dist);
  }
  cam.up.set(spec.up[0], spec.up[1], spec.up[2]); cam.lookAt(center);
  cam.updateProjectionMatrix(); cam.updateMatrixWorld(true);
  return cam;
}

function hasNoPrimitiveNormal(orig) {
  return !!(
    orig.isLineBasicMaterial ||
    orig.isLineDashedMaterial ||
    orig.isPointsMaterial ||
    orig.userData?.three2assetPrimitiveProxy
  );
}

export function createWebGlDiagnosticMaterial(orig, pass) {
  if (pass === "lit" || ((orig.isShaderMaterial || orig.isRawShaderMaterial) && pass === "albedo")) return orig;
  const isNoNormalPrim = hasNoPrimitiveNormal(orig);
  const mat = orig.isShaderMaterial || orig.isRawShaderMaterial || (orig.isMeshBasicMaterial && pass === "normal" && !isNoNormalPrim)
    ? new THREE.MeshStandardMaterial({
        color: orig.color ? orig.color.clone() : new THREE.Color(0xffffff),
        side: orig.side, alphaMap: orig.alphaMap || null, alphaTest: orig.alphaTest || 0, map: (orig.alphaTest > 0 && orig.map) || null,
      })
    : orig.clone();
  mat.transparent = false; mat.depthWrite = true;
  const prevObc = typeof orig.onBeforeCompile === "function" ? orig.onBeforeCompile.bind(mat) : null;
  const key = typeof orig.customProgramCacheKey === "function" ? orig.customProgramCacheKey() : orig.type;
  mat.customProgramCacheKey = () => key + "::t2a_diag_" + pass + (isNoNormalPrim ? "_nn" : "");
  mat.onBeforeCompile = (shader, r) => {
    if (prevObc) prevObc(shader, r);
    const rep = pass === "alpha"
      ? "gl_FragColor = vec4(1.0, 1.0, 1.0, 1.0);"
      : pass === "albedo"
        ? "gl_FragColor = vec4(diffuseColor.rgb, 1.0);"
        : isNoNormalPrim
          ? "vec3 t2aWn = normalize((vec4(0.0, 0.0, 1.0, 0.0) * viewMatrix).xyz); gl_FragColor = vec4(t2aWn * 0.5 + 0.5, 1.0);"
          : "vec3 t2aWn = normalize((vec4(normal, 0.0) * viewMatrix).xyz); gl_FragColor = vec4(t2aWn * 0.5 + 0.5, 1.0);";
    shader.fragmentShader = shader.fragmentShader.replace("#include <opaque_fragment>", rep);
  };
  mat.needsUpdate = true;
  return mat;
}

export function createWebGpuDiagnosticMaterial(orig, pass) {
  if (pass === "lit") {
    const strength = mappedIridescenceNode(orig);
    if (!strength) return orig;
    const lit = orig.clone();
    lit.iridescenceNode = strength;
    return lit;
  }
  const isNoNormalPrim = hasNoPrimitiveNormal(orig);
  if (pass === "normal") {
    const m = new THREE_WEBGPU.NodeMaterial();
    m.lights = false; m.side = orig.side; m.alphaTest = orig.alphaTest || 0; m.transparent = false; m.depthWrite = true;
    if (orig.flatShading) m.flatShading = true;
    if (orig.positionNode) m.positionNode = orig.positionNode;
    if (orig.normalNode) m.normalNode = orig.normalNode;
    if (orig.normalMap) m.normalMap = orig.normalMap;
    if (orig.normalScale) m.normalScale = orig.normalScale.clone ? orig.normalScale.clone() : orig.normalScale;
    if (orig.normalMapType !== undefined) m.normalMapType = orig.normalMapType;
    if (orig.bumpMap) m.bumpMap = orig.bumpMap;
    if (orig.bumpScale !== undefined) m.bumpScale = orig.bumpScale;
    if (orig.alphaMap) m.alphaMap = orig.alphaMap;
    if (orig.alphaTestNode) m.alphaTestNode = orig.alphaTestNode;
    if (orig.maskNode) m.maskNode = orig.maskNode;
    if (orig.alphaTest > 0) {
      if (orig.opacityNode) m.opacityNode = orig.opacityNode;
      else if (orig.map && !orig.alphaMap) m.opacityNode = THREE_TSL.texture(orig.map).a;
    }
    m.colorNode = THREE_TSL.vec3(1, 1, 1);
    const nVec = isNoNormalPrim
      ? THREE_TSL.cameraWorldMatrix.mul(THREE_TSL.vec4(0, 0, 1, 0)).xyz.normalize()
      : THREE_TSL.normalWorld.normalize();
    m.outputNode = THREE_TSL.vec4(nVec.mul(0.5).add(0.5), THREE_TSL.float(1));
    return m;
  }
  const m = new THREE_WEBGPU.MeshBasicNodeMaterial({ side: orig.side, alphaTest: orig.alphaTest || 0, transparent: false, depthWrite: true });
  if (orig.positionNode) m.positionNode = orig.positionNode;
  if (orig.alphaMap) m.alphaMap = orig.alphaMap;
  if (orig.alphaTestNode) m.alphaTestNode = orig.alphaTestNode;
  if (orig.maskNode) m.maskNode = orig.maskNode;
  if (orig.alphaTest > 0) {
    if (orig.opacityNode) m.opacityNode = orig.opacityNode;
    else if (orig.map && !orig.alphaMap && pass === "alpha") m.opacityNode = THREE_TSL.texture(orig.map).a;
  }
  if (pass === "alpha") { m.colorNode = THREE_TSL.vec3(1, 1, 1); m.outputNode = THREE_TSL.vec4(1, 1, 1, 1); }
  else {
    if (orig.colorNode) m.colorNode = orig.colorNode;
    else { if (orig.color) m.color.copy(orig.color); if (orig.map) m.map = orig.map; m.vertexColors = !!orig.vertexColors; }
    if (pass === "albedo") {
      m.outputNode = THREE_TSL.vec4(THREE_TSL.max(THREE_TSL.diffuseColor.rgb, THREE_TSL.vec3(0)), THREE_TSL.float(1));
    }
  }
  return m;
}
