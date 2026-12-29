import { RoomEnvironment, THREE, THREE_WEBGPU } from "./vendor_refs.mjs";
import { fromBase64, realSetTimeout } from "./clock.mjs";
import { createWebGpuBakeHandle } from "./bake_webgpu.mjs";
import { createWebGlMaskTarget, encodeCoverageMaskToPng, renderWebGlCoverageMask } from "./capture_webgl_mask.mjs";
import { loadGlbForRenderer } from "./glb_stream_loader.mjs";
import { assertNoGpuErrors, GpuValidationError, guardGpuDevice } from "./gpu_guard.mjs";
import { boostTexturesForBake } from "./material_meta.mjs";
import { withMeshChannels } from "./geometry_channels.mjs";
import {
  VIEW_SPECS,
  buildViewCamera,
  collectRenderableMeshes,
  computeAssetBounds,
  createWebGlDiagnosticMaterial,
  createWebGpuDiagnosticMaterial,
  encodeFloatFrameSsaa2ToPng,
  encodeFloatFrameToPng,
  findDenseMacroTarget,
  readWebGlCanvasSsaa2ToPng,
  readWebGlCanvasToPng,
} from "./capture_helpers.mjs";

export async function renderSceneViews(scene, renderer, isWebGpu, opts, isGlbCapture = false) {
  return withMeshChannels(scene, () => renderPreparedViews(scene, renderer, isWebGpu, opts, isGlbCapture));
}
async function renderPreparedViews(scene, renderer, isWebGpu, opts, isGlbCapture) {
  const w = opts.width || 512, h = opts.height || 512;
  const device = isWebGpu ? renderer.backend?.device : null;
  guardGpuDevice(device);
  const passes = opts.passes || ["lit", "alpha", "albedo", "normal"];
  const bgHex = typeof opts.backgroundHex === "number" ? opts.backgroundHex : 0x20242c;
  const harness = globalThis.__T2A_HARNESS__;
  const excluded = new Set(), savedVis = new Map();

  const prevEnv = scene.environment, prevBg = scene.background, prevFog = scene.fog;
  const prevTm = renderer.toneMapping, prevExp = renderer.toneMappingExposure, prevCs = renderer.outputColorSpace;
  const prevClear = new THREE.Color(); renderer.getClearColor(prevClear);
  const prevAlpha = renderer.getClearAlpha();
  const prevSize = new THREE.Vector2(); renderer.getSize(prevSize);
  const prevDpr = renderer.getPixelRatio(), prevCapFlag = renderer.__t2aCaptureRenderer;
  const prevTarget = renderer.getRenderTarget();
  const restoreAniso = [], createdMats = [], imagesByPass = {}, origMats = new Map();
  let bounds, pmrem, roomEnv, envRt, floatRt, albedoRt, maskRt, maskRt2;
  try {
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
    bounds = computeAssetBounds(meshes, opts.framingBounds);
    const sphere = new THREE.Sphere(); bounds.getBoundingSphere(sphere);
    const center = sphere.center.clone(), radius = Math.max(0.05, sphere.radius);

    scene.fog = null;
    renderer.__t2aCaptureRenderer = true; renderer.setPixelRatio(1); renderer.setSize(w, h, false);

    const PmremCtor = isWebGpu ? THREE_WEBGPU.PMREMGenerator : THREE.PMREMGenerator;
    pmrem = new PmremCtor(renderer);
    roomEnv = new RoomEnvironment();
    envRt = pmrem.fromScene(roomEnv, 0.04);
    // WHY(spec): WebGPU rgba32float is non-filterable so transmission fails; HalfFloatType is HDR and filterable.
    floatRt = isWebGpu ? new THREE_WEBGPU.RenderTarget(w, h, { type: THREE.HalfFloatType }) : null;
    for (const m of meshes) origMats.set(m, m.material);
    let hasTransmission = false;
    const maxAniso = typeof renderer.getMaxAnisotropy === "function"
      ? renderer.getMaxAnisotropy()
      : typeof renderer.capabilities?.getMaxAnisotropy === "function"
        ? renderer.capabilities.getMaxAnisotropy()
        : 1;
    const boostedMats = new Set();
    for (const orig of origMats.values()) {
      const arr = Array.isArray(orig) ? orig : [orig];
      for (const mat of arr) {
        if (mat && !boostedMats.has(mat)) {
          if (mat.transmission > 0 || mat.transmissionMap || mat.transmissionNode) hasTransmission = true;
          boostedMats.add(mat);
          // WHY(invariant): Anisotropic filtering via `boostTexturesForBake` makes ref vs baked comparison invariant to UV aspect ratios.
          restoreAniso.push(boostTexturesForBake(mat, maxAniso));
        }
      }
    }
    const albedoSsaa2 = passes.includes("albedo") && w <= 1024 && h <= 1024;
    albedoRt = isWebGpu && floatRt && albedoSsaa2 ? new THREE_WEBGPU.RenderTarget(w * 2, h * 2, { type: THREE.HalfFloatType }) : null;
    const outCanvas = document.createElement("canvas"); outCanvas.width = w; outCanvas.height = h;
    const outCtx = outCanvas.getContext("2d");
    const glScratch = isWebGpu ? null : new Uint8Array(w * h * 4);
    const glScratch2 = !isWebGpu && albedoSsaa2 ? new Uint8Array(w * 2 * h * 2 * 4) : null;
    maskRt = !isWebGpu && passes.includes("alpha") ? createWebGlMaskTarget(w, h) : null;
    maskRt2 = glScratch2 ? createWebGlMaskTarget(w * 2, h * 2) : null;
    const maskScratch2 = glScratch2 ? new Uint8Array(glScratch2.length) : null;
    const hasGlAlpha = !isWebGpu && !!renderer.getContext()?.getContextAttributes()?.alpha;

    for (const pass of passes) {
      const useSsaa2 = pass === "albedo" && albedoSsaa2;
      const rw = useSsaa2 ? w * 2 : w, rh = useSsaa2 ? h * 2 : h;
      const makeMapMat = (pass, matCache = new Map()) => (m) => {
        if (!m) return m;
        if (matCache.has(m)) return matCache.get(m);
        if (pass === "lit") {
          const lit = isWebGpu ? createWebGpuDiagnosticMaterial(m, pass) : m;
          const disableAo = isGlbCapture && opts.disableSyntheticAo && m.userData?.three2assetSyntheticAo === true && m.aoMap;
          if (lit !== m || disableAo) {
            const copy = lit === m ? m.clone() : lit;
            if (disableAo) copy.aoMapIntensity = 0;
            matCache.set(m, copy);
            createdMats.push(copy);
            return copy;
          }
          // WHY(compat): `MeshToonMaterial` ignores scene.environment PMREM so supply neutral ambient when lights are stripped.
          if (!isGlbCapture && !isWebGpu && (m.isMeshToonMaterial || m.type === "MeshToonMaterial")) {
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
        const diag = isWebGpu ? createWebGpuDiagnosticMaterial(m, pass) : createWebGlDiagnosticMaterial(m, pass);
        matCache.set(m, diag);
        if (diag !== m) createdMats.push(diag);
        return diag;
      };
      const applyMats = (mapMat) => {
        for (const mesh of meshes) {
          const orig = origMats.get(mesh);
          mesh.material = Array.isArray(orig) ? orig.map(mapMat) : mapMat(orig);
        }
      };
      const passMats = makeMapMat(pass), coverageMats = maskRt2 && useSsaa2 ? makeMapMat("alpha") : null;
      applyMats(passMats);
      if (pass === "lit") {
        scene.environment = envRt.texture;
        if (isWebGpu && floatRt && !hasTransmission) { scene.background = null; renderer.setClearColor(0, 0); }
        else { scene.background = new THREE.Color(bgHex); renderer.setClearColor(bgHex, 1); }
        renderer.toneMapping = THREE.NeutralToneMapping; renderer.toneMappingExposure = 1; renderer.outputColorSpace = THREE.SRGBColorSpace;
      } else if (pass === "albedo" || pass === "alpha") {
        scene.environment = null;
        scene.background = useSsaa2 ? null : new THREE.Color(0);
        renderer.setClearColor(0, useSsaa2 ? 0 : 1);
        renderer.toneMapping = THREE.NoToneMapping; renderer.outputColorSpace = THREE.SRGBColorSpace;
      } else {
        scene.environment = null; scene.background = new THREE.Color(0); renderer.setClearColor(0, 1);
        renderer.toneMapping = THREE.NoToneMapping; renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
      }
      if (!isWebGpu && useSsaa2) renderer.setSize(rw, rh, false);
      const flipY = !!(renderer.backend && renderer.backend.isWebGLBackend);
      const frames = [];
      for (const spec of VIEW_SPECS) {
        const cam = buildViewCamera(spec, center, radius, rw, rh);
        let dataUrl;
        if (isWebGpu && floatRt && typeof renderer.readRenderTargetPixelsAsync === "function") {
          const targetRt = useSsaa2 && albedoRt ? albedoRt : floatRt;
          renderer.setRenderTarget(targetRt); renderer.render(scene, cam);
          const pixels = await renderer.readRenderTargetPixelsAsync(targetRt, 0, 0, rw, rh);
          renderer.setRenderTarget(null);
          dataUrl = useSsaa2 && albedoRt
            ? encodeFloatFrameSsaa2ToPng(outCanvas, outCtx, pixels, w, h, flipY)
            : encodeFloatFrameToPng(outCanvas, outCtx, pixels, w, h, pass, bgHex, flipY, hasTransmission);
        } else if (pass === "alpha") {
          dataUrl = encodeCoverageMaskToPng(outCanvas, outCtx, renderWebGlCoverageMask(renderer, scene, cam, maskRt, glScratch, "alpha pass"), w, h);
        } else if (coverageMats) {
          applyMats(coverageMats);
          const coverage = renderWebGlCoverageMask(renderer, scene, cam, maskRt2, maskScratch2, "albedo SSAA");
          applyMats(passMats);
          renderer.render(scene, cam);
          dataUrl = readWebGlCanvasSsaa2ToPng(renderer, outCanvas, outCtx, glScratch2, w, h, hasGlAlpha, coverage);
        } else {
          renderer.setRenderTarget(null); renderer.render(scene, cam);
          dataUrl = readWebGlCanvasToPng(renderer, outCanvas, outCtx, glScratch, w, h);
        }
        frames.push({ fileName: spec.fileName, view: spec.view, dataUrl });
      }
      if (!isWebGpu && useSsaa2) renderer.setSize(w, h, false);
      imagesByPass[pass] = frames;
    }
  } finally {
    for (const restore of restoreAniso) restore();
    for (const [m, orig] of origMats.entries()) m.material = orig;
    for (const m of createdMats) if (m && typeof m.dispose === "function") m.dispose();
    floatRt?.dispose(); albedoRt?.dispose(); maskRt?.dispose(); maskRt2?.dispose(); renderer.setRenderTarget(prevTarget);
    scene.environment = prevEnv; scene.background = prevBg; scene.fog = prevFog;
    renderer.toneMapping = prevTm; renderer.toneMappingExposure = prevExp; renderer.outputColorSpace = prevCs;
    renderer.setClearColor(prevClear, prevAlpha); renderer.setPixelRatio(prevDpr);
    renderer.setSize(prevSize.x, prevSize.y, false); renderer.__t2aCaptureRenderer = prevCapFlag;
    for (const [o, vis] of savedVis.entries()) o.visible = vis;
    envRt?.dispose(); pmrem?.dispose(); roomEnv?.dispose();
  }
  await assertNoGpuErrors(device, isGlbCapture ? "the GLB views" : "the reference views");
  return {
    width: w, height: h,
    assetBounds: { min: [bounds.min.x, bounds.min.y, bounds.min.z], max: [bounds.max.x, bounds.max.y, bounds.max.z] },
    imagesByPass,
  };
}

async function withWebGlRenderer(w, h, alpha, run) {
  const canvas = document.createElement("canvas");
  let renderer;
  try {
    canvas.width = w; canvas.height = h; document.body.appendChild(canvas);
    renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha, preserveDrawingBuffer: true });
    renderer.__t2aCaptureRenderer = true; renderer.setPixelRatio(1); renderer.setSize(w, h, false);
    return await run(renderer);
  } finally {
    try { renderer?.dispose(); } finally { canvas.remove(); }
  }
}

