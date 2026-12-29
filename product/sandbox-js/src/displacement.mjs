import { THREE, THREE_TSL, THREE_WEBGPU } from "./vendor_refs.mjs";
import { realPerformanceNow } from "./clock.mjs";
import { appendToShaderMain } from "./bake_webgl2_shaders.mjs";
import { createWebGpuBakeHandle } from "./bake_webgpu.mjs";
import { applyDisplacedPositions } from "./crease_normals.mjs";

const VERTEX_SHADER_DISP_RE = /(?:\bposition(?:\.[xyz]+)?\s*[+\-*/]=|\bposition(?:\.[xyz]+)?\s*[+\-]\s*[^,;)]+|\btransformed\s*[+\-*/]=|\b(?:sin|cos|tan|noise|fbm|snoise|cnoise|texture2D|texture|texelFetch)\s*\()/;
const CAPTURE_POINT_SNIPPET = `gl_Position = vec4(aCaptureNdc, 0.0, 1.0);
gl_PointSize = 1.0;`;

function buildCaptureNdcAttribute(count, w, h, flipY) {
  const arr = new Float32Array(count * 2);
  for (let i = 0; i < count; i += 1) {
    const col = i % w, row = Math.floor(i / w);
    arr[i * 2] = ((col + 0.5) / w) * 2 - 1;
    const rowFrac = ((row + 0.5) / h) * 2;
    arr[i * 2 + 1] = flipY ? 1 - rowFrac : rowFrac - 1;
  }
  return arr;
}

