import { THREE } from "./vendor_refs.mjs";
import { fromBase64, realFetch, toBase64 } from "./clock.mjs";
import { downsampleNormal, downsampleRgba } from "./jfa_ao.mjs";
import { gatherCustomAttributes, interleaveFloatAttributes } from "./source_attributes.mjs";

export function rewriteBareVendorImports(code) {
  const map = typeof globalThis.__T2A_VENDOR_GET_BLOB_MAP__ === "function" ? globalThis.__T2A_VENDOR_GET_BLOB_MAP__() : {};
  const rep = (m, pre, q, spec) => (map[spec] ? pre + q + map[spec] + q : m);
  let out = code.replace(/((?:^|[;\n])\s*(?:import|export)\b[^"'`]*?\bfrom\s*)(["'])([^"']+)\2/g, rep);
  out = out.replace(/((?:^|[;\n])\s*import\s*)(["'])([^"']+)\2/g, rep);
  return out.replace(/(\bimport\s*\(\s*)(["'])([^"']+)\2(\s*\))/g, (m, pre, q, spec, post) => (map[spec] ? pre + q + map[spec] + q + post : m));
}

export function resolveFactoryExport(mod) {
  const names = ["default", "createScene", "buildScene", "createAsset", "buildAsset", "createModel", "makeScene", "initScene", "scene"];
  for (const k of names) if (mod && mod[k] !== undefined) return mod[k];
  return undefined;
}

export function createAutoFrameCamera(scene, w, h) {
  scene.updateMatrixWorld(true);
  const box = new THREE.Box3().setFromObject(scene);
  const center = new THREE.Vector3(), size = new THREE.Vector3(1, 1, 1);
  if (!box.isEmpty()) { box.getCenter(center); box.getSize(size); }
  const r = Math.max(0.25, size.length() * 0.5);
  const cam = new THREE.PerspectiveCamera(42, w / h, Math.max(0.01, r * 0.02), Math.max(100, r * 25));
  cam.position.set(center.x + r * 2.1, center.y + r * 1.35, center.z + r * 2.3);
  cam.lookAt(center);
  cam.updateProjectionMatrix();
  cam.updateMatrixWorld(true);
  return cam;
}

export function probeCurrentGpuSummary(harness, isWebGpu) {
  let gl = null, owned = false;
  if (harness?.renderer && !harness.renderer.isWebGPURenderer && typeof harness.renderer.getContext === "function") {
    gl = harness.renderer.getContext();
  }
  if (!gl) { gl = document.createElement("canvas").getContext("webgl2"); owned = !!gl; }
  const dbg = gl?.getExtension("WEBGL_debug_renderer_info");
  const str = gl ? String(dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) ?? "unknown" : gl.getParameter(gl.RENDERER) ?? "unknown") : "unavailable";
  const maxTex = gl ? Number(gl.getParameter(gl.MAX_TEXTURE_SIZE) ?? 0) : 0;
  const maxBuf = gl ? Number(gl.getParameter(gl.MAX_DRAW_BUFFERS) ?? 0) : 0;
  const hasF = gl ? !!gl.getExtension("EXT_color_buffer_float") : false;
  if (owned && gl) gl.getExtension("WEBGL_lose_context")?.loseContext();
  const isSw = /swiftshader|llvmpipe|warp|software/i.test(str);
  return {
    backend: isWebGpu ? "webgpu" : str !== "unavailable" ? "webgl2" : "unavailable",
    vendor: isWebGpu ? "webgpu" : "webgl2",
    architecture: /swiftshader/i.test(str) ? "swiftshader" : "native",
    device: str, description: str, rendererString: str, isSoftwareFallback: isSw,
    maxTextureDimension2D: maxTex, maxColorAttachments: maxBuf,
    webgpuAvailable: !!isWebGpu, webgpuFallbackAdapter: !!(isWebGpu && /swiftshader/i.test(str)),
    webgl2Available: str !== "unavailable", webgl2UnmaskedRenderer: str,
    webgl2MaxTextureSize: maxTex, webgl2MaxDrawBuffers: maxBuf, webgl2ColorBufferFloat: hasF,
  };
}

export async function probeHostGpu() {
  let wgAvail = false, wgFallback = false, vendor = "unknown", arch = "unknown", dev = "unknown", desc = "";
  let wgMaxTex = 0, wgMaxAtt = 0;
  if (navigator.gpu) {
    let adapter = null;
    try { adapter = await navigator.gpu.requestAdapter(); } catch { adapter = null; }
    if (!adapter) { try { adapter = await navigator.gpu.requestAdapter({ forceFallbackAdapter: true }); } catch { adapter = null; } }
    if (adapter) {
      vendor = adapter.info?.vendor || "unknown"; arch = adapter.info?.architecture || "unknown";
      dev = adapter.info?.device || "unknown"; desc = adapter.info?.description || "";
      wgFallback = !!adapter.info?.isFallbackAdapter;
      wgMaxTex = adapter.limits?.maxTextureDimension2D ?? 0; wgMaxAtt = adapter.limits?.maxColorAttachments ?? 0;
      try { const d = await adapter.requestDevice(); wgAvail = !!d; d.destroy(); } catch { wgAvail = false; }
    }
  }
  const c = document.createElement("canvas"); c.width = 64; c.height = 64;
  const gl = c.getContext("webgl2");
  let glAvail = false, glStr = "unavailable", glMaxTex = 0, glMaxBuf = 0, glFloat = false;
  if (gl) {
    glAvail = true;
    const dbg = gl.getExtension("WEBGL_debug_renderer_info");
    glStr = String(dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) ?? "unknown" : gl.getParameter(gl.RENDERER) ?? "unknown");
    glMaxTex = Number(gl.getParameter(gl.MAX_TEXTURE_SIZE) ?? 0);
    glMaxBuf = Number(gl.getParameter(gl.MAX_DRAW_BUFFERS) ?? 0);
    glFloat = !!gl.getExtension("EXT_color_buffer_float");
    gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
  return {
    backend: wgAvail ? "webgpu" : glAvail ? "webgl2" : "unavailable",
    vendor, architecture: arch, device: dev, description: desc || glStr, rendererString: glStr,
    isSoftwareFallback: wgFallback || /swiftshader|llvmpipe|warp|basic render|software/i.test(glStr),
    maxTextureDimension2D: Math.max(wgMaxTex, glMaxTex), maxColorAttachments: Math.max(wgMaxAtt, glMaxBuf),
    webgpuAvailable: wgAvail, webgpuFallbackAdapter: wgFallback,
    webgl2Available: glAvail, webgl2UnmaskedRenderer: glStr,
    webgl2MaxTextureSize: glMaxTex, webgl2MaxDrawBuffers: glMaxBuf, webgl2ColorBufferFloat: glFloat,
  };
}

export function buildAssetIdSet(harness, overrideIds) {
  const list = Array.isArray(overrideIds) && overrideIds.length > 0 ? overrideIds : harness.assetNodeIds;
  if (!Array.isArray(list) || list.length === 0) return undefined;
  const set = new Set();
  for (const id of list) {
    const obj = harness.nodeMap?.get(id);
    if (obj?.uuid) set.add(obj.uuid);
    set.add(id);
  }
  return set;
}

export function invertPivotMatrix(pivot) {
  const m = new THREE.Matrix4();
  if (!pivot) return m;
  const s = pivot.unitScale || 1;
  const [tx, ty, tz] = pivot.translationOffset || [0, 0, 0];
  return m.multiplyMatrices(new THREE.Matrix4().makeScale(1 / s, 1 / s, 1 / s), new THREE.Matrix4().makeTranslation(-tx, -ty, -tz));
}

function transformVec3List(arr, mat3, normalizeOut) {
  const e = mat3.elements;
  const out = new Float32Array(arr.length);
  for (let i = 0; i < arr.length; i += 3) {
    const x = arr[i], y = arr[i + 1], z = arr[i + 2];
    let rx = e[0] * x + e[3] * y + e[6] * z;
    let ry = e[1] * x + e[4] * y + e[7] * z;
    let rz = e[2] * x + e[5] * y + e[8] * z;
    if (normalizeOut) {
      const l = Math.hypot(rx, ry, rz);
      if (l > 1e-12) { rx /= l; ry /= l; rz /= l; } else { rx = x; ry = y; rz = z; }
    }
    out[i] = rx; out[i + 1] = ry; out[i + 2] = rz;
  }
  return out;
}

function transformTangents(arr, mat3) {
  const e = mat3.elements;
  const out = new Float32Array(arr.length);
  for (let i = 0; i < arr.length; i += 4) {
    const x = arr[i], y = arr[i + 1], z = arr[i + 2];
    let rx = e[0] * x + e[3] * y + e[6] * z;
    let ry = e[1] * x + e[4] * y + e[7] * z;
    let rz = e[2] * x + e[5] * y + e[8] * z;
    const l = Math.hypot(rx, ry, rz);
    if (l > 1e-12) { rx /= l; ry /= l; rz /= l; } else { rx = x; ry = y; rz = z; }
    out[i] = rx; out[i + 1] = ry; out[i + 2] = rz; out[i + 3] = arr[i + 3];
  }
  return out;
}

export function buildBakeSubmesh(ns, sub, mat, origWorldMat, invPivotMat, customAttributes) {
  const geo = new ns.BufferGeometry();
  const bakeUvs = new Float32Array(fromBase64(sub.bakeUvsB64).buffer);
  const vCount = bakeUvs.length / 2;
  const localPos = sub.bakeLocalPositionsB64 ? new Float32Array(fromBase64(sub.bakeLocalPositionsB64).buffer) : null;
  const useLocal = !!(localPos && localPos.length === vCount * 3 && origWorldMat && Math.abs(origWorldMat.determinant()) > 1e-10);
  if (useLocal) {
    geo.setAttribute("position", new ns.BufferAttribute(localPos, 3));
    const localNorm = sub.bakeLocalNormalsB64 ? new Float32Array(fromBase64(sub.bakeLocalNormalsB64).buffer) : null;
    if (localNorm && localNorm.length === vCount * 3) geo.setAttribute("normal", new ns.BufferAttribute(localNorm, 3));
    else {
      const wn = new Float32Array(fromBase64(sub.normalsB64).buffer);
      const m3 = new THREE.Matrix3().setFromMatrix4(origWorldMat).transpose();
      geo.setAttribute("normal", new ns.BufferAttribute(transformVec3List(wn, m3, true), 3));
    }
    if (sub.tangentsB64) {
      const wt = new Float32Array(fromBase64(sub.tangentsB64).buffer);
      const inv3 = new THREE.Matrix3().setFromMatrix4(origWorldMat.clone().invert());
      // WHY(compat): Keep baked MikkTSpace tangents on `aBakeTangent` so Three.js decodes source maps in source UV space.
      geo.setAttribute("aBakeTangent", new ns.BufferAttribute(transformTangents(wt, inv3), 4));
    }
  } else {
    geo.setAttribute("position", new ns.BufferAttribute(new Float32Array(fromBase64(sub.positionsB64).buffer), 3));
    geo.setAttribute("normal", new ns.BufferAttribute(new Float32Array(fromBase64(sub.normalsB64).buffer), 3));
    if (sub.tangentsB64) geo.setAttribute("aBakeTangent", new ns.BufferAttribute(new Float32Array(fromBase64(sub.tangentsB64).buffer), 4));
  }
  if (!geo.getAttribute("aBakeTangent")) {
    const emptyT = new Float32Array(vCount * 4);
    for (let i = 0; i < vCount; i += 1) emptyT[i * 4 + 3] = 1;
    geo.setAttribute("aBakeTangent", new ns.BufferAttribute(emptyT, 4));
  }
  geo.setAttribute("aBakeUv", new ns.BufferAttribute(bakeUvs, 2));
  if (sub.sourceUvsB64) geo.setAttribute("uv", new ns.BufferAttribute(new Float32Array(fromBase64(sub.sourceUvsB64).buffer), 2));
  if (sub.colorsB64) geo.setAttribute("color", new ns.BufferAttribute(new Float32Array(fromBase64(sub.colorsB64).buffer), 3));
  if (customAttributes) {
    if (!sub.sourceVerticesB64) throw new Error(`Bake mesh "${sub.name}" lost the source vertices its custom attributes need.`);
    gatherCustomAttributes(ns, geo, customAttributes, new Uint32Array(fromBase64(sub.sourceVerticesB64).buffer));
    if (mat.isNodeMaterial) interleaveFloatAttributes(ns, geo);
  }
  geo.setIndex(new ns.BufferAttribute(new Uint32Array(fromBase64(sub.indicesB64).buffer), 1));
  const mesh = new ns.Mesh(geo, mat);
  mesh.name = sub.name;
  mesh.matrixAutoUpdate = false;
  const worldMat = useLocal ? origWorldMat : invPivotMat;
  mesh.matrix.fromArray(worldMat.elements);
  mesh.matrixWorld.fromArray(worldMat.elements);
  return { geo, mesh };
}

export function resolveGroupBakeResolution(sessOptions, materialId) {
  const map = sessOptions?.perMaterialResolutions;
  if (map && typeof map === "object") {
    const raw = Number(map[materialId]);
    if (Number.isFinite(raw) && raw > 0) return Math.max(64, Math.round(raw));
  }
  const base = Number(sessOptions?.resolution ?? 1024);
  return Number.isFinite(base) && base > 0 ? Math.max(64, Math.round(base)) : 1024;
}

export async function uploadChannelBinary(baseUrl, idx, channelName, buf) {
  if (!realFetch) throw new Error("window.fetch unavailable for AOV binary upload.");
  const url = `${baseUrl.replace(/\/+$/, "")}/${idx}/${channelName}`;
  const totalBytes = buf.byteLength;
  const chunkSize = 128 * 1024 * 1024;
  for (let off = 0; off < totalBytes; off += chunkSize) {
    const len = Math.min(chunkSize, totalBytes - off);
    const slice = new Uint8Array(buf.buffer, buf.byteOffset + off, len);
    const headers = off > 0
      ? { "content-type": "application/octet-stream", "x-t2a-upload-append": "1" }
      : { "content-type": "application/octet-stream" };
    const res = await realFetch(url, { method: "POST", headers, body: slice });
    if (!res.ok) throw new Error(`AOV upload failed (${res.status}) for ${url}`);
  }
}

export async function finalizeBakeResult(res, { downsample, skipJfa, uploadBase, index }) {
  const streamed = !!res.streamedChannels;
  const preDs = !!res.preDownsampled;
  const doDs = !streamed && !preDs && downsample && res.ssaaFactor > 1;
  const baseColor = doDs ? downsampleRgba(res.baseColor, res.bakeWidth, res.bakeHeight, res.ssaaFactor) : res.baseColor;
  const normal = doDs ? downsampleNormal(res.normal, res.bakeWidth, res.bakeHeight, res.ssaaFactor) : res.normal;
  const orm = doDs ? downsampleRgba(res.orm, res.bakeWidth, res.bakeHeight, res.ssaaFactor) : res.orm;
  const emissive = doDs ? downsampleRgba(res.emissive, res.bakeWidth, res.bakeHeight, res.ssaaFactor) : res.emissive;
  const coverage = doDs ? downsampleRgba(res.coverage, res.bakeWidth, res.bakeHeight, res.ssaaFactor) : res.coverage;
  const extraBufs = {}, extraNames = Object.keys(res.extraChannels || {});
  if (!streamed) {
    for (const k of extraNames) {
      const raw = res.extraChannels[k];
      extraBufs[k] = doDs
        ? (k === "clearcoatNormal" ? downsampleNormal(raw, res.bakeWidth, res.bakeHeight, res.ssaaFactor) : downsampleRgba(raw, res.bakeWidth, res.bakeHeight, res.ssaaFactor))
        : raw;
    }
  }
  const meta = {
    materialId: res.materialId, materialName: res.materialName, sourceMaterialType: res.sourceMaterialType,
    rendererPath: res.rendererPath, width: res.width, height: res.height,
    bakeWidth: doDs ? res.width : res.bakeWidth, bakeHeight: doDs ? res.height : res.bakeHeight,
    ssaaFactor: res.ssaaFactor, originBottomLeft: res.originBottomLeft, usedMrt: res.usedMrt,
    jfaPasses: res.jfaPasses, jfaApplied: !skipJfa, downsampled: doDs || preDs, channelsUploaded: !!uploadBase,
    baseColorIsSrgb: !!res.baseColorIsSrgb, ...(extraNames.length > 0 ? { extraChannels: extraNames } : {}),
    alphaMode: res.alphaMode, alphaCutoff: res.alphaCutoff, doubleSided: res.doubleSided,
    usesVertexColors: res.usesVertexColors, usesSourceUvTransform: res.usesSourceUvTransform,
    usesWorldSpaceShading: !!res.usesWorldSpaceShading,
    baseColorFactor: res.baseColorFactor, metallicFactor: res.metallicFactor,
    roughnessFactor: res.roughnessFactor, emissiveFactor: res.emissiveFactor,
    ...(res.dispersion !== undefined ? { dispersion: res.dispersion } : {}),
    extensions: res.extensions, diagnostics: res.diagnostics,
    bakeDurationMs: res.bakeDurationMs, jfaDurationMs: res.jfaDurationMs, aoDurationMs: res.aoDurationMs,
  };
  if (uploadBase) {
    if (!streamed) {
      await uploadChannelBinary(uploadBase, index, "baseColor", baseColor);
      await uploadChannelBinary(uploadBase, index, "normal", normal);
      await uploadChannelBinary(uploadBase, index, "orm", orm);
      await uploadChannelBinary(uploadBase, index, "emissive", emissive);
      await uploadChannelBinary(uploadBase, index, "coverage", coverage);
      for (const k of extraNames) await uploadChannelBinary(uploadBase, index, k, extraBufs[k]);
    }
    return meta;
  }
  const extraB64 = {};
  for (const k of extraNames) extraB64[k] = toBase64(extraBufs[k]);
  return Object.assign(meta, {
    baseColorB64: toBase64(baseColor), normalB64: toBase64(normal), ormB64: toBase64(orm),
    emissiveB64: toBase64(emissive), coverageB64: toBase64(coverage),
    ...(extraNames.length > 0 ? { extraChannelsB64: extraB64 } : {}),
  });
}