async function captureWebGlWithRecovery(scene, opts, existingRenderer, isGlbCapture) {
  const w = opts.width || 512, h = opts.height || 512;
  const healthy = (r) => !!(r && typeof r.getContext === "function" && !r.getContext().isContextLost());
  if (healthy(existingRenderer)) {
    const res = await renderSceneViews(scene, existingRenderer, false, opts, isGlbCapture);
    if (healthy(existingRenderer)) return res;
  }
  for (let i = 0; i < 3; i += 1) {
    if (i > 0) await new Promise((r) => realSetTimeout(r, 200));
    const result = await withWebGlRenderer(w, h, true, async renderer => {
      if (!healthy(renderer)) return null;
      globalThis.__T2A_HARNESS__?.refreshSceneTextures?.(scene);
      const views = await renderSceneViews(scene, renderer, false, opts, isGlbCapture);
      return healthy(renderer) ? views : null;
    });
    if (result) return result;
  }
  throw new Error("WebGL2 context remained lost after 3 capture recovery attempts.");
}

export async function captureLiveViews(opts = {}) {
  const h = globalThis.__T2A_HARNESS__;
  if (!h || !h.scene || !h.renderer) throw new Error("No live sandbox scene or renderer available for 14-view capture.");
  if (h.isWebGpu) {
    try { return await renderSceneViews(h.scene, h.renderer, true, opts, false); }
    catch (error) {
      if (error instanceof GpuValidationError) throw error;
      const r = await h.createHostWebGpuRenderer(opts.width || 512, opts.height || 512);
      h.renderer = r;
      return renderSceneViews(h.scene, r, !!r.isWebGPURenderer, opts, false);
    }
  }
  return captureWebGlWithRecovery(h.scene, opts, h.renderer, false);
}

