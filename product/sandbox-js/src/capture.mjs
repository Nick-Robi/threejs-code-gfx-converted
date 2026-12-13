import { GLTFLoader, RoomEnvironment, THREE, THREE_WEBGPU } from "./vendor_refs.mjs";
import { fromBase64, realSetTimeout } from "./clock.mjs";
import { createWebGpuBakeHandle } from "./bake_webgpu.mjs";
import { boostTexturesForBake } from "./material_meta.mjs";
import {
  VIEW_SPECS,
  buildViewCamera,
  collectRenderableMeshes,
  computeAssetBounds,
  createWebGlDiagnosticMaterial,
  createWebGpuDiagnosticMaterial,
  encodeFloatFrameToPng,
  readWebGlCanvasToPng,
} from "./capture_helpers.mjs";

export async function renderSceneViews(scene, renderer, isWebGpu, opts, isGlbCapture = false) {
  const w = opts.width || 512, h = opts.height || 512;
  const passes = opts.passes || ["lit", "alpha", "albedo", "normal"];
  const bgHex = typeof opts.backgroundHex === "number" ? opts.backgroundHex : 0x20242c;
  const harness = globalThis.__T2A_HARNESS__;
  const excluded = new Set(), savedVis = new Map();

  if (!isGlbCapture && harness && harness.nodeMap && harness.nodeMap.size > 0) {
    const exclIds = new Set(opts.excludeNodeIds || harness.excludedNodeIds || []);
    const inclIds = opts.includeNodeIds && opts.includeNodeIds.length > 0 ? new Set(opts.includeNodeIds) : null;
    const assetAncestors = new Set();
    const keepIds = inclIds || new Set(harness.assetNodeIds || []);
    for (const id of keepIds) {
      let cur = harness.nodeMap.get(id);
      while (cur) { assetAncestors.add(cur); cur = cur.parent; }
    }
    for (const [id, obj] of harness.nodeMap.entries()) {
      if (id === "root") continue;
      const isStudio = !!(obj.isLight || obj.isCamera || obj.isHelper || (obj.type && obj.type.endsWith("Helper")));
      const isRend = !!(obj.isMesh || obj.isInstancedMesh || obj.isBatchedMesh || obj.isLine || obj.isPoints || obj.isSprite);
      const shouldHide = inclIds ? (isRend || isStudio) && !inclIds.has(id) : exclIds.has(id);
      // WHY(invariant): Never hide an `assetAncestors` container ancestor of an asset override (e.g. TransformControls wrapping meshes).
      if (shouldHide && !assetAncestors.has(obj)) {
        excluded.add(obj); savedVis.set(obj, obj.visible); obj.visible = false;
      }
    }
  } else {
    scene.traverse((obj) => {
      if (obj.isLight || obj.isCamera || obj.isHelper || (obj.type && obj.type.endsWith("Helper"))) {
        excluded.add(obj); savedVis.set(obj, obj.visible); obj.visible = false;
      }
    });
  }

  scene.updateMatrixWorld(true);
  const meshes = collectRenderableMeshes(scene, excluded);
  const bounds = computeAssetBounds(meshes, opts.framingBounds);
  const sphere = new THREE.Sphere(); bounds.getBoundingSphere(sphere);
  const center = sphere.center.clone(), radius = Math.max(0.05, sphere.radius);

  const prevEnv = scene.environment, prevBg = scene.background, prevFog = scene.fog;
  scene.fog = null;
  const prevTm = renderer.toneMapping, prevExp = renderer.toneMappingExposure, prevCs = renderer.outputColorSpace;
  const prevClear = new THREE.Color(); renderer.getClearColor(prevClear);
  const prevAlpha = renderer.getClearAlpha();
  const prevSize = new THREE.Vector2(); renderer.getSize(prevSize);
  const prevDpr = renderer.getPixelRatio(), prevCapFlag = renderer.__t2aCaptureRenderer;
  renderer.__t2aCaptureRenderer = true; renderer.setPixelRatio(1); renderer.setSize(w, h, false);

  const PmremCtor = isWebGpu ? THREE_WEBGPU.PMREMGenerator : THREE.PMREMGenerator;
  const pmrem = new PmremCtor(renderer), roomEnv = new RoomEnvironment(), envRt = pmrem.fromScene(roomEnv, 0.04);
  // WHY(spec): WebGPU rgba32float is non-filterable so transmission fails; HalfFloatType is HDR and filterable.
  const floatRt = isWebGpu ? new THREE_WEBGPU.RenderTarget(w, h, { type: THREE.HalfFloatType }) : null;
  const origMats = new Map(); for (const m of meshes) origMats.set(m, m.material);
  let hasTransmission = false;
  for (const orig of origMats.values()) {
    const arr = Array.isArray(orig) ? orig : [orig];
    for (const mat of arr) {
      if (mat && ((typeof mat.transmission === "number" && mat.transmission > 0) || mat.transmissionMap || mat.transmissionNode)) {
        hasTransmission = true;
      }
    }
  }
  const maxAniso = typeof renderer.getMaxAnisotropy === "function"
    ? renderer.getMaxAnisotropy()
    : typeof renderer.capabilities?.getMaxAnisotropy === "function"
      ? renderer.capabilities.getMaxAnisotropy()
      : 1;
  const restoreAniso = [];
  const boostedMats = new Set();
  for (const orig of origMats.values()) {
    const arr = Array.isArray(orig) ? orig : [orig];
    for (const mat of arr) {
      if (mat && !boostedMats.has(mat)) {
        boostedMats.add(mat);
        // WHY(invariant): Anisotropic filtering via `boostTexturesForBake` makes ref vs baked comparison invariant to UV aspect ratios.
        restoreAniso.push(boostTexturesForBake(mat, maxAniso));
      }
    }
  }
  const createdMats = [], imagesByPass = {};
  const outCanvas = document.createElement("canvas"); outCanvas.width = w; outCanvas.height = h;
  const outCtx = outCanvas.getContext("2d");
  const glScratch = isWebGpu ? null : new Uint8Array(w * h * 4);

  try {
    for (const pass of passes) {
      const matCache = new Map();
      const mapMat = (m) => {
        if (!m) return m;
        if (pass === "lit") {
          // WHY(compat): `MeshToonMaterial` ignores scene.environment PMREM so supply neutral ambient when lights are stripped.
          if (!isGlbCapture && !isWebGpu && (m.isMeshToonMaterial || m.type === "MeshToonMaterial")) {
            if (matCache.has(m)) return matCache.get(m);
            const litToon = m.clone();
            const prevObc = typeof m.onBeforeCompile === "function" ? m.onBeforeCompile.bind(litToon) : null;
            const key = typeof m.customProgramCacheKey === "function" ? m.customProgramCacheKey() : m.type;
            litToon.customProgramCacheKey = () => key + "::t2a_lit_toon";
            litToon.onBeforeCompile = (shader, r) => {
              if (prevObc) prevObc(shader, r);
              shader.fragmentShader = shader.fragmentShader.replace(
                "#include <lights_fragment_end>",
                "#include <lights_fragment_end>\nreflectedLight.indirectDiffuse += diffuseColor.rgb;",
              );
            };
            litToon.needsUpdate = true;
            matCache.set(m, litToon);
            createdMats.push(litToon);
            return litToon;
          }
          return m;
        }
        if (matCache.has(m)) return matCache.get(m);
        const diag = isWebGpu ? createWebGpuDiagnosticMaterial(m, pass) : createWebGlDiagnosticMaterial(m, pass);
        matCache.set(m, diag);
        if (diag !== m) createdMats.push(diag);
        return diag;
      };
      for (const mesh of meshes) {
        const orig = origMats.get(mesh);
        mesh.material = Array.isArray(orig) ? orig.map(mapMat) : mapMat(orig);
      }
      if (pass === "lit") {
        scene.environment = envRt.texture;
        if (isWebGpu && floatRt && !hasTransmission) { scene.background = null; renderer.setClearColor(0, 0); }
        else { scene.background = new THREE.Color(bgHex); renderer.setClearColor(bgHex, 1); }
        renderer.toneMapping = THREE.NeutralToneMapping; renderer.toneMappingExposure = 1; renderer.outputColorSpace = THREE.SRGBColorSpace;
      } else if (pass === "albedo" || pass === "alpha") {
        scene.environment = null; scene.background = new THREE.Color(0); renderer.setClearColor(0, 1);
        renderer.toneMapping = THREE.NoToneMapping; renderer.outputColorSpace = THREE.SRGBColorSpace;
      } else {
        scene.environment = null; scene.background = new THREE.Color(0); renderer.setClearColor(0, 1);
        renderer.toneMapping = THREE.NoToneMapping; renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
      }
      const flipY = !!(renderer.backend && renderer.backend.isWebGLBackend);
      const frames = [];
      for (const spec of VIEW_SPECS) {
        const cam = buildViewCamera(spec, center, radius, w, h);
        let dataUrl;
        if (isWebGpu && floatRt && typeof renderer.readRenderTargetPixelsAsync === "function") {
          renderer.setRenderTarget(floatRt); renderer.render(scene, cam);
          const pixels = await renderer.readRenderTargetPixelsAsync(floatRt, 0, 0, w, h);
          renderer.setRenderTarget(null);
          dataUrl = encodeFloatFrameToPng(outCanvas, outCtx, pixels, w, h, pass, bgHex, flipY, hasTransmission);
        } else {
          renderer.setRenderTarget(null); renderer.render(scene, cam);
          dataUrl = readWebGlCanvasToPng(renderer, outCanvas, outCtx, glScratch, w, h);
        }
        frames.push({ fileName: spec.fileName, view: spec.view, dataUrl });
      }
      imagesByPass[pass] = frames;
    }
  } finally {
    for (const restore of restoreAniso) restore();
    for (const [m, orig] of origMats.entries()) m.material = orig;
    for (const m of createdMats) if (m && typeof m.dispose === "function") m.dispose();
    floatRt?.dispose(); renderer.setRenderTarget(null);
    scene.environment = prevEnv; scene.background = prevBg; scene.fog = prevFog;
    renderer.toneMapping = prevTm; renderer.toneMappingExposure = prevExp; renderer.outputColorSpace = prevCs;
    renderer.setClearColor(prevClear, prevAlpha); renderer.setPixelRatio(prevDpr);
    renderer.setSize(prevSize.x || w, prevSize.y || h, false); renderer.__t2aCaptureRenderer = prevCapFlag;
    for (const [o, vis] of savedVis.entries()) o.visible = vis;
    envRt.dispose(); pmrem.dispose(); roomEnv.dispose();
  }
  return {
    width: w, height: h,
    assetBounds: { min: [bounds.min.x, bounds.min.y, bounds.min.z], max: [bounds.max.x, bounds.max.y, bounds.max.z] },
    imagesByPass,
  };
}

