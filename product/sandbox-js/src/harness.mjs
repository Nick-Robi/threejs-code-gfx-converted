import { THREE, THREE_WEBGPU } from "./vendor_refs.mjs";
import {
  realFetch,
  realGetContext,
  realImageSrcDesc,
  realPerformanceNow,
  realRequestAdapter,
  realSetTimeout,
} from "./clock.mjs";
import { assertNoGpuErrors, guardGpuDevice } from "./gpu_guard.mjs";
import { extractHarnessSceneSnapshot, refreshSceneTextures } from "./snapshot.mjs";
import { meshRenderer, withMeshChannels } from "./geometry_channels.mjs";

export function installHarness(rawConfig) {
  const config = Object.assign(
    {
      seed: 1337, freezeTimeSec: 0, freezeFrameIndex: 0, settleFrames: 3, quietWindowMs: 60,
      timeoutMs: 30000, width: 512, height: 512, preferredBackend: "webgl2", usesWebgpuTsl: false,
    },
    rawConfig || {},
  );

  let prngState = (config.seed >>> 0) || 1;
  Math.random = function deterministicRandom() {
    prngState = (prngState + 0x6d2b79f5) >>> 0;
    let t = Math.imul(prngState ^ (prngState >>> 15), 1 | prngState);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };

  let virtualMs = 0;
  const baseEpoch = 1700000000000;
  performance.now = () => virtualMs;
  Date.now = () => baseEpoch + Math.floor(virtualMs);

  let nextRafId = 1;
  const rafQueue = new Map();
  window.requestAnimationFrame = (cb) => {
    const id = nextRafId++;
    if (typeof cb === "function") rafQueue.set(id, cb);
    return id;
  };
  window.cancelAnimationFrame = (id) => { rafQueue.delete(id); };

  HTMLCanvasElement.prototype.getContext = function patchedGetContext(kind, attrs) {
    if (kind === "webgl2" || kind === "webgl" || kind === "experimental-webgl") {
      return realGetContext.call(this, kind, Object.assign({}, attrs || {}, { preserveDrawingBuffer: true }));
    }
    return realGetContext.call(this, kind, attrs);
  };

  if (realRequestAdapter && navigator.gpu) {
    navigator.gpu.requestAdapter = async (opts) => {
      let adapter = null;
      try { adapter = await realRequestAdapter(opts); } catch { adapter = null; }
      return adapter || realRequestAdapter(Object.assign({}, opts || {}, { forceFallbackAdapter: true }));
    };
  }

  let resolveReady, rejectReady;
  const readyPromise = new Promise((res, rej) => { resolveReady = res; rejectReady = rej; });

  const h = {
    config, THREE: null, THREE_WEBGPU: null, scene: null, camera: null, renderer: null, r3fState: null,
    isWebGpu: false, loadingManagerPending: 0, pendingNetworkCount: 0, suspensePendingCount: 0,
    renderCalls: 0, lastDrawCalls: 0, lastTriangles: 0, steppedFrames: 0,
    lastDomMutationRealMs: realPerformanceNow(), nodeMap: new Map(), assetNodeIds: [], excludedNodeIds: [],
    readyPromise, fatalError: null, userUpdateFn: null, _r3fResolvers: [],
  };

  const attachedManagers = new WeakSet();
  h.attachLoadingManager = (mgr) => {
    if (!mgr || attachedManagers.has(mgr)) return;
    attachedManagers.add(mgr);
    if (typeof mgr.itemStart === "function") {
      const orig = mgr.itemStart.bind(mgr);
      mgr.itemStart = (url) => { h.loadingManagerPending += 1; return orig(url); };
    }
    if (typeof mgr.itemEnd === "function") {
      const orig = mgr.itemEnd.bind(mgr);
      mgr.itemEnd = (url) => { h.loadingManagerPending = Math.max(0, h.loadingManagerPending - 1); return orig(url); };
    }
  };

  if (realFetch) {
    window.fetch = (...args) => {
      h.pendingNetworkCount += 1;
      return realFetch(...args).finally(() => { h.pendingNetworkCount = Math.max(0, h.pendingNetworkCount - 1); });
    };
  }

  if (realImageSrcDesc && realImageSrcDesc.set && realImageSrcDesc.get) {
    Object.defineProperty(HTMLImageElement.prototype, "src", {
      configurable: true, enumerable: true,
      get() { return realImageSrcDesc.get.call(this); },
      set(val) {
        if (val && typeof val === "string" && !val.startsWith("data:")) {
          h.pendingNetworkCount += 1;
          let done = false;
          const finish = () => { if (!done) { done = true; h.pendingNetworkCount = Math.max(0, h.pendingNetworkCount - 1); } };
          this.addEventListener("load", finish, { once: true });
          this.addEventListener("error", finish, { once: true });
        }
        realImageSrcDesc.set.call(this, val);
      },
    });
  }

  const domObs = new MutationObserver(() => { h.lastDomMutationRealMs = realPerformanceNow(); });
  if (document.body) domObs.observe(document.body, { childList: true, subtree: true, attributes: true });

  h.recordCapturedScene = (scene, camera, renderer, isWg) => {
    if (scene && scene.isObject3D) h.scene = scene;
    if (camera && camera.isCamera) h.camera = camera;
    if (renderer) h.renderer = renderer;
    if (typeof isWg === "boolean") h.isWebGpu = isWg;
  };

  const attachedRenderers = new WeakSet();
  h.attachWebGLRenderer = (r) => {
    if (!r || attachedRenderers.has(r) || typeof r.render !== "function") return;
    attachedRenderers.add(r);
    const orig = meshRenderer(r.render).bind(r);
    r.render = function patchedRender(sc, cam) {
      const res = orig(sc, cam);
      h.renderCalls += 1;
      if (!r.__t2aCaptureRenderer) {
        const isWg = !!(r.backend && r.backend.isWebGPUBackend) || !!r.isWebGPURenderer;
        h.recordCapturedScene(sc, cam, r, isWg);
        if (r.info && r.info.render) {
          h.lastDrawCalls = Math.max(h.lastDrawCalls, r.info.render.calls || 0);
          h.lastTriangles = Math.max(h.lastTriangles, r.info.render.triangles || 0);
        }
      }
      return res;
    };
  };

  if (typeof EventTarget === "function" && !globalThis.__THREE_DEVTOOLS__) {
    const dt = new EventTarget();
    dt.addEventListener("observe", (ev) => {
      const det = ev && ev.detail;
      if (det && (det.isWebGLRenderer || det.isWebGPURenderer)) globalThis.__T2A_HARNESS__?.attachWebGLRenderer(det);
    });
    globalThis.__THREE_DEVTOOLS__ = dt;
  }

  h.registerThree = (ns) => {
    h.THREE = ns;
    if (ns.DefaultLoadingManager) h.attachLoadingManager(ns.DefaultLoadingManager);
    const proto = ns.WebGLRenderer?.prototype;
    if (proto && !proto.__t2aOrigRender && typeof proto.render === "function") {
      const orig = meshRenderer(proto.render);
      proto.__t2aOrigRender = proto.render;
      proto.render = function patchedProtoRender(sc, cam) {
        const res = orig.call(this, sc, cam);
        const cur = globalThis.__T2A_HARNESS__;
        if (cur) {
          cur.renderCalls += 1;
          if (!this.__t2aCaptureRenderer) {
            cur.recordCapturedScene(sc, cam, this, false);
            if (this.info && this.info.render) {
              cur.lastDrawCalls = Math.max(cur.lastDrawCalls, this.info.render.calls || 0);
              cur.lastTriangles = Math.max(cur.lastTriangles, this.info.render.triangles || 0);
            }
          }
        }
        return res;
      };
    }
  };

  h.registerWebGpu = (ns) => {
    h.THREE_WEBGPU = ns;
    if (!h.THREE) h.THREE = ns;
    if (ns.DefaultLoadingManager) h.attachLoadingManager(ns.DefaultLoadingManager);
    const proto = ns.WebGPURenderer?.prototype;
    if (proto && !proto.__t2aPatched) {
      proto.__t2aPatched = true;
      const init = proto.init;
      proto.init = async function patchedInit(...args) {
        const result = await init.apply(this, args);
        guardGpuDevice(this.backend?.device);
        return result;
      };
      const getOffscreenRt = (ren) => {
        if (!ren.__t2aOffscreenRt) ren.__t2aOffscreenRt = new ns.RenderTarget(16, 16);
        return ren.__t2aOffscreenRt;
      };
      if (typeof proto.render === "function") {
        const orig = meshRenderer(proto.render);
        proto.render = function patchedWgRender(sc, cam) {
          // WHY(platform): Chromium headless SwiftShader WebGPU swapchain presents destroy the device and break CanvasTexture uploads.
          const redirect = !!(this.backend?.isWebGPUBackend && !this.__t2aCaptureRenderer && this.getRenderTarget() === null);
          let res;
          if (redirect) {
            this.setRenderTarget(getOffscreenRt(this));
            try { res = orig.call(this, sc, cam); } finally { this.setRenderTarget(null); }
          } else {
            res = orig.call(this, sc, cam);
          }
          const cur = globalThis.__T2A_HARNESS__;
          if (cur) {
            cur.renderCalls += 1;
            if (!this.__t2aCaptureRenderer) cur.recordCapturedScene(sc, cam, this, !!(this.backend && this.backend.isWebGPUBackend) || !!this.isWebGPURenderer);
          }
          return res;
        };
      }
      if (typeof proto.renderAsync === "function") {
        const orig = meshRenderer(proto.renderAsync);
        proto.renderAsync = async function patchedWgRenderAsync(sc, cam) {
          const redirect = !!(this.backend?.isWebGPUBackend && !this.__t2aCaptureRenderer && this.getRenderTarget() === null);
          let res;
          if (redirect) {
            this.setRenderTarget(getOffscreenRt(this));
            try { res = await orig.call(this, sc, cam); } finally { this.setRenderTarget(null); }
          } else {
            res = await orig.call(this, sc, cam);
          }
          const cur = globalThis.__T2A_HARNESS__;
          if (cur) {
            cur.renderCalls += 1;
            if (!this.__t2aCaptureRenderer) cur.recordCapturedScene(sc, cam, this, !!(this.backend && this.backend.isWebGPUBackend) || !!this.isWebGPURenderer);
          }
          return res;
        };
      }
    }
  };

  h.registerR3fState = (state) => {
    h.r3fState = state;
    if (typeof state.setFrameloop === "function") state.setFrameloop("never");
    h.recordCapturedScene(state.scene, state.camera, state.gl, !!(state.gl && state.gl.isWebGPURenderer));
    while (h._r3fResolvers.length > 0) h._r3fResolvers.shift()(state);
  };

  h.waitForR3fMount = () =>
    h.r3fState
      ? Promise.resolve(h.r3fState)
      : new Promise((res, rej) => {
          const timer = realSetTimeout(() => rej(new Error("Timed out waiting for R3F Canvas mount.")), Math.min(config.timeoutMs, 15000));
          h._r3fResolvers.push((st) => { clearTimeout(timer); res(st); });
        });

  h.createHostWebGLRenderer = (w, ht) => {
    const ns = h.THREE || THREE;
    const canvas = document.createElement("canvas"); canvas.width = w; canvas.height = ht;
    (document.getElementById("t2a-root") || document.body).appendChild(canvas);
    const r = new ns.WebGLRenderer({ canvas, antialias: true, alpha: true, preserveDrawingBuffer: true });
    r.setPixelRatio(1); r.setSize(w, ht, false);
    return r;
  };

  h.createHostWebGpuRenderer = async (w, ht) => {
    const ns = h.THREE_WEBGPU || THREE_WEBGPU;
    if (!ns || !ns.WebGPURenderer || !navigator.gpu) return h.createHostWebGLRenderer(w, ht);
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) return h.createHostWebGLRenderer(w, ht);
    const lim = adapter.limits ?? {};
    const reqLimits = {};
    if ((lim.maxColorAttachmentBytesPerSample ?? 32) > 32) reqLimits.maxColorAttachmentBytesPerSample = Math.min(128, lim.maxColorAttachmentBytesPerSample);
    if ((lim.maxTextureDimension2D ?? 8192) > 8192) reqLimits.maxTextureDimension2D = Math.min(16384, lim.maxTextureDimension2D);
    if ((lim.maxBufferSize ?? 268435456) > 268435456) reqLimits.maxBufferSize = Math.min(2147483648, lim.maxBufferSize);
    if ((lim.maxStorageBufferBindingSize ?? 134217728) > 134217728) reqLimits.maxStorageBufferBindingSize = Math.min(1073741824, lim.maxStorageBufferBindingSize);
    let device = null;
    try { device = await adapter.requestDevice(Object.keys(reqLimits).length > 0 ? { requiredLimits: reqLimits } : undefined); }
    catch { try { device = await adapter.requestDevice(); } catch { return h.createHostWebGLRenderer(w, ht); } }
    const canvas = document.createElement("canvas"); canvas.width = w; canvas.height = ht;
    (document.getElementById("t2a-root") || document.body).appendChild(canvas);
    const r = new ns.WebGPURenderer({ canvas, device, antialias: false, alpha: true });
    r.setPixelRatio(1); r.setSize(w, ht, false);
    await r.init();
    return r;
  };

  const sleep = (ms) => new Promise((res) => realSetTimeout(res, ms));
  h.stepVirtualFrame = (dtMs) => {
    virtualMs += dtMs; h.steppedFrames += 1;
    for (const id of Array.from(rafQueue.keys())) {
      const callback = rafQueue.get(id);
      if (!callback) continue;
      rafQueue.delete(id);
      callback(virtualMs);
    }
    if (h.r3fState && typeof h.r3fState.advance === "function") h.r3fState.advance(virtualMs, true);
    if (typeof h.userUpdateFn === "function") h.userUpdateFn(virtualMs / 1000, dtMs / 1000);
  };

  h.finishReadyAndFreeze = async () => {
    const deadline = realPerformanceNow() + config.timeoutMs;
    if (document.fonts && document.fonts.ready) await Promise.race([document.fonts.ready, sleep(1500)]);
    const frameMs = 1000 / 60;
    const targetMs = Math.max((config.freezeFrameIndex || 0) * frameMs, (config.freezeTimeSec || 0) * 1000);
    const targetFrames = Math.max(config.freezeFrameIndex || 0, Math.round(targetMs / frameMs));
    const stepCount = Math.min(targetFrames, 600);
    let frames = 0;
    const checkDeadline = () => {
      if (realPerformanceNow() >= deadline) {
        throw new Error("Scene freeze timed out: frames=" + frames + "/" + stepCount +
          ", loading=" + h.loadingManagerPending + ", network=" + h.pendingNetworkCount +
          ", suspense=" + h.suspensePendingCount + ", scene=" + !!h.scene);
      }
    };
    const waitForQuiet = async () => {
      for (;;) {
        checkDeadline();
        if (!h.loadingManagerPending && !h.pendingNetworkCount && !h.suspensePendingCount &&
            realPerformanceNow() - h.lastDomMutationRealMs >= config.quietWindowMs) return;
        await sleep(15);
      }
    };
    checkDeadline();
    if (targetFrames > 600) virtualMs = Math.max(0, targetMs - stepCount * frameMs);
    if (stepCount === 0) h.stepVirtualFrame(0);
    else {
      while (frames < stepCount) {
        checkDeadline();
        h.stepVirtualFrame(frameMs);
        frames++;
        if (frames % 15 === 0) await sleep(0);
      }
    }
    const sceneDeadline = Math.min(deadline, realPerformanceNow() + 5000);
    while (!h.scene && realPerformanceNow() < sceneDeadline) {
      if (rafQueue.size > 0) h.stepVirtualFrame(0);
      await sleep(15);
    }
    await waitForQuiet();
    if (!h.scene) throw new Error("Sandbox did not produce or render a Three.js Scene.");
    const settle = Math.max(2, config.settleFrames || 3);
    for (let i = 0; i < settle; i += 1) {
      checkDeadline();
      h.stepVirtualFrame(0);
      await sleep(0);
    }
    await waitForQuiet();
    if (h.scene && h.camera && h.renderer) {
      if (h.isWebGpu && typeof h.renderer.init === "function") await h.renderer.init();
      else if (!h.isWebGpu && typeof h.renderer.getContext === "function" && h.renderer.getContext().isContextLost()) {
        await sleep(200);
        const recovered = h.createHostWebGLRenderer(config.width, config.height);
        h.attachWebGLRenderer(recovered); h.renderer = recovered;
        refreshSceneTextures(h.scene);
      }
      await withMeshChannels(h.scene, () => h.renderer.render(h.scene, h.camera));
      if (h.isWebGpu) await assertNoGpuErrors(h.renderer.backend?.device, "the source scene");
    }
    await waitForQuiet();
    resolveReady({ ok: true });
  };

  h.reportFatal = (err) => {
    h.fatalError = err instanceof Error ? err.stack || err.message : String(err);
    rejectReady(err instanceof Error ? err : new Error(String(err)));
  };
  h.extractSceneSnapshot = () => extractHarnessSceneSnapshot(h, virtualMs);
  h.setStudioClassification = (assetIds, exclIds) => {
    h.assetNodeIds = Array.isArray(assetIds) ? assetIds.slice() : [];
    h.excludedNodeIds = Array.isArray(exclIds) ? exclIds.slice() : [];
  };
  h.refreshSceneTextures = refreshSceneTextures;

  h.registerThree(THREE);
  h.registerWebGpu(THREE_WEBGPU);
  globalThis.__T2A_HARNESS__ = h;
  return h;
}