export async function captureGlbViews(url, opts = {}) {
  const w = opts.width || 512, ht = opts.height || 512;
  if (opts.useWebGpu) {
    const h = globalThis.__T2A_HARNESS__;
    if (h && h.isWebGpu && h.renderer && h.renderer.isWebGPURenderer) {
      let loaded = null;
      try {
        loaded = await loadGlbForRenderer(url, h.renderer, { maxTotalTextureBytes: 4_000_000_000 });
        const scene = new THREE.Scene(); scene.add(loaded.gltf.scene);
        return await renderSceneViews(scene, h.renderer, true, opts, true);
      } catch (error) {
        if (error instanceof GpuValidationError) throw error;
        // WHY(compat): Fall through from `renderSceneViews` to fresh WebGPU device or WebGL2 if live renderer cannot render GLB.
      } finally { loaded?.disposeTextures(); }
    }
    const canvas = document.createElement("canvas"); canvas.width = w; canvas.height = ht; document.body.appendChild(canvas);
    try {
      const handle = await createWebGpuBakeHandle(canvas, w, ht);
      let loaded = null;
      try {
        loaded = await loadGlbForRenderer(url, handle.renderer, { maxTotalTextureBytes: 4_000_000_000 });
        const scene = new THREE.Scene(); scene.add(loaded.gltf.scene);
        return await renderSceneViews(scene, handle.renderer, true, opts, true);
      } finally {
        loaded?.disposeTextures();
        handle.renderer.dispose();
      }
    } catch (error) {
      if (error instanceof GpuValidationError) throw error;
      // WHY(compat): Fall back to `captureWebGlWithRecovery` WebGL2 capture if WebGPU device creation fails on this host.
    } finally { canvas.remove(); }
  }
  return withWebGlRenderer(w, ht, true, async renderer => {
    const loaded = await loadGlbForRenderer(url, renderer, { maxTotalTextureBytes: 4_000_000_000 });
    try { return await renderSceneViews(new THREE.Scene().add(loaded.gltf.scene), renderer, false, opts, true); }
    finally { loaded.disposeTextures(); }
  });
}

