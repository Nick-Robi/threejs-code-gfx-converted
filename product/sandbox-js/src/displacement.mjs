import { THREE, THREE_TSL, THREE_WEBGPU } from "./vendor_refs.mjs";
import { realPerformanceNow } from "./clock.mjs";
import { createWebGpuBakeHandle } from "./bake_webgpu.mjs";
import { applyDisplacedPositions } from "./crease_normals.mjs";

const VERTEX_SHADER_DISP_RE = /(?:\bposition(?:\.[xyz]+)?\s*[+\-*/]=|\bposition(?:\.[xyz]+)?\s*[+\-]\s*[^,;)]+|\btransformed\s*[+\-*/]=|\b(?:sin|cos|tan|noise|fbm|snoise|cnoise|texture2D|texture|texelFetch)\s*\()/;
const CAPTURE_POINT_SNIPPET = `float t2aPx = mod(aVertexIndex, uCaptureGrid.x);
float t2aPy = floor(aVertexIndex / uCaptureGrid.x);
gl_Position = vec4(((t2aPx + 0.5) / uCaptureGrid.x) * 2.0 - 1.0, ((t2aPy + 0.5) / uCaptureGrid.y) * 2.0 - 1.0, 0.0, 1.0);
gl_PointSize = 1.0;`;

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
  if (mat.displacementMap && (mat.displacementScale ?? 1) !== 0) feats.push("displacementMap");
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

function readCpuDisplacementMap(geo, mat) {
  const img = mat.displacementMap?.image;
  if (!img || !img.width || !img.height) return null;
  let data = null, isFloat = false;
  if (img.data instanceof Float32Array) { data = img.data; isFloat = true; }
  else if (img.data instanceof Uint8Array || img.data instanceof Uint8ClampedArray) data = img.data;
  else if (typeof img.getContext === "function") data = img.getContext("2d")?.getImageData(0, 0, img.width, img.height).data ?? null;
  const pos = geo.getAttribute("position"), norm = geo.getAttribute("normal"), uv = geo.getAttribute("uv");
  if (!data || !pos || !norm || !uv) return null;
  const tex = mat.displacementMap; tex.updateMatrix();
  const uv2 = new THREE.Vector2(), scale = mat.displacementScale ?? 1, bias = mat.displacementBias ?? 0;
  const stride = Math.max(1, Math.round(data.length / (img.width * img.height))), inv = isFloat ? 1 : 1 / 255;
  const out = new Float32Array(pos.count * 3);
  const wrap = (v, mode) => mode === THREE.RepeatWrapping ? ((v % 1) + 1) % 1 : mode === THREE.MirroredRepeatWrapping ? (((v % 2) + 2) % 2 > 1 ? 2 - (((v % 2) + 2) % 2) : ((v % 2) + 2) % 2) : Math.min(1, Math.max(0, v));
  for (let i = 0; i < pos.count; i += 1) {
    uv2.set(uv.getX(i), uv.getY(i)).applyMatrix3(tex.matrix);
    const u = wrap(uv2.x, tex.wrapS) * (img.width - 1);
    const v = (tex.flipY ? 1 - wrap(uv2.y, tex.wrapT) : wrap(uv2.y, tex.wrapT)) * (img.height - 1);
    const x0 = Math.floor(u), y0 = Math.floor(v), x1 = Math.min(img.width - 1, x0 + 1), y1 = Math.min(img.height - 1, y0 + 1);
    const fx = u - x0, fy = v - y0;
    const s00 = (data[(y0 * img.width + x0) * stride] ?? 0) * inv, s10 = (data[(y0 * img.width + x1) * stride] ?? 0) * inv;
    const s01 = (data[(y1 * img.width + x0) * stride] ?? 0) * inv, s11 = (data[(y1 * img.width + x1) * stride] ?? 0) * inv;
    const h = ((s00 + (s10 - s00) * fx) + ((s01 + (s11 - s01) * fx) - (s00 + (s10 - s00) * fx)) * fy) * scale + bias;
    out[i * 3] = pos.getX(i) + norm.getX(i) * h; out[i * 3 + 1] = pos.getY(i) + norm.getY(i) * h; out[i * 3 + 2] = pos.getZ(i) + norm.getZ(i) * h;
  }
  return out;
}