function stripComments(src) {
  return src.replace(/\/\*[\s\S]*?\*\//g, " ").replace(/\/\/[^\n]*/g, " ");
}

export function materialMutatesVertexNormals(mat) {
  if (!mat) return false;
  if (mat.normalNode) return true;
  if (mat.onBeforeCompile !== THREE.Material.prototype.onBeforeCompile) {
    if (/\b(?:objectNormal|transformedNormal)\s*[+\-*/]?=/.test(stripComments(mat.onBeforeCompile.toString()))) return true;
  }
  return false;
}

function detectDisplacementFeatures(mat) {
  const feats = [];
  if (mat.positionNode) feats.push("positionNode");
  if (mat.displacementMap && ((mat.displacementScale ?? 1) !== 0 || (mat.displacementBias ?? 0) !== 0)) feats.push("displacementMap");
  if (mat.onBeforeCompile !== THREE.Material.prototype.onBeforeCompile) {
    const s = mat.onBeforeCompile.toString();
    if (s.includes("csm_Position")) feats.push("csm_Position");
    else if (s.includes("transformed") || s.includes("begin_vertex") || s.includes("project_vertex")) feats.push("onBeforeCompile");
  }
  if (mat.isShaderMaterial || mat.isRawShaderMaterial) {
    if (VERTEX_SHADER_DISP_RE.test(stripComments(mat.vertexShader ?? ""))) feats.push("shaderMaterialVertex");
  }
  return feats;
}

function texelIndex(i, size, mode) {
  if (mode === THREE.RepeatWrapping) return ((i % size) + size) % size;
  if (mode === THREE.MirroredRepeatWrapping) {
    const period = size * 2;
    const n = ((i % period) + period) % period;
    return n < size ? n : period - 1 - n;
  }
  return Math.min(size - 1, Math.max(0, i));
}

function displacementSampler(tex) {
  const img = tex.image;
  if (!img?.width || !img.height) return null;
  const { width, height } = img;
  let data = img.data;
  if (!data && typeof img.getContext === "function") {
    try { data = img.getContext("2d")?.getImageData(0, 0, width, height).data; }
    catch { return null; }
  }
  const float = data instanceof Float32Array;
  if (!float && !(data instanceof Uint8Array || data instanceof Uint8ClampedArray)) return null;
  const stride = data.length / (width * height);
  if (!Number.isInteger(stride) || stride < 1 || stride > 4) return null;
  if (tex.matrixAutoUpdate) tex.updateMatrix();
  const sample = (x, y) => {
    const col = texelIndex(x, width, tex.wrapS), row = texelIndex(y, height, tex.wrapT);
    const red = data[((tex.flipY ? height - 1 - row : row) * width + col) * stride];
    return float ? red : red / 255;
  };
  const uv = new THREE.Vector2();
  return (u, v) => {
    uv.set(u, v).applyMatrix3(tex.matrix);
    const x = uv.x * width, y = uv.y * height;
    if (tex.magFilter === THREE.NearestFilter) return sample(Math.floor(x), Math.floor(y));
    const x0 = Math.floor(x - 0.5), y0 = Math.floor(y - 0.5);
    const fx = x - 0.5 - x0, fy = y - 0.5 - y0;
    const row = j => sample(x0, j) * (1 - fx) + sample(x0 + 1, j) * fx;
    return row(y0) * (1 - fy) + row(y0 + 1) * fy;
  };
}

function readCpuDisplacementMap(geo, mat) {
  const tex = mat.displacementMap, scale = mat.displacementScale ?? 1, bias = mat.displacementBias ?? 0;
  const pos = geo.getAttribute("position"), norm = geo.getAttribute("normal");
  const uv = geo.getAttribute(tex.channel ? "uv" + tex.channel : "uv");
  const sample = scale !== 0 ? displacementSampler(tex) : null;
  if (!pos || !norm || (scale !== 0 && (!uv || !sample))) return null;
  const out = new Float32Array(pos.count * 3), normal = new THREE.Vector3();
  for (let i = 0; i < pos.count; i += 1) {
    const h = sample ? sample(uv.getX(i), uv.getY(i)) * scale + bias : bias;
    normal.fromBufferAttribute(norm, i).normalize().multiplyScalar(h);
    out[i * 3] = pos.getX(i) + normal.x;
    out[i * 3 + 1] = pos.getY(i) + normal.y;
    out[i * 3 + 2] = pos.getZ(i) + normal.z;
  }
  return out;
}

function readWebGl2Displacement(renderer, geo, mat, creaseDeg, worldMat) {
  const t0 = realPerformanceNow(), pos = geo.getAttribute("position"), count = pos ? pos.count : 0;
  if (!pos || count === 0) return null;
  const w = Math.ceil(Math.sqrt(count)), h = Math.ceil(count / w);
  const rt = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType, format: THREE.RGBAFormat, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter, depthBuffer: false, stencilBuffer: false, samples: 0 });
  const pGeo = geo.clone(); pGeo.setIndex(null);
  pGeo.setAttribute("aCaptureNdc", new THREE.BufferAttribute(buildCaptureNdcAttribute(count, w, h, false), 2));
  let capMat;
  if (mat instanceof THREE.ShaderMaterial) {
    const mainIdx = mat.vertexShader.search(/\bvoid\s+main\s*\(/);
    const head = mainIdx >= 0 ? mat.vertexShader.slice(0, mainIdx) : "";
    const body = (mainIdx >= 0 ? mat.vertexShader.slice(mainIdx) : mat.vertexShader)
      .replace(/\b(?:projectionMatrix|viewMatrix|modelViewMatrix|modelMatrix)\b/g, "mat4(1.0)")
      .replace(/gl_Position\s*=\s*([^;]+);/, `vec4 t2aCaptured = ($1);\nvCapturedPos = t2aCaptured.xyz / max(abs(t2aCaptured.w), 1e-6);\n${CAPTURE_POINT_SNIPPET}`);
    capMat = new THREE.ShaderMaterial({
      uniforms: THREE.UniformsUtils.clone(mat.uniforms),
      defines: Object.assign({}, mat.defines),
      vertexShader: `attribute vec2 aCaptureNdc;\nvarying vec3 vCapturedPos;\n${head}${body}`,
      fragmentShader: `varying vec3 vCapturedPos;\nvoid main() { gl_FragColor = vec4(vCapturedPos, 1.0); }`,
      depthTest: false, depthWrite: false, blending: THREE.NoBlending, toneMapped: false,
    });
  } else {
    capMat = mat.clone();
    const origObc = mat.onBeforeCompile;
    capMat.depthTest = false; capMat.depthWrite = false; capMat.blending = THREE.NoBlending; capMat.toneMapped = false;
    capMat.onBeforeCompile = (shader, r) => {
      origObc.call(capMat, shader, r);
      shader.vertexShader = shader.vertexShader.replace("#include <common>", "#include <common>\nattribute vec2 aCaptureNdc;\nvarying vec3 vCapturedPos;");
      const inject = `vCapturedPos = transformed;\n${CAPTURE_POINT_SNIPPET}`;
      if (shader.vertexShader.includes("#include <fog_vertex>")) shader.vertexShader = shader.vertexShader.replace("#include <fog_vertex>", `#include <fog_vertex>\n${inject}`);
      else shader.vertexShader = appendToShaderMain(shader.vertexShader, inject);
      shader.fragmentShader = `varying vec3 vCapturedPos;\nvoid main() { gl_FragColor = vec4(vCapturedPos, 1.0); }`;
    };
    capMat.customProgramCacheKey = () => `t2a-disp-capture-${mat.uuid}`; capMat.needsUpdate = true;
  }

  const pts = new THREE.Points(pGeo, capMat); pts.frustumCulled = false; pts.matrixAutoUpdate = false;
  if (worldMat && !(mat instanceof THREE.ShaderMaterial)) pts.matrixWorld.copy(worldMat); else pts.matrixWorld.identity();
  const sc = new THREE.Scene(); sc.matrixWorldAutoUpdate = false; sc.add(pts);
  const cam = new THREE.OrthographicCamera(-1, 1, 1, -1, -1, 1);
  cam.matrixAutoUpdate = false; cam.matrixWorld.identity(); cam.matrixWorldInverse.identity(); cam.projectionMatrix.identity();
  const prevRt = renderer.getRenderTarget(), prevTm = renderer.toneMapping, prevSc = renderer.getScissorTest();
  const prevCol = new THREE.Color(); renderer.getClearColor(prevCol); const prevAlpha = renderer.getClearAlpha();
  const pixels = new Float32Array(w * h * 4);
  try {
    renderer.toneMapping = THREE.NoToneMapping; renderer.setScissorTest(false); renderer.setRenderTarget(rt);
    renderer.setClearColor(0, 0); renderer.clear(true, false, false); renderer.render(sc, cam);
    renderer.readRenderTargetPixels(rt, 0, 0, w, h, pixels);
  } finally {
    renderer.setRenderTarget(prevRt); renderer.toneMapping = prevTm; renderer.setScissorTest(prevSc);
    renderer.setClearColor(prevCol, prevAlpha); rt.dispose(); pGeo.dispose(); capMat.dispose();
  }
  const nextPos = new Float32Array(count * 3);
  for (let i = 0; i < count; i += 1) {
    const ok = (pixels[i * 4 + 3] ?? 0) > 0.5;
    nextPos[i * 3] = ok ? pixels[i * 4] : pos.getX(i); nextPos[i * 3 + 1] = ok ? pixels[i * 4 + 1] : pos.getY(i); nextPos[i * 3 + 2] = ok ? pixels[i * 4 + 2] : pos.getZ(i);
  }
  return Object.assign(applyDisplacedPositions(geo, nextPos, creaseDeg, 1e-6, materialMutatesVertexNormals(mat)), { method: "webgl2-vertex-id-rt", readbackMs: realPerformanceNow() - t0 });
}

