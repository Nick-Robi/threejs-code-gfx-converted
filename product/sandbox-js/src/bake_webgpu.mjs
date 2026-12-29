import { THREE_TSL, THREE_WEBGPU } from "./vendor_refs.mjs";
import { realPerformanceNow } from "./clock.mjs";
import { BAKE_DEFAULTS, boostTexturesForBake, detectExtraExtensionChannels, mappedIridescenceNode, preserveSpecularPhase } from "./material_meta.mjs";
import { applyOptionalAoToOrm } from "./ao_bvh.mjs";
import { buildBakeScene, createBakeCamera, finalizeBakePayload } from "./bake_webgl2.mjs";
import { MAX_RAW_AOV_TEXELS, MAX_TILE_DIM, blitTileRgba, computeUvTileGrid, uvTileScaleBias } from "./jfa_ao.mjs";
import {
  WebGpuJfa,
  makeWgRt,
  readWgChannelDownsampled,
  readWgCoverageDownsampled,
  readWgRtStriped,
} from "./bake_webgpu_jfa.mjs";
import { measureNodeViewDependence } from "./view_rim_probe.mjs";

const EXTRA_FALLBACKS = {
  clearcoat: [0, 0, 0, 1], clearcoatNormal: [0.5, 0.5, 1, 1], transmission: [0, 0, 0, 1],
  sheen: [0, 0, 0, 1], iridescence: [0, 0, 0, 1], anisotropy: [0.5, 0.5, 0, 1], specular: [1, 1, 1, 1],
};

export async function createWebGpuBakeHandle(canvas, width, height) {
  const gpu = globalThis.navigator?.gpu;
  let device, isFallback = false, maxAtt = 4, maxBytes = 32, maxDim = 4096;
  const initDevice = async (adapter) => {
    const lim = adapter.limits ?? {};
    const reqLimits = {};
    if ((lim.maxColorAttachmentBytesPerSample ?? 32) > 32) reqLimits.maxColorAttachmentBytesPerSample = Math.min(128, lim.maxColorAttachmentBytesPerSample);
    if ((lim.maxTextureDimension2D ?? 8192) > 8192) reqLimits.maxTextureDimension2D = Math.min(16384, lim.maxTextureDimension2D);
    if ((lim.maxBufferSize ?? 268435456) > 268435456) reqLimits.maxBufferSize = Math.min(2147483648, lim.maxBufferSize);
    if ((lim.maxStorageBufferBindingSize ?? 134217728) > 134217728) reqLimits.maxStorageBufferBindingSize = Math.min(1073741824, lim.maxStorageBufferBindingSize);
    device = await adapter.requestDevice(Object.keys(reqLimits).length > 0 ? { requiredLimits: reqLimits } : undefined);
    maxAtt = device.limits.maxColorAttachments;
    maxBytes = device.limits.maxColorAttachmentBytesPerSample;
    maxDim = device.limits.maxTextureDimension2D;
  };
  if (gpu) {
    let adapter = await gpu.requestAdapter();
    if (adapter) { try { await initDevice(adapter); } catch { device = undefined; } }
    if (!device) {
      adapter = await gpu.requestAdapter({ forceFallbackAdapter: true });
      if (adapter) { await initDevice(adapter); isFallback = true; }
    }
  }
  const params = { canvas, antialias: false };
  if (device) params.device = device;
  const renderer = new THREE_WEBGPU.WebGPURenderer(params);
  renderer.setPixelRatio(1); renderer.setSize(width, height, false);
  renderer.toneMapping = THREE_WEBGPU.NoToneMapping;
  renderer.outputColorSpace = THREE_WEBGPU.LinearSRGBColorSpace;
  await renderer.init();
  const backendName = renderer.backend?.constructor?.name ?? "UnknownBackend";
  const isWebGpuBackend = renderer.backend?.isWebGPUBackend === true || backendName === "WebGPUBackend";
  return {
    renderer, backendName, isWebGpuBackend, isFallbackAdapter: isFallback,
    maxColorAttachments: maxAtt, maxColorAttachmentBytesPerSample: maxBytes, maxTextureDimension2D: maxDim,
  };
}