async function captureWebGlWithRecovery(scene, opts, existingRenderer, isGlbCapture) {
  const w = opts.width || 512, h = opts.height || 512;
  const healthy = (r) => !!(r && typeof r.getContext === "function" && !r.getContext().isContextLost());
  if (healthy(existingRenderer)) {
    const res = await renderSceneViews(scene, existingRenderer, false, opts, isGlbCapture);
    if (healthy(existingRenderer)) return res;
  }
  let last = null;
  for (let i = 0; i < 3; i += 1) {
    if (i > 0) await new Promise((r) => realSetTimeout(r, 200));
    const canvas = document.createElement("canvas"); canvas.width = w; canvas.height = h; document.body.appendChild(canvas);
    const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: false, preserveDrawingBuffer: true });
    renderer.__t2aCaptureRenderer = true; renderer.setPixelRatio(1); renderer.setSize(w, h, false);
    try {
      if (!healthy(renderer)) continue;
      globalThis.__T2A_HARNESS__?.refreshSceneTextures?.(scene);
      last = await renderSceneViews(scene, renderer, false, opts, isGlbCapture);
      if (healthy(renderer)) return last;
    } finally {
      renderer.dispose(); canvas.remove();
    }
  }
  if (last) return last;
  throw new Error("WebGL2 context remained lost after 3 capture recovery attempts.");
}