export async function captureGlbBytes(b64, opts = {}) {
  const url = URL.createObjectURL(new Blob([fromBase64(b64)], { type: "model/gltf-binary" }));
  try { return await captureGlbViews(url, opts); }
  finally { URL.revokeObjectURL(url); }
}

export function buildHeroCamera(bounds, aspect) {
  const target = bounds.getCenter(new THREE.Vector3()), forward = new THREE.Vector3(.58, .34, .74).normalize();
  const right = new THREE.Vector3(0, 1, 0).cross(forward).normalize(), up = forward.clone().cross(right);
  const fov = 30, tanY = .86 * Math.tan(THREE.MathUtils.degToRad(fov / 2)), tanX = tanY * aspect;
  let distance = 0, depth = 0;
  for (const x of [bounds.min.x, bounds.max.x]) for (const y of [bounds.min.y, bounds.max.y]) for (const z of [bounds.min.z, bounds.max.z]) {
    const delta = new THREE.Vector3(x, y, z).sub(target), offset = delta.dot(forward);
    distance = Math.max(distance, offset + Math.max(Math.abs(delta.dot(right)) / tanX, Math.abs(delta.dot(up)) / tanY));
    depth = Math.max(depth, offset);
  }
  const camera = new THREE.PerspectiveCamera(fov, aspect, (distance - depth) * .5, (distance + depth) * 1.1);
  camera.position.copy(target).addScaledVector(forward, distance);
  camera.lookAt(target);
  camera.updateMatrixWorld(true);
  return camera;
}