function buildTslUvFrame(uvNode, gN) {
  const T = THREE_TSL;
  const dp1 = T.dFdx(T.positionWorld), dp2 = T.dFdy(T.positionWorld);
  const duv1 = T.dFdx(uvNode), duv2 = T.dFdy(uvNode);
  const dp2p = T.cross(dp2, gN), dp1p = T.cross(gN, dp1);
  const rawT = dp2p.mul(duv1.x).add(dp1p.mul(duv2.x));
  const rawB = dp2p.mul(duv1.y).add(dp1p.mul(duv2.y));
  const ok = T.max(T.dot(rawT, rawT), T.dot(rawB, rawB)).greaterThan(1e-10);
  return {
    tVec: T.normalize(T.select(ok, rawT, T.vec3(1, 0, 0))),
    bVec: T.normalize(T.select(ok, rawB, T.vec3(0, 1, 0))),
  };
}

function buildTslBakeFrame(hasBakeTangent, bakeUv) {
  const T = THREE_TSL;
  const gN = T.normalize(T.normalWorldGeometry);
  const uvFrame = buildTslUvFrame(bakeUv, gN);
  if (!hasBakeTangent) return { gN, tVec: uvFrame.tVec, bVec: uvFrame.bVec };
  const bt = T.attribute("aBakeTangent", "vec4");
  const wT = T.vec3(T.modelWorldMatrix.mul(T.vec4(bt.xyz, T.float(0))));
  const projT = wT.sub(gN.mul(T.dot(wT, gN)));
  const ok = T.dot(projT, projT).greaterThan(1e-8);
  const tVec = T.select(ok, T.normalize(projT), uvFrame.tVec);
  const bVec = T.select(ok, T.normalize(T.cross(gN, tVec).mul(bt.w)), uvFrame.bVec);
  return { gN, tVec, bVec };
}

function projectTslNormalToTangent(pertN, frame, hasSourceTangent) {
  const T = THREE_TSL;
  const nDot = T.dot(pertN, frame.gN);
  // WHY(invariant): Back faces with `hasSourceTangent` yield (-T,-B,-N) (negate); without it TangentUtils yields (+T,+B,-N) (reflect across gN).
  const backAligned = hasSourceTangent ? pertN.negate() : pertN.sub(frame.gN.mul(nDot.mul(2)));
  const aligned = T.select(nDot.lessThan(0), backAligned, pertN);
  const enc = T.normalize(T.vec3(T.dot(aligned, frame.tVec), T.dot(aligned, frame.bVec), T.dot(aligned, frame.gN))).mul(0.5).add(0.5);
  return T.vec4(enc.x, enc.y, enc.z, T.float(1));
}

