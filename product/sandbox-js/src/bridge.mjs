import { R3F, React, ReactDOMClient, THREE, THREE_WEBGPU } from "./vendor_refs.mjs";
import {
  extractIndices,
  readColorRgb,
  readFloatAttr,
  realConsoleError,
  realConsoleLog,
  realConsoleWarn,
  toBase64,
} from "./clock.mjs";
import { classifyStudioNodes } from "./studio_filter.mjs";
import { validateSceneSkins } from "./scene_primitives.mjs";
import { extractSkeletonFromScene } from "./skeleton_extract.mjs";
import { extractRawPartsFromScene } from "./scene_extract.mjs";
import { configureMotion, createMotionSampler, motionVertexClasses } from "./motion_capture.mjs";
import { captureNative, nativeBlob, nativeClose } from "./native_capture.mjs";
import { materialMutatesVertexNormals, runDisplacementReadback } from "./displacement.mjs";
import { buildMaterialSummary } from "./material_meta.mjs";
import { collectCustomAttributes, computeVertexClasses } from "./source_attributes.mjs";
import { WebGl2Baker } from "./bake_webgl2.mjs";
import { WebGpuBaker, createWebGpuBakeHandle } from "./bake_webgpu.mjs";
import { assertNoGpuErrors, guardGpuDevice } from "./gpu_guard.mjs";
import { captureGlbBytes, captureGlbViews, captureLiveViews, captureShowcaseViews } from "./capture.mjs";
import { installHarness } from "./harness.mjs";
import { withMeshChannels } from "./geometry_channels.mjs";
import {
  buildAssetIdSet,
  buildBakeSubmesh,
  createAutoFrameCamera,
  finalizeBakeResult,
  invertPivotMatrix,
  probeCurrentGpuSummary,
  probeHostGpu,
  resolveFactoryExport,
  resolveGroupBakeResolution,
  rewriteBareVendorImports,
  uploadChannelBinary,
} from "./bridge_helpers.mjs";

const state = {
  materialsById: new Map(),
  worldMatrixByPartId: new Map(),
  customAttributesByPartId: new Map(),
  pivotNormalization: null,
  bakeSession: null,
  reactRoot: null,
  consoleErrors: [],
  consoleLogs: [],
  consoleHooked: false,
};

function hookConsoleOnce() {
  if (state.consoleHooked) return;
  state.consoleHooked = true;
  const fmt = (args) => args.map((a) => (a instanceof Error ? a.stack || a.message : String(a))).join(" ");
  console.error = (...a) => { const t = fmt(a); state.consoleErrors.push(t); state.consoleLogs.push({ type: "error", text: t }); return realConsoleError(...a); };
  console.warn = (...a) => { state.consoleLogs.push({ type: "warning", text: fmt(a) }); return realConsoleWarn(...a); };
  console.log = (...a) => { state.consoleLogs.push({ type: "log", text: fmt(a) }); return realConsoleLog(...a); };
  window.addEventListener("error", (ev) => { const e = ev.error; state.consoleErrors.push(e instanceof Error ? e.stack || e.message : String(ev.message || "Window error")); });
  window.addEventListener("unhandledrejection", (ev) => { const r = ev.reason; state.consoleErrors.push(r instanceof Error ? r.stack || r.message : String(r || "Unhandled rejection")); });
}

function requireHarness() {
  const h = globalThis.__T2A_HARNESS__;
  if (!h || !h.scene) throw new Error("Sandbox scene is not initialized on __T2A_HARNESS__.");
  return h;
}

function disposeCurrentBakeSession() {
  const s = state.bakeSession;
  if (!s) return;
  state.bakeSession = null;
  for (const g of s.disposableGeos) g.dispose();
  s.ownedGlRenderer?.dispose();
  s.ownedWgRenderer?.dispose();
}