export async function captureLiveViews(opts = {}) {
  const h = globalThis.__T2A_HARNESS__;
  if (!h || !h.scene || !h.renderer) throw new Error("No live sandbox scene or renderer available for 14-view capture.");
  if (h.isWebGpu) {
    try { return await renderSceneViews(h.scene, h.renderer, true, opts, false); }
    catch {
      const r = await h.createHostWebGpuRenderer(opts.width || 512, opts.height || 512);
      h.renderer = r;
      return renderSceneViews(h.scene, r, !!r.isWebGPURenderer, opts, false);
    }
  }
  return captureWebGlWithRecovery(h.scene, opts, h.renderer, false);
}

export async function captureGlbViews(url, opts = {}) {
  const gltf = await new GLTFLoader().loadAsync(url);
  const scene = new THREE.Scene(); scene.add(gltf.scene);
  if (opts.useWebGpu) {
    const h = globalThis.__T2A_HARNESS__;
    if (h && h.isWebGpu && h.renderer && h.renderer.isWebGPURenderer) {
      try { return await renderSceneViews(scene, h.renderer, true, opts, true); } catch {
        // WHY(compat): Fall through from `renderSceneViews` to fresh WebGPU device or WebGL2 if live renderer cannot render GLB.
      }
    }
    const w = opts.width || 512, ht = opts.height || 512;
    const canvas = document.createElement("canvas"); canvas.width = w; canvas.height = ht; document.body.appendChild(canvas);
    try {
      const handle = await createWebGpuBakeHandle(canvas, w, ht);
      try { return await renderSceneViews(scene, handle.renderer, true, opts, true); }
      finally { handle.renderer.dispose(); }
    } catch {
      // WHY(compat): Fall back to `captureWebGlWithRecovery` WebGL2 capture if WebGPU device creation fails on this host.
    } finally { canvas.remove(); }
  }
  return captureWebGlWithRecovery(scene, opts, null, true);
}

export async function captureGlbBytes(b64, opts = {}) {
  const url = URL.createObjectURL(new Blob([fromBase64(b64)], { type: "model/gltf-binary" }));
  try { return await captureGlbViews(url, opts); }
  finally { URL.revokeObjectURL(url); }
}