function buildTslAovNodes(mat, hasBakeTangent, hasSourceUv, hasSourceTangent) {
  const T = THREE_TSL;
  const isBasic = mat.isMeshBasicNodeMaterial === true || mat.type === "MeshBasicNodeMaterial";
  const bakeUv = T.attribute("aBakeUv", "vec2");
  const bakeFrame = buildTslBakeFrame(hasBakeTangent, bakeUv);
  const baseColorNode = T.vec4(T.max(T.diffuseColor.rgb, T.vec3(0)), T.clamp(T.diffuseColor.a, T.float(0), T.float(1)));
  const hasNormalDetail = !!(mat.normalNode || mat.normalMap || mat.bumpMap);
  const normalOutNode = !hasNormalDetail || isBasic
    ? T.vec4(0.5, 0.5, 1, 1)
    : projectTslNormalToTangent(T.normalize(T.normalWorld), bakeFrame, hasSourceTangent);

  const aoNode = mat.aoNode ? T.clamp(T.float(mat.aoNode), T.float(0), T.float(1)) : mat.aoMap ? T.clamp(T.materialAO, T.float(0), T.float(1)) : T.float(1);
  const roughNode = isBasic ? T.float(1) : T.clamp(mat.roughnessNode ? T.float(mat.roughnessNode) : T.materialRoughness, T.float(0), T.float(1));
  const metalNode = isBasic ? T.float(0) : T.clamp(mat.metalnessNode ? T.float(mat.metalnessNode) : T.materialMetalness, T.float(0), T.float(1));
  const ormOutNode = T.vec4(aoNode, roughNode, metalNode, T.float(1));
  const emissiveOutNode = isBasic ? T.vec4(0, 0, 0, 1) : T.vec4(T.max(mat.emissiveNode ? T.vec3(mat.emissiveNode) : T.materialEmissive, T.vec3(0)), T.float(1));
  const coverageOutNode = T.vec4(1, 1, 1, 1);

  const extraNodes = {};
  for (const name of detectExtraExtensionChannels(mat)) {
    if (name === "clearcoat") {
      const cc = T.clamp(mat.clearcoatNode ? T.float(mat.clearcoatNode) : T.materialClearcoat, T.float(0), T.float(1));
      const ccr = T.clamp(mat.clearcoatRoughnessNode ? T.float(mat.clearcoatRoughnessNode) : T.materialClearcoatRoughness, T.float(0), T.float(1));
      extraNodes.clearcoat = T.vec4(cc, ccr, T.float(0), T.float(1));
    } else if (name === "clearcoatNormal") {
      const ccn = T.normalize(T.clearcoatNormalView.transformNormalByInverseViewMatrix(T.cameraViewMatrix));
      extraNodes.clearcoatNormal = projectTslNormalToTangent(ccn, bakeFrame, hasSourceTangent);
    } else if (name === "transmission") {
      const tr = T.clamp(mat.transmissionNode ? T.float(mat.transmissionNode) : T.materialTransmission, T.float(0), T.float(1));
      const thickFac = Math.max(1e-4, typeof mat.thickness === "number" && mat.thickness > 0 ? mat.thickness : 1);
      const thRaw = mat.thicknessNode ? T.float(mat.thicknessNode) : T.materialThickness;
      extraNodes.transmission = T.vec4(tr, T.clamp(thRaw.div(T.float(thickFac)), T.float(0), T.float(1)), T.float(0), T.float(1));
    } else if (name === "sheen") {
      const sc = T.max(mat.sheenNode ? T.vec3(mat.sheenNode) : T.materialSheen, T.vec3(0));
      const sr = T.clamp(mat.sheenRoughnessNode ? T.float(mat.sheenRoughnessNode) : T.materialSheenRoughness, T.float(0), T.float(1));
      extraNodes.sheen = T.vec4(sc, sr);
    } else if (name === "iridescence") {
      const strength = mat.iridescenceNode ?? mappedIridescenceNode(mat) ?? T.materialIridescence;
      const ir = T.clamp(T.float(strength), T.float(0), T.float(1));
      const minT = typeof mat.iridescenceThicknessMinimum === "number"
        ? mat.iridescenceThicknessMinimum
        : Number(mat.iridescenceThicknessRange?.[0] ?? 100);
      const maxT = typeof mat.iridescenceThicknessMaximum === "number"
        ? mat.iridescenceThicknessMaximum
        : Number(mat.iridescenceThicknessRange?.[1] ?? 400);
      const it = T.clamp(T.float(mat.iridescenceThicknessNode ?? T.materialIridescenceThickness).sub(T.float(minT)).div(T.float(Math.max(1e-4, maxT - minT))), T.float(0), T.float(1));
      extraNodes.iridescence = T.vec4(ir, it, T.float(0), T.float(1));
    } else if (name === "anisotropy") {
      // WHY(compat): Three.js r187 `materialAnisotropy` is a vec2 encoding map+rotation*strength in source UV tangent space.
      const rawV = mat.anisotropyNode ? T.vec2(mat.anisotropyNode) : T.materialAnisotropy;
      const astr = T.clamp(T.length(rawV), T.float(0), T.float(1));
      const srcDir = T.select(astr.greaterThan(1e-5), rawV.div(astr), T.vec2(1, 0));
      const srcFrame = hasSourceUv ? buildTslUvFrame(T.uv(), bakeFrame.gN) : bakeFrame;
      const anisoW = srcFrame.tVec.mul(srcDir.x).add(srcFrame.bVec.mul(srcDir.y));
      const projV = T.vec2(T.dot(anisoW, bakeFrame.tVec), T.dot(anisoW, bakeFrame.bVec));
      const okP = T.dot(projV, projV).greaterThan(1e-8);
      const dirBake = T.select(okP, T.normalize(projV), T.vec2(1, 0));
      extraNodes.anisotropy = T.vec4(dirBake.mul(0.5).add(0.5), astr, T.float(1));
    } else if (name === "specular") {
      const spc = T.max(mat.specularColorNode ? T.vec3(mat.specularColorNode) : T.materialSpecularColor, T.vec3(0));
      const spi = T.clamp(mat.specularIntensityNode ? T.float(mat.specularIntensityNode) : T.materialSpecularIntensity, T.float(0), T.float(1));
      extraNodes.specular = T.vec4(spc, spi);
    }
  }
  return { bakeUv, isBasic, baseColorNode, normalOutNode, ormOutNode, emissiveOutNode, coverageOutNode, extraNodes };
}