export async function captureShowcaseViews(url, opts = {}) {
  const w = opts.width || 2048, h = opts.height || 2048;
  const bgHex = typeof opts.backgroundHex === "number" ? opts.backgroundHex : 0x12161f;
  return withWebGlRenderer(w, h, false, async renderer => {
    const restoreAniso = [];
    let loaded, pmrem, roomEnv, envRt;
    try {
      renderer.toneMapping = THREE.NeutralToneMapping; renderer.toneMappingExposure = 1.06;
      renderer.outputColorSpace = THREE.SRGBColorSpace;
      loaded = await loadGlbForRenderer(url, renderer);
      const scene = new THREE.Scene().add(loaded.gltf.scene);
      scene.updateMatrixWorld(true);
      const meshes = collectRenderableMeshes(scene, new Set()), bounds = computeAssetBounds(meshes, opts.framingBounds);
      const { center, radius: extent } = bounds.getBoundingSphere(new THREE.Sphere()), radius = Math.max(0.05, extent);
      const macroTarget = findDenseMacroTarget(meshes, center, radius);
      const maxAniso = typeof renderer.capabilities?.getMaxAnisotropy === "function" ? renderer.capabilities.getMaxAnisotropy() : 16;
      const seenMats = new Set();
      for (const m of meshes) {
        const arr = Array.isArray(m.material) ? m.material : [m.material];
        for (const mat of arr) if (mat && !seenMats.has(mat)) { seenMats.add(mat); restoreAniso.push(boostTexturesForBake(mat, maxAniso)); }
      }
      pmrem = new THREE.PMREMGenerator(renderer);
      roomEnv = new RoomEnvironment();
      envRt = pmrem.fromScene(roomEnv, 0.035);
      scene.environment = envRt.texture;
      scene.background = new THREE.Color(bgHex);
      renderer.setClearColor(bgHex, 1);
      const [keyLight, fillLight, rimLight] = [0xfff6ea, 0xbad4ff, 0xffe8c8].map(color => new THREE.DirectionalLight(color));
      scene.add(keyLight, fillLight, rimLight);
      const outCanvas = document.createElement("canvas"); outCanvas.width = w; outCanvas.height = h;
      const outCtx = outCanvas.getContext("2d");
      const scratch = new Uint8Array(w * h * 4);
      const shots = [
        { fileName: "hero_three_quarter.png", view: "hero-three-quarter", camera: buildHeroCamera(bounds, w / h), exp: 1.06, envInt: 0.92, key: [2.6, 3.2, 2.4, 1.45], fill: [-2.8, 1.4, 1.8, 0.42], rim: [-1.8, 2.4, -2.8, 1.05] },
        { fileName: "macro_detail.png", view: "macro-detail", target: macroTarget, rad: radius * 0.31, fov: 24, dir: [0.46, 0.24, 0.85], exp: 1.08, envInt: 0.90, key: [2.4, 2.8, 2.6, 1.55], fill: [-2.6, 1.2, 1.6, 0.40], rim: [-1.5, 2.2, -2.5, 1.10] },
        { fileName: "macro_raking_normal.png", view: "macro-raking-normal", target: macroTarget, rad: radius * 0.29, fov: 23, dir: [-0.38, 0.20, 0.90], exp: 1.12, envInt: 0.42, key: [3.4, 0.55, 0.65, 2.75], fill: [-2.4, 0.9, 1.5, 0.24], rim: [0.4, 2.5, -2.6, 1.35] },
      ];
      const frames = [];
      for (const s of shots) {
        scene.environmentIntensity = s.envInt;
        renderer.toneMappingExposure = s.exp;
        keyLight.position.set(center.x + s.key[0] * radius, center.y + s.key[1] * radius, center.z + s.key[2] * radius); keyLight.intensity = s.key[3];
        fillLight.position.set(center.x + s.fill[0] * radius, center.y + s.fill[1] * radius, center.z + s.fill[2] * radius); fillLight.intensity = s.fill[3];
        rimLight.position.set(center.x + s.rim[0] * radius, center.y + s.rim[1] * radius, center.z + s.rim[2] * radius); rimLight.intensity = s.rim[3];
        const cam = s.camera ?? buildViewCamera({ projection: "perspective", direction: s.dir, up: [0, 1, 0], fovDeg: s.fov }, s.target, s.rad, w, h, false);
        renderer.setRenderTarget(null); withMeshChannels(scene, () => renderer.render(scene, cam));
        frames.push({ fileName: s.fileName, view: s.view, dataUrl: readWebGlCanvasToPng(renderer, outCanvas, outCtx, scratch, w, h) });
      }
      return {
        width: w, height: h,
        assetBounds: { min: [bounds.min.x, bounds.min.y, bounds.min.z], max: [bounds.max.x, bounds.max.y, bounds.max.z] },
        imagesByPass: { lit: frames },
      };
    } finally {
      for (const restore of restoreAniso) restore();
      loaded?.disposeTextures();
      envRt?.dispose(); pmrem?.dispose(); roomEnv?.dispose();
    }
  });
}