globalThis.__T2A_RUST_BRIDGE__ = {
  installHarness,

  async mountUserCode(code, opts = {}) {
    hookConsoleOnce();
    state.consoleErrors = []; state.consoleLogs = [];
    disposeCurrentBakeSession();
    const w = Number(opts.width ?? 512), h = Number(opts.height ?? 512);
    const backend = opts.preferredBackend ?? opts.rendererMode ?? "webgl2";
    const entryShape = opts.entryShape ?? "vanilla-side-effect";
    const freezeTimeSec = Number(opts.freezeTimeSec ?? 0), freezeFrameIndex = Number(opts.freezeFrameIndex ?? 0);
    const seed = Number(opts.seed ?? 1337);
    const usesWebgpuTsl = !!(opts.usesWebgpuTsl || backend === "webgpu-tsl");

    if (state.reactRoot) { try { state.reactRoot.unmount(); } catch {} state.reactRoot = null; }
    let rootEl = document.getElementById("t2a-root");
    if (!rootEl) { rootEl = document.createElement("div"); rootEl.id = "t2a-root"; document.body.appendChild(rootEl); }
    rootEl.style.width = `${w}px`; rootEl.style.height = `${h}px`; rootEl.innerHTML = "";

    const harness = installHarness({
      seed, freezeTimeSec, freezeFrameIndex,
      settleFrames: Number(opts.settleFrames ?? 3), quietWindowMs: Number(opts.quietWindowMs ?? 60),
      timeoutMs: Number(opts.timeoutMs ?? 30000), width: w, height: h, preferredBackend: backend, usesWebgpuTsl,
    });

    let blobUrl = null;
    try {
      let mod;
      if (opts.moduleUrl) mod = await import(opts.moduleUrl);
      else {
        const src = opts.useImportMap ? code : rewriteBareVendorImports(code);
        blobUrl = URL.createObjectURL(new Blob([src], { type: "application/javascript" }));
        mod = await import(blobUrl);
      }
      if (entryShape === "r3f-canvas" || entryShape === "r3f-bare") {
        const Comp = mod.default || Object.values(mod).find((v) => typeof v === "function");
        if (typeof Comp !== "function") throw new Error("R3F entry module does not export a React component.");
        if (usesWebgpuTsl && typeof R3F.extend === "function") R3F.extend(THREE_WEBGPU);
        const rRoot = ReactDOMClient.createRoot(rootEl);
        state.reactRoot = rRoot;
        if (entryShape === "r3f-canvas") rRoot.render(React.createElement(Comp));
        else {
          rRoot.render(
            React.createElement(
              R3F.Canvas,
              { shadows: true, dpr: 1, camera: { position: [2.4, 1.8, 2.8], fov: 42 }, style: { width: `${w}px`, height: `${h}px` } },
              React.createElement("ambientLight", { intensity: 0.55 }),
              React.createElement("directionalLight", { position: [4, 6, 4], intensity: 2 }),
              React.createElement(Comp),
            ),
          );
        }
        await harness.waitForR3fMount();
      } else if (entryShape === "factory") {
        const exp = resolveFactoryExport(mod);
        if (exp !== undefined) {
          const out = typeof exp === "function" ? await exp({ THREE: globalThis.__T2A_VENDOR__.three, width: w, height: h }) : exp;
          let sc = null, cam = null, ren = null;
          if (out?.isScene) sc = out;
          else if (out?.isObject3D) { sc = new THREE.Scene(); sc.name = "t2a_wrapped_scene"; sc.add(out); }
          else if (out?.scene && (out.scene.isScene || out.scene.isObject3D)) {
            sc = out.scene.isScene ? out.scene : Object.assign(new THREE.Scene(), { name: "t2a_wrapped_scene" });
            if (!out.scene.isScene) sc.add(out.scene);
            cam = out.camera || null; ren = out.renderer || null;
          }
          if (sc) {
            configureMotion(harness, out);
            if (!cam) cam = createAutoFrameCamera(sc, w, h);
            if (!ren) ren = usesWebgpuTsl ? await harness.createHostWebGpuRenderer(w, h) : harness.createHostWebGLRenderer(w, h);
            const isWg = !!(ren && ren.isWebGPURenderer);
            harness.recordCapturedScene(sc, cam, ren, isWg);
            if (isWg && typeof ren.init === "function") await ren.init();
            await withMeshChannels(sc, () => ren.render(sc, cam));
          }
        }
      }
      await harness.finishReadyAndFreeze();
    } catch (err) {
      harness.reportFatal(err);
      throw err;
    } finally {
      if (blobUrl) URL.revokeObjectURL(blobUrl);
    }

    validateSceneSkins(harness.scene);
    const snap = harness.extractSceneSnapshot();
    const cls = classifyStudioNodes(snap.nodes, opts.studioFilterOverrides);
    state.includeInvisible = opts.studioFilterOverrides?.includeInvisibleNodes === true;
    harness.setStudioClassification(cls.assetNodeIds, cls.excludedNodeIds);
    const assetSet = new Set(cls.assetNodeIds);
    const assetMeshCount = snap.nodes.filter((n) => n.isMesh && assetSet.has(n.id)).length;
    return {
      summary: {
        rendererBackend: snap.rendererBackend, isWebGpu: snap.isWebGpu, width: snap.width, height: snap.height,
        totalTriangles: snap.totalTriangles, totalDrawCalls: snap.totalDrawCalls, meshCount: snap.meshCount,
        assetMeshCount, bounds: snap.bounds, studioFilter: cls.summary, nodes: snap.nodes,
        assetNodeIds: cls.assetNodeIds, excludedNodeIds: cls.excludedNodeIds,
        consoleErrors: state.consoleErrors.slice(), consoleLogs: state.consoleLogs.slice(),
        blockedRequests: [], freezeTimeSec, elapsedVirtualMs: snap.elapsedVirtualMs, steppedFrames: snap.steppedFrames,
      },
      gpuAdapter: probeCurrentGpuSummary(harness, snap.isWebGpu),
      consoleErrors: state.consoleErrors.slice(),
    };
  },

  async captureLiveViews(opts = {}) { return captureLiveViews(opts); },
  async captureGlbViews(url, opts = {}) { return captureGlbViews(url, opts); },
  async captureGlbBytes(b64, opts = {}) { return captureGlbBytes(b64, opts); },
  async captureShowcaseViews(url, opts = {}) { return captureShowcaseViews(url, opts); },
  async probeGpu() { return probeHostGpu(); },

  motionInfo() { return requireHarness().motionInfo ?? null; },
  captureNative(index) { return captureNative(requireHarness(), index); },
  nativeBlob, nativeClose,

  motionFrame(index) {
    const sample = requireHarness().motionSampler;
    if (!sample) throw new Error("Motion sampling requires an animated factory and an extracted scene.");
    return sample(index);
  },

  async extractRawScene(opts = {}) {
    const harness = requireHarness();
    harness.motionSampler = null;
    if (opts.surfaceMotion && !harness.motionInfo) throw new Error("Surface motion requires an animated scene factory.");
    const assetIds = buildAssetIdSet(harness, opts.assetNodeIds);
    const creaseDeg = Number(opts.creaseAngleDeg ?? 40);
    const selection = { assetNodeIds: assetIds, includeInvisible: state.includeInvisible };
    const { skeleton, uuidToNodeId } = extractSkeletonFromScene(harness.scene, { ...selection, normalizePivot: true });
    const extractOptions = {
      ...selection, creaseAngleDeg: creaseDeg,
      targetRequiresUnpackedInstances: !!opts.targetRequiresUnpackedInstances,
      expandAllInstances: !!opts.expandAllInstances, preserveInstancing: !!opts.preserveInstancing,
    };
    const extracted = extractRawPartsFromScene(harness.scene, extractOptions, uuidToNodeId);

    for (const p of extracted.parts) {
      const pos = p.geometry.getAttribute("position"), norm = p.geometry.getAttribute("normal");
      if (pos) p.geometry.setAttribute("aT2aBakeLocalPos", new THREE.BufferAttribute(readFloatAttr(pos), 3));
      if (norm) p.geometry.setAttribute("aT2aBakeLocalNorm", new THREE.BufferAttribute(readFloatAttr(norm), 3));
    }

    const prevCap = harness.renderer?.__t2aCaptureRenderer;
    if (harness.renderer) harness.renderer.__t2aCaptureRenderer = true;
    let displacementStats;
    try { displacementStats = await runDisplacementReadback(harness, extracted.parts, creaseDeg); }
    finally { if (harness.renderer) harness.renderer.__t2aCaptureRenderer = prevCap; }

    for (const p of extracted.parts) {
      // WHY(invariant): WebGPU UV-raster overrides vertexNode and skips positionNode, so bake at displaced `aT2aBakeLocalPos` coords.
      if (p.material?.isNodeMaterial && (p.displacedVertexCount ?? 0) > 0) {
        const pos = p.geometry.getAttribute("position"), norm = p.geometry.getAttribute("normal");
        if (pos) p.geometry.setAttribute("aT2aBakeLocalPos", new THREE.BufferAttribute(readFloatAttr(pos), 3));
        if (norm) p.geometry.setAttribute("aT2aBakeLocalNorm", new THREE.BufferAttribute(readFloatAttr(norm), 3));
      }
    }

    state.materialsById.clear(); state.worldMatrixByPartId.clear(); state.customAttributesByPartId.clear(); state.pivotNormalization = skeleton.pivotNormalization;
    const matToId = new Map(), materials = [], parts = [];
    for (const p of extracted.parts) {
      const geo = p.geometry, pos = geo.getAttribute("position");
      if (!pos || pos.count === 0) continue;
      let matId = matToId.get(p.material);
      if (!matId) {
        matId = `mat_${String(matToId.size).padStart(3, "0")}`;
        matToId.set(p.material, matId); state.materialsById.set(matId, p.material);
        materials.push(buildMaterialSummary(matId, p.material));
      }
      const partId = `part_${String(parts.length).padStart(3, "0")}`;
      state.worldMatrixByPartId.set(partId, p.worldMatrix.clone());
      const norm = geo.getAttribute("normal"), uv = geo.getAttribute("uv"), col = geo.getAttribute("color");
      const lPos = geo.getAttribute("aT2aBakeLocalPos"), lNorm = geo.getAttribute("aT2aBakeLocalNorm");
      const sJoints = geo.getAttribute("aT2aSkinJoints"), sWeights = geo.getAttribute("aT2aSkinWeights");
      const indices = extractIndices(geo), custom = collectCustomAttributes(geo);
      if (custom.length > 0) state.customAttributesByPartId.set(partId, custom);
      const entry = {
        id: partId, name: p.name, sourceNodeId: p.sourceNodeId, materialId: matId,
        worldMatrix: Array.from(p.worldMatrix.elements), bakedInstanceColor: !!p.bakedInstanceColor,
        materialVertexColors: !!p.material.vertexColors, materialMutatesVertexNormals: materialMutatesVertexNormals(p.material),
        displacedVertexCount: Number(p.displacedVertexCount ?? 0), vertexCount: pos.count, triangleCount: Math.floor(indices.length / 3),
        positionsB64: toBase64(readFloatAttr(pos)), normalsB64: norm ? toBase64(readFloatAttr(norm)) : null,
        bakeLocalPositionsB64: lPos ? toBase64(readFloatAttr(lPos)) : null, bakeLocalNormalsB64: lNorm ? toBase64(readFloatAttr(lNorm)) : null,
        uvsB64: uv ? toBase64(readFloatAttr(uv)) : null, colorsB64: col ? toBase64(readColorRgb(col)) : null, indicesB64: toBase64(indices),
        vertexClassB64: harness.motionInfo ? motionVertexClasses(pos.count)
          : custom.length > 0 ? toBase64(computeVertexClasses(custom, pos.count)) : null,
      };
      if (p.sourceMesh.isSkinnedMesh || sJoints || sWeights) {
        if (!p.skinBoneNodeIds?.length || p.skinInverseBindMatrices?.length !== p.skinBoneNodeIds.length ||
            sJoints?.count !== pos.count || sWeights?.count !== pos.count ||
            sJoints.itemSize !== 4 || sWeights.itemSize !== 4 ||
            !(sJoints.array instanceof Uint16Array) || !(sWeights.array instanceof Float32Array)) {
          throw new Error(`Incomplete skin transfer for ${p.name}`);
        }
        entry.skinJointsB64 = toBase64(sJoints.array);
        entry.skinWeightsB64 = toBase64(sWeights.array);
        entry.skinBoneNodeIds = p.skinBoneNodeIds;
        entry.skinInverseBindMatrices = p.skinInverseBindMatrices;
      }
      parts.push(entry);
    }
    if (harness.motionInfo) {
      harness.motionSampler = createMotionSampler(harness, extracted.parts, parts, extractOptions, displacementStats, opts.surfaceMotion);
    }
    return { parts, materials, instanceStats: extracted.instanceStats, displacementStats, skeleton };
  },

  prepareBakeGroups(payload) {
    disposeCurrentBakeSession();
    if (payload.pivotNormalization) state.pivotNormalization = payload.pivotNormalization;
    const invPivot = invertPivotMatrix(state.pivotNormalization);
    const groups = new Map(), disposableGeos = [], allMeshes = [];
    for (const sub of payload.submeshes) {
      const mat = state.materialsById.get(sub.materialId) ?? new THREE.MeshStandardMaterial({ color: 0xcccccc });
      const isNodeMat = !!(mat && mat.isNodeMaterial);
      const ns = isNodeMat ? THREE_WEBGPU : THREE;
      const origMat = Array.isArray(sub.origWorldMatrix) && sub.origWorldMatrix.length === 16
        ? new THREE.Matrix4().fromArray(sub.origWorldMatrix)
        : state.worldMatrixByPartId.get(sub.id) ?? null;
      const { geo, mesh } = buildBakeSubmesh(ns, sub, mat, origMat, invPivot, state.customAttributesByPartId.get(sub.id));
      disposableGeos.push(geo); allMeshes.push(mesh);
      let g = groups.get(sub.materialId);
      if (!g) { g = { materialId: sub.materialId, material: mat, isNodeMat, meshes: [] }; groups.set(sub.materialId, g); }
      g.meshes.push(mesh);
    }
    const list = [...groups.values()];
    state.bakeSession = {
      groups: list, disposableGeos, allMeshes, options: Object.assign({ skipBrowserJfa: true }, payload.options || {}),
      ownedGlRenderer: null, ownedWgRenderer: null, webgpuHandle: null, glBaker: null, wgBaker: null,
    };
    return { groupCount: list.length, materialIds: list.map((g) => g.materialId) };
  },

  async bakeMaterialRawAov(index, opts = {}) {
    const harness = requireHarness();
    const sess = state.bakeSession;
    if (!sess || index < 0 || index >= sess.groups.length) throw new Error("Invalid bake material group index: " + String(index));
    const grp = sess.groups[index];
    const resolution = resolveGroupBakeResolution(sess.options, grp.materialId);
    const ssaaFactor = Number(sess.options.ssaaFactor ?? 2);
    const bakeDim = resolution * ssaaFactor;
    const skipJfa = opts.skipBrowserJfa ?? sess.options.skipBrowserJfa ?? true;
    const bakeAo = !!(opts.browserBakeAo ?? sess.options.browserBakeAo ?? false);
    const downsample = !!(opts.browserDownsample ?? sess.options.browserDownsample ?? !skipJfa);
    const uploadBase = opts.uploadBaseUrl ?? sess.options.uploadBaseUrl ?? null;
    const canStreamUpload = !!(uploadBase && skipJfa && !bakeAo && !downsample);
    const bakeOpts = {
      resolution, ssaaFactor, skipJfa: !!skipJfa, bakeAo, aoRayCount: Number(sess.options.aoRayCount ?? 64),
      forceMultipass: !!sess.options.forceMultipass, occluderMeshes: sess.allMeshes,
      sourceCode: sess.options.sourceCode, entryFile: sess.options.entryFile,
      onChannelReady: canStreamUpload ? (chanName, buf) => uploadChannelBinary(uploadBase, index, chanName, buf) : null,
    };

    const prevCap = harness.renderer?.__t2aCaptureRenderer;
    if (harness.renderer) harness.renderer.__t2aCaptureRenderer = true;
    let res;
    try {
      if (grp.isNodeMat) {
        if (!sess.wgBaker) {
          const liveWg = harness.isWebGpu && harness.renderer?.isWebGPURenderer ? harness.renderer : null;
          const liveDev = liveWg?.backend?.device ?? null;
          const liveMaxDim = liveDev?.limits?.maxTextureDimension2D ?? 0;
          if (liveWg && liveDev && liveMaxDim >= bakeDim) {
            sess.webgpuHandle = {
              renderer: liveWg,
              backendName: liveWg.backend?.constructor?.name ?? "WebGPUBackend",
              isWebGpuBackend: liveWg.backend?.isWebGPUBackend === true || liveWg.backend?.constructor?.name === "WebGPUBackend",
              isFallbackAdapter: false,
              maxColorAttachments: liveDev.limits.maxColorAttachments ?? 4,
              maxColorAttachmentBytesPerSample: liveDev.limits.maxColorAttachmentBytesPerSample ?? 32,
              maxTextureDimension2D: liveMaxDim,
            };
          } else {
            const c = document.createElement("canvas"); c.width = Math.min(bakeDim, 1024); c.height = Math.min(bakeDim, 1024);
            sess.webgpuHandle = await createWebGpuBakeHandle(c, c.width, c.height);
            sess.webgpuHandle.renderer.__t2aCaptureRenderer = true;
            sess.ownedWgRenderer = sess.webgpuHandle.renderer;
          }
          sess.wgBaker = new WebGpuBaker(sess.webgpuHandle);
        }
        const device = sess.webgpuHandle.renderer.backend?.device;
        guardGpuDevice(device);
        res = await sess.wgBaker.bakeNodeMaterialMeshes(grp.meshes, grp.material, bakeOpts, grp.materialId);
        await assertNoGpuErrors(device, `the bake of material "${grp.material.name || grp.materialId}"`);
      } else {
        if (!sess.glBaker || sess.glBaker.renderer?.getContext?.()?.isContextLost?.()) {
          if (sess.ownedGlRenderer) {
            try { sess.ownedGlRenderer.dispose(); } catch {}
            sess.ownedGlRenderer = null;
          }
          sess.glBaker = null;
          const liveGl = !harness.isWebGpu && harness.renderer && typeof harness.renderer.getContext === "function" && !harness.renderer.getContext().isContextLost() ? harness.renderer : null;
          if (liveGl) sess.glBaker = new WebGl2Baker(liveGl);
          else {
            const c = document.createElement("canvas"); c.width = Math.min(bakeDim, 512); c.height = Math.min(bakeDim, 512);
            sess.ownedGlRenderer = new THREE.WebGLRenderer({ canvas: c, antialias: false, alpha: true, preserveDrawingBuffer: true });
            sess.ownedGlRenderer.__t2aCaptureRenderer = true;
            sess.glBaker = new WebGl2Baker(sess.ownedGlRenderer);
          }
        }
        res = await sess.glBaker.bakeMaterialMeshes(grp.meshes, grp.material, bakeOpts, grp.materialId);
      }
    } finally {
      if (harness.renderer) harness.renderer.__t2aCaptureRenderer = prevCap;
    }

    return finalizeBakeResult(res, { downsample, skipJfa, uploadBase, index });
  },

  disposeBakeGroups() { disposeCurrentBakeSession(); },
};