const MAX_MRT_TEXELS = 4096 * 4096;

function cloneForUvRaster(mat, bakeUv, scaleBiasNode = null) {
  const c = mat.clone();
  c.side = THREE_WEBGPU.DoubleSide; c.depthTest = false; c.depthWrite = false;
  c.transparent = false; c.blending = THREE_WEBGPU.NoBlending;
  c.alphaTest = 0; c.alphaTestNode = null; c.positionNode = null;
  // WHY(compat): Three.js `PhysicalLightingModel` allocates `viewportOpaqueMipTexture` and dims `diffuseColor.a` when `lights` is true.
  c.lights = false; c.lightsNode = null; c.backdropNode = null; c.backdropAlphaNode = null;
  const xy = scaleBiasNode ? THREE_TSL.vec2(bakeUv).mul(scaleBiasNode.xy).add(scaleBiasNode.zw) : THREE_TSL.vec2(bakeUv).mul(2).sub(1);
  c.vertexNode = THREE_TSL.vec4(xy, THREE_TSL.float(0), THREE_TSL.float(1));
  return c;
}

export class WebGpuBaker {
  constructor(handle) { this.handle = handle; }
  async bakeNodeMaterialMeshes(meshes, material, opts = {}, materialId = material.uuid) {
    const t0 = realPerformanceNow();
    const resolution = opts.resolution ?? BAKE_DEFAULTS.resolution;
    const ssaaFactor = opts.ssaaFactor ?? BAKE_DEFAULTS.ssaaFactor;
    const w = resolution * ssaaFactor, h = resolution * ssaaFactor;
    const r = this.handle.renderer;
    const hasBakeTangent = meshes.every((m) => !!m.geometry.getAttribute("aBakeTangent"));
    const hasSourceUv = meshes.every((m) => !!m.geometry.getAttribute("uv"));
    const hasSourceTangent = meshes.every((m) => !!m.geometry.getAttribute("tangent"));
    const maxAniso = typeof r.getMaxAnisotropy === "function" ? r.getMaxAnisotropy() : 16;
    const restoreTex = boostTexturesForBake(material, maxAniso);
    const nodes = buildTslAovNodes(material, hasBakeTangent, hasSourceUv, hasSourceTangent);
    const skipJfa = !!opts.skipJfa;
    const streamDs = skipJfa && ssaaFactor > 1 && w * h > MAX_RAW_AOV_TEXELS;
    const originBottomLeft = !this.handle.isWebGpuBackend;
    const useTiling = streamDs && (w > MAX_TILE_DIM || h > MAX_TILE_DIM);
    // WHY(platform): 4K/8K SSAA=2 MRTs (8192^2 RGBA32F = 5.37 GiB) exhaust Windows WDDM VRAM and zero-fill, so tile above 4096^2.
    const canMrt = !useTiling && this.handle.maxColorAttachments >= 5 && this.handle.maxColorAttachmentBytesPerSample >= 80 && !opts.forceMultipass && w * h <= MAX_MRT_TEXELS;
    const { scene, bakeMeshes, disposableGeos } = buildBakeScene(meshes, material);
    const cam = createBakeCamera();

    const prevRt = r.getRenderTarget(), prevTm = r.toneMapping, prevCs = r.outputColorSpace, prevAc = r.autoClear;
    const prevCol = new THREE_WEBGPU.Color(); r.getClearColor(prevCol);
    const prevAlpha = r.getClearAlpha();
    r.toneMapping = THREE_WEBGPU.NoToneMapping; r.outputColorSpace = THREE_WEBGPU.LinearSRGBColorSpace;
    r.autoClear = true; r.setClearColor(0, 0);

    const jfa = skipJfa ? null : new WebGpuJfa(w, h);
    const rts = [], mats = [], extraRts = new Map();
    const onCh = skipJfa && !opts.bakeAo && typeof opts.onChannelReady === "function" ? opts.onChannelReady : null;
    const emitCh = async (key, buf) => {
      if (key === "specular") preserveSpecularPhase(material, buf);
      if (!onCh) return buf;
      await onCh(key, buf);
      return null;
    };
    try {
      let baseColor = null, normal = null, orm = null, emissive = null, coverage = null, jfaPasses = 0, usedMrt = false;
      const extraChannels = {};
      let tBakeEnd = t0;
      if (useTiling) {
        const grid = computeUvTileGrid(w, h, ssaaFactor, MAX_TILE_DIM);
        const sbUniform = THREE_TSL.uniform(new THREE_WEBGPU.Vector4(2, 2, -1, -1));
        const sharedRt = makeWgRt(grid.step, grid.step);
        rts.push(sharedRt);
        const covFull = new Float32Array(resolution * resolution * 4), tileMasks = [];
        const covM = cloneForUvRaster(material, nodes.bakeUv, sbUniform); covM.outputNode = nodes.coverageOutNode;
        for (const bm of bakeMeshes) bm.material = covM;
        for (const sp of grid.specs) {
          if (sharedRt.width !== sp.tileW || sharedRt.height !== sp.tileH) sharedRt.setSize(sp.tileW, sp.tileH);
          const sb = uvTileScaleBias(sp, w, h, originBottomLeft); sbUniform.value.set(sb[0], sb[1], sb[2], sb[3]);
          r.setRenderTarget(sharedRt); await r.renderAsync(scene, cam);
          const covRes = await readWgCoverageDownsampled(r, sharedRt, sp.tileW, sp.tileH, 0, ssaaFactor);
          tileMasks.push(covRes.covMask);
          blitTileRgba(covRes.coverage, sp.outW, sp.outH, covFull, resolution, sp.outX0, sp.outY0);
        }
        covM.dispose();
        coverage = await emitCh("coverage", covFull);
        const bakeTiledCh = async (key, outNode, isNorm = false) => {
          const m = cloneForUvRaster(material, nodes.bakeUv, sbUniform); m.outputNode = outNode;
          for (const bm of bakeMeshes) bm.material = m;
          const full = new Float32Array(resolution * resolution * 4);
          for (let ti = 0; ti < grid.specs.length; ti += 1) {
            const sp = grid.specs[ti];
            if (sharedRt.width !== sp.tileW || sharedRt.height !== sp.tileH) sharedRt.setSize(sp.tileW, sp.tileH);
            const sb = uvTileScaleBias(sp, w, h, originBottomLeft); sbUniform.value.set(sb[0], sb[1], sb[2], sb[3]);
            r.setRenderTarget(sharedRt); await r.renderAsync(scene, cam);
            const tileBuf = await readWgChannelDownsampled(r, sharedRt, sp.tileW, sp.tileH, 0, ssaaFactor, tileMasks[ti], isNorm);
            blitTileRgba(tileBuf, sp.outW, sp.outH, full, resolution, sp.outX0, sp.outY0);
          }
          m.dispose();
          return emitCh(key, full);
        };
        baseColor = await bakeTiledCh("baseColor", nodes.baseColorNode);
        normal = await bakeTiledCh("normal", nodes.normalOutNode, true);
        orm = await bakeTiledCh("orm", nodes.ormOutNode);
        emissive = await bakeTiledCh("emissive", nodes.emissiveOutNode);
        for (const [name, outNode] of Object.entries(nodes.extraNodes)) {
          extraChannels[name] = await bakeTiledCh(name, outNode, name === "clearcoatNormal");
        }
        tBakeEnd = realPerformanceNow();
      } else if (streamDs && !canMrt) {
        const sharedRt = makeWgRt(w, h);
        rts.push(sharedRt);
        const renderPass = async (outNode) => {
          const m = cloneForUvRaster(material, nodes.bakeUv); m.outputNode = outNode;
          for (const bm of bakeMeshes) bm.material = m;
          r.setRenderTarget(sharedRt); await r.renderAsync(scene, cam);
          m.dispose();
        };
        await renderPass(nodes.coverageOutNode);
        const covRes = await readWgCoverageDownsampled(r, sharedRt, w, h, 0, ssaaFactor);
        coverage = await emitCh("coverage", covRes.coverage);
        const bakeCh = async (key, outNode, isNorm = false) => {
          await renderPass(outNode);
          const buf = await readWgChannelDownsampled(r, sharedRt, w, h, 0, ssaaFactor, covRes.covMask, isNorm);
          return emitCh(key, buf);
        };
        baseColor = await bakeCh("baseColor", nodes.baseColorNode);
        normal = await bakeCh("normal", nodes.normalOutNode, true);
        orm = await bakeCh("orm", nodes.ormOutNode);
        emissive = await bakeCh("emissive", nodes.emissiveOutNode);
        for (const [name, outNode] of Object.entries(nodes.extraNodes)) {
          extraChannels[name] = await bakeCh(name, outNode, name === "clearcoatNormal");
        }
        tBakeEnd = realPerformanceNow();
      } else {
        let baseTex, normTex, ormTex, emitTex, covTex, covRt, covIdx = 0;
        if (canMrt) {
          const m = cloneForUvRaster(material, nodes.bakeUv);
          m.mrtNode = THREE_TSL.mrt({ baseColor: nodes.baseColorNode, normal: nodes.normalOutNode, orm: nodes.ormOutNode, emissive: nodes.emissiveOutNode, coverage: nodes.coverageOutNode });
          mats.push(m); for (const bm of bakeMeshes) bm.material = m;
          const rt = makeWgRt(w, h, 5);
          ["baseColor", "normal", "orm", "emissive", "coverage"].forEach((k, i) => { rt.textures[i].name = k; });
          rts.push(rt); r.setRenderTarget(rt); await r.renderAsync(scene, cam);
          [baseTex, normTex, ormTex, emitTex, covTex] = rt.textures;
          covRt = rt; covIdx = 4; usedMrt = true;
        } else {
          for (const outNode of [nodes.baseColorNode, nodes.normalOutNode, nodes.ormOutNode, nodes.emissiveOutNode, nodes.coverageOutNode]) {
            const m = cloneForUvRaster(material, nodes.bakeUv); m.outputNode = outNode; mats.push(m);
            for (const bm of bakeMeshes) bm.material = m;
            const rt = makeWgRt(w, h); rts.push(rt); r.setRenderTarget(rt); await r.renderAsync(scene, cam);
          }
          [baseTex, normTex, ormTex, emitTex, covTex] = rts.map((x) => x.texture);
          covRt = rts[4]; covIdx = 0;
        }
        for (const [name, outNode] of Object.entries(nodes.extraNodes)) {
          const m = cloneForUvRaster(material, nodes.bakeUv); m.outputNode = outNode; mats.push(m);
          for (const bm of bakeMeshes) bm.material = m;
          const rt = makeWgRt(w, h); extraRts.set(name, rt);
          r.setRenderTarget(rt); await r.renderAsync(scene, cam);
        }
        tBakeEnd = realPerformanceNow();
        if (streamDs) {
          const covRes = await readWgCoverageDownsampled(r, covRt, w, h, covIdx, ssaaFactor);
          coverage = await emitCh("coverage", covRes.coverage);
          const readCh = (rt, idx, isNorm = false) => readWgChannelDownsampled(r, rt, w, h, idx, ssaaFactor, covRes.covMask, isNorm);
          baseColor = await emitCh("baseColor", await readCh(rts[0], 0));
          normal = await emitCh("normal", await readCh(rts[0], 1, true));
          orm = await emitCh("orm", await readCh(rts[0], 2));
          emissive = await emitCh("emissive", await readCh(rts[0], 3));
          for (const [name, rt] of extraRts.entries()) {
            extraChannels[name] = await emitCh(name, await readCh(rt, 0, name === "clearcoatNormal"));
          }
        } else if (skipJfa) {
          if (usedMrt) {
            baseColor = await emitCh("baseColor", await readWgRtStriped(r, rts[0], w, h, 0));
            normal = await emitCh("normal", await readWgRtStriped(r, rts[0], w, h, 1));
            orm = await emitCh("orm", await readWgRtStriped(r, rts[0], w, h, 2));
            emissive = await emitCh("emissive", await readWgRtStriped(r, rts[0], w, h, 3));
          } else {
            baseColor = await emitCh("baseColor", await readWgRtStriped(r, rts[0], w, h, 0));
            normal = await emitCh("normal", await readWgRtStriped(r, rts[1], w, h, 0));
            orm = await emitCh("orm", await readWgRtStriped(r, rts[2], w, h, 0));
            emissive = await emitCh("emissive", await readWgRtStriped(r, rts[3], w, h, 0));
          }
          for (const [name, rt] of extraRts.entries()) {
            extraChannels[name] = await emitCh(name, await readWgRtStriped(r, rt, w, h, 0));
          }
          coverage = await emitCh("coverage", await readWgRtStriped(r, covRt, w, h, covIdx));
        } else {
          await jfa.computeSeedMap(r, covTex);
          baseColor = await jfa.resolveAovToFloatArray(r, baseTex, [0, 0, 0, 1]);
          normal = await jfa.resolveAovToFloatArray(r, normTex, [0.5, 0.5, 1, 1]);
          orm = await jfa.resolveAovToFloatArray(r, ormTex, [1, 1, 0, 1]);
          emissive = await jfa.resolveAovToFloatArray(r, emitTex, [0, 0, 0, 1]);
          for (const [name, rt] of extraRts.entries()) {
            const pixels = await jfa.resolveAovToFloatArray(r, rt.texture, EXTRA_FALLBACKS[name]);
            extraChannels[name] = await emitCh(name, pixels);
          }
          jfaPasses = jfa.passCount;
          coverage = await readWgRtStriped(r, covRt, w, h, covIdx);
        }
      }
      const outBakeW = streamDs ? resolution : w, outBakeH = streamDs ? resolution : h;
      const tJfaEnd = realPerformanceNow();
      const aoRes = onCh ? { orm, aoDurationMs: 0 } : applyOptionalAoToOrm(bakeMeshes, orm, outBakeW, outBakeH, originBottomLeft, opts);
      const [covProbe, ...colourProbes] = [nodes.coverageOutNode, nodes.baseColorNode, nodes.emissiveOutNode].map((n) => {
        const m = cloneForUvRaster(material, nodes.bakeUv); m.outputNode = n; mats.push(m); return m;
      });
      const viewRim = await measureNodeViewDependence(r, scene, cam, bakeMeshes, covProbe, colourProbes, makeWgRt, readWgRtStriped);
      return Object.assign(finalizeBakePayload({
        materialId, sourceMaterial: material, isUnlit: nodes.isBasic,
        rendererPath: nodes.isBasic ? "unlit" : "webgpu-tsl",
        resolution, bakeWidth: outBakeW, bakeHeight: outBakeH, ssaaFactor, originBottomLeft,
        usedMrt, jfaPasses, baseColorIsSrgb: false,
        baseColor, normal, orm: aoRes.orm, emissive, coverage, extraChannels,
        bakeDurationMs: tBakeEnd - t0, jfaDurationMs: skipJfa ? 0 : tJfaEnd - tBakeEnd,
        aoDurationMs: aoRes.aoDurationMs, options: opts, viewRim,
      }), { preDownsampled: streamDs, streamedChannels: !!onCh });
    } finally {
      restoreTex(); jfa?.dispose();
      for (const rt of rts) rt.dispose();
      for (const rt of extraRts.values()) rt.dispose();
      for (const m of mats) m.dispose();
      for (const g of disposableGeos) g.dispose();
      r.setRenderTarget(prevRt); r.toneMapping = prevTm; r.outputColorSpace = prevCs;
      r.autoClear = prevAc; r.setClearColor(prevCol, prevAlpha);
    }
  }
}