function readWebGl2Displacement(renderer, geo, mat, creaseDeg, worldMat) {
  const t0 = realPerformanceNow(), pos = geo.getAttribute("position"), count = pos ? pos.count : 0;
  if (!pos || count === 0) return null;
  const w = Math.ceil(Math.sqrt(count)), h = Math.ceil(count / w);
  const rt = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType, format: THREE.RGBAFormat, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter, depthBuffer: false, stencilBuffer: false, samples: 0 });
  const pGeo = geo.clone(); pGeo.setIndex(null);
  pGeo.setAttribute("aVertexIndex", new THREE.BufferAttribute(Float32Array.from({ length: count }, (_, i) => i), 1));
  const gridUniform = { value: new THREE.Vector2(w, h) };
  let capMat;
  if (mat instanceof THREE.ShaderMaterial) {
    const mainIdx = mat.vertexShader.search(/\bvoid\s+main\s*\(/);
    const head = mainIdx >= 0 ? mat.vertexShader.slice(0, mainIdx) : "";
    const body = (mainIdx >= 0 ? mat.vertexShader.slice(mainIdx) : mat.vertexShader)
      .replace(/\b(?:projectionMatrix|viewMatrix|modelViewMatrix|modelMatrix)\b/g, "mat4(1.0)")
      .replace(/gl_Position\s*=\s*([^;]+);/, `vec4 t2aCaptured = ($1);\nvCapturedPos = t2aCaptured.xyz / max(abs(t2aCaptured.w), 1e-6);\n${CAPTURE_POINT_SNIPPET}`);
    capMat = new THREE.ShaderMaterial({
      uniforms: Object.assign({}, THREE.UniformsUtils.clone(mat.uniforms), { uCaptureGrid: gridUniform }),
      defines: Object.assign({}, mat.defines),
      vertexShader: `attribute float aVertexIndex;\nuniform vec2 uCaptureGrid;\nvarying vec3 vCapturedPos;\n${head}${body}`,
      fragmentShader: `varying vec3 vCapturedPos;\nvoid main() { gl_FragColor = vec4(vCapturedPos, 1.0); }`,
      depthTest: false, depthWrite: false, blending: THREE.NoBlending, toneMapped: false,
    });
  } else {
    capMat = mat.clone();
    const origObc = mat.onBeforeCompile;
    capMat.depthTest = false; capMat.depthWrite = false; capMat.blending = THREE.NoBlending; capMat.toneMapped = false;
    capMat.onBeforeCompile = (shader, r) => {
      origObc.call(capMat, shader, r); shader.uniforms.uCaptureGrid = gridUniform;
      shader.vertexShader = shader.vertexShader.replace("#include <common>", "#include <common>\nattribute float aVertexIndex;\nuniform vec2 uCaptureGrid;\nvarying vec3 vCapturedPos;");
      const inject = `vCapturedPos = transformed;\n${CAPTURE_POINT_SNIPPET}`;
      if (shader.vertexShader.includes("#include <fog_vertex>")) shader.vertexShader = shader.vertexShader.replace("#include <fog_vertex>", `#include <fog_vertex>\n${inject}`);
      else { const last = shader.vertexShader.lastIndexOf("}"); if (last >= 0) shader.vertexShader = `${shader.vertexShader.slice(0, last)}\n${inject}\n}`; }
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
  pGeo.setAttribute("aVertexIndex", new THREE_WEBGPU.BufferAttribute(Float32Array.from({ length: count }, (_, i) => i), 1));
  const pMat = new THREE_WEBGPU.PointsNodeMaterial();
  const vi = THREE_TSL.attribute("aVertexIndex", "float"), wf = THREE_TSL.float(w), hf = THREE_TSL.float(h);
  const ndcX = THREE_TSL.mod(vi, wf).add(0.5).div(wf).mul(2).sub(1);
  const rowFrac = THREE_TSL.floor(vi.div(wf)).add(0.5).div(hf).mul(2);
  const ndcY = isWebGpuBackend ? THREE_TSL.float(1).sub(rowFrac) : rowFrac.sub(THREE_TSL.float(1));
  const posVar = THREE_TSL.varying(THREE_TSL.vec3(mat.positionNode), "vT2aDispPos");
  pMat.vertexNode = THREE_TSL.vec4(ndcX, ndcY, THREE_TSL.float(0), THREE_TSL.float(1));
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
    for (let i = 0; i < count; i += 1) { nextPos[i * 3] = pxOut[i * 4]; nextPos[i * 3 + 1] = pxOut[i * 4 + 1]; nextPos[i * 3 + 2] = pxOut[i * 4 + 2]; }
    return Object.assign(applyDisplacedPositions(geo, nextPos, creaseDeg, 1e-6, materialMutatesVertexNormals(mat)), { method: "webgpu-storage-buffer", readbackMs: realPerformanceNow() - t0 });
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
  if (wgParts.length > 0) {
    const c = document.createElement("canvas"); c.width = 64; c.height = 64;
    const handle = await createWebGpuBakeHandle(c, 64, 64); handle.renderer.__t2aCaptureRenderer = true;
    try {
      for (const p of wgParts) {
        feats.add("positionNode");
        const res = await readWebGpuPositionNode(handle.renderer, p.geometry, p.material, creaseDeg, p.worldMatrix, handle.isWebGpuBackend);
        if (res) {
          p.geometry = res.geometry; p.displacedVertexCount = res.displacedVertexCount; method = res.method;
          if (res.displacedVertexCount > 0) meshCount += 1;
          vertCount += res.displacedVertexCount; maxDisp = Math.max(maxDisp, res.maxDisplacementMeters); totalMs += res.readbackMs;
        }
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
      if (nextPos) res = Object.assign(applyDisplacedPositions(p.geometry, nextPos, creaseDeg, 1e-6, true), { method: "webgl2-vertex-id-rt", readbackMs: realPerformanceNow() - t0 });
    } else if (glRenderer) res = readWebGl2Displacement(glRenderer, p.geometry, p.material, creaseDeg, p.worldMatrix);
    if (res) {
      p.geometry = res.geometry; p.displacedVertexCount = res.displacedVertexCount;
      if (method === "none") method = res.method;
      if (res.displacedVertexCount > 0) meshCount += 1;
      vertCount += res.displacedVertexCount; maxDisp = Math.max(maxDisp, res.maxDisplacementMeters); totalMs += res.readbackMs;
    }
  }
  return { method, displacedMeshCount: meshCount, displacedVertexCount: vertCount, maxDisplacementMeters: maxDisp, readbackMs: totalMs, sourceFeatures: Array.from(feats) };
}