async function readWebGpuPositionNode(renderer, geo, mat, creaseDeg, worldMat, isWebGpuBackend) {
  const t0 = realPerformanceNow(), pos = geo.getAttribute("position"), count = pos ? pos.count : 0;
  if (!pos || count === 0 || !mat?.positionNode) return null;
  const w = Math.ceil(Math.sqrt(count)), h = Math.ceil(count / w);
  const pGeo = geo.clone(); pGeo.setIndex(null);
  // WHY(platform): Chromium WebGPU Dawn f32 reciprocal `vi * (1.0 / w)` rounds `k * w` below `k`, clipping column-0 vertices offscreen.
  pGeo.setAttribute("aCaptureNdc", new THREE_WEBGPU.BufferAttribute(buildCaptureNdcAttribute(count, w, h, isWebGpuBackend), 2));
  const pMat = new THREE_WEBGPU.PointsNodeMaterial();
  const ndc = THREE_TSL.attribute("aCaptureNdc", "vec2");
  const posVar = THREE_TSL.varying(THREE_TSL.vec3(mat.positionNode), "vT2aDispPos");
  pMat.vertexNode = THREE_TSL.vec4(ndc.x, ndc.y, THREE_TSL.float(0), THREE_TSL.float(1));
  pMat.fragmentNode = THREE_TSL.vec4(posVar, THREE_TSL.float(1));
  pMat.toneMapped = false; pMat.depthTest = false; pMat.depthWrite = false; pMat.transparent = false; pMat.blending = THREE_WEBGPU.NoBlending;
  const rt = new THREE_WEBGPU.RenderTarget(w, h, { type: THREE_WEBGPU.FloatType, format: THREE_WEBGPU.RGBAFormat, minFilter: THREE_WEBGPU.NearestFilter, magFilter: THREE_WEBGPU.NearestFilter, depthBuffer: false, stencilBuffer: false, samples: 0 });
  const sc = new THREE_WEBGPU.Scene(), pts = new THREE_WEBGPU.Points(pGeo, pMat);
  pts.frustumCulled = false;
  if (worldMat) { pts.matrixAutoUpdate = false; pts.matrix.copy(worldMat); pts.matrixWorld.copy(worldMat); }
  sc.matrixWorldAutoUpdate = false; sc.add(pts);
  const cam = new THREE_WEBGPU.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  const prevRt = renderer.getRenderTarget(), prevTm = renderer.toneMapping;
  const prevCol = new THREE_WEBGPU.Color(); renderer.getClearColor(prevCol); const prevAlpha = renderer.getClearAlpha();
  try {
    renderer.toneMapping = THREE_WEBGPU.NoToneMapping; renderer.setRenderTarget(rt); renderer.setClearColor(0, 0);
    await renderer.renderAsync(sc, cam);
    const pxOut = await renderer.readRenderTargetPixelsAsync(rt, 0, 0, w, h);
    const nextPos = new Float32Array(count * 3);
    for (let i = 0; i < count; i += 1) {
      const ok = (pxOut[i * 4 + 3] ?? 0) > 0.5;
      nextPos[i * 3] = ok ? pxOut[i * 4] : pos.getX(i);
      nextPos[i * 3 + 1] = ok ? pxOut[i * 4 + 1] : pos.getY(i);
      nextPos[i * 3 + 2] = ok ? pxOut[i * 4 + 2] : pos.getZ(i);
    }
    return Object.assign(applyDisplacedPositions(geo, nextPos, creaseDeg, 1e-6, materialMutatesVertexNormals(mat)), { method: isWebGpuBackend ? "webgpu-render-target" : "webgl2-vertex-id-rt", readbackMs: realPerformanceNow() - t0 });
  } finally {
    renderer.setRenderTarget(prevRt); renderer.toneMapping = prevTm; renderer.setClearColor(prevCol, prevAlpha);
    rt.dispose(); pMat.dispose(); pGeo.dispose();
  }
}

export async function runDisplacementReadback(harness, parts, creaseDeg) {
  const wgParts = [], glParts = [];
  for (const p of parts) {
    if (p.material?.isNodeMaterial && p.material?.positionNode) wgParts.push(p);
    else glParts.push(p);
  }
  let method = "none", meshCount = 0, vertCount = 0, maxDisp = 0, totalMs = 0;
  const feats = new Set();
  function record(part, result) {
    part.geometry = result.geometry;
    part.displacedVertexCount = result.displacedVertexCount;
    if (method === "none") method = result.method;
    else if (method !== result.method) method = "mixed";
    if (result.displacedVertexCount > 0) meshCount += 1;
    vertCount += result.displacedVertexCount;
    maxDisp = Math.max(maxDisp, result.maxDisplacementMeters);
    totalMs += result.readbackMs;
  }
  if (wgParts.length > 0) {
    const c = document.createElement("canvas"); c.width = 64; c.height = 64;
    const handle = await createWebGpuBakeHandle(c, 64, 64); handle.renderer.__t2aCaptureRenderer = true;
    try {
      for (const p of wgParts) {
        feats.add("positionNode");
        const res = await readWebGpuPositionNode(handle.renderer, p.geometry, p.material, creaseDeg, p.worldMatrix, handle.isWebGpuBackend);
        if (res) record(p, res);
      }
    } finally { handle.renderer.dispose(); }
  }
  const glRenderer = !harness.isWebGpu && harness.renderer && typeof harness.renderer.readRenderTargetPixels === "function" ? harness.renderer : null;
  for (const p of glParts) {
    const f = detectDisplacementFeatures(p.material); if (f.length === 0) continue;
    for (const item of f) feats.add(item);
    let res = null;
    if (f.length === 1 && f[0] === "displacementMap") {
      const t0 = realPerformanceNow(), nextPos = readCpuDisplacementMap(p.geometry, p.material);
      if (nextPos) res = Object.assign(applyDisplacedPositions(p.geometry, nextPos, creaseDeg, 1e-6, true), { method: "cpu-displacement-map", readbackMs: realPerformanceNow() - t0 });
    }
    if (!res && glRenderer) res = readWebGl2Displacement(glRenderer, p.geometry, p.material, creaseDeg, p.worldMatrix);
    if (!res && f.includes("displacementMap")) throw new Error("Displacement map requires readable pixels and UVs or a WebGL2 renderer.");
    if (res) record(p, res);
  }
  return { method, displacedMeshCount: meshCount, displacedVertexCount: vertCount, maxDisplacementMeters: maxDisp, readbackMs: totalMs, sourceFeatures: Array.from(feats) };
}
