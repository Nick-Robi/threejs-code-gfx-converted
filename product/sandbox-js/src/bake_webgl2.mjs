import { THREE } from "./vendor_refs.mjs";
import { realPerformanceNow } from "./clock.mjs";
import {
  BAKE_DEFAULTS,
  boostTexturesForBake,
  collectShaderDiagnostics,
  detectCustomShaderIsSrgb,
  detectExtraExtensionChannels,
  extractAlphaMetadata,
  extractKhrExtensions,
  extractMaterialFactors,
  hasSourceUvTransform,
} from "./material_meta.mjs";
import {
  MAX_RAW_AOV_TEXELS,
  WebGlJfa,
  accumulateChannelStrip,
  accumulateCoverageStrip,
  computeAlignedStripRows,
  fillConstantRgba,
} from "./jfa_ao.mjs";
import { applyOptionalAoToOrm } from "./ao_bvh.mjs";
import { classifyCategory, createPatchedBakeMaterial, usesDirectFragColor } from "./bake_webgl2_shaders.mjs";

const EXTRA_CHANNEL_CODES = {
  clearcoat: 5, clearcoatNormal: 6, transmission: 7, sheen: 8, iridescence: 9, anisotropy: 10, specular: 11,
};
const EXTRA_FALLBACKS = {
  clearcoat: [0, 0, 0, 1], clearcoatNormal: [0.5, 0.5, 1, 1], transmission: [0, 0, 0, 1],
  sheen: [0, 0, 0, 1], iridescence: [0, 0, 0, 1], anisotropy: [0.5, 0.5, 0, 1], specular: [1, 1, 1, 1],
};

export function createBakeCamera() {
  const cam = new THREE.PerspectiveCamera(50, 1, 0.01, 100);
  cam.matrixAutoUpdate = false;
  cam.matrixWorld.makeTranslation(0, 1, 3);
  cam.matrixWorldInverse.identity();
  cam.projectionMatrix.identity();
  cam.projectionMatrixInverse.identity();
  return cam;
}

export function buildBakeScene(meshes, material) {
  const scene = new THREE.Scene();
  const bakeMeshes = [], disposableGeos = [];
  for (const m of meshes) {
    m.updateMatrixWorld(true);
    let geo = m.geometry;
    if (!geo.getAttribute("aBakeUv") || !geo.getAttribute("aBakeTangent")) {
      geo = geo.clone();
      const vCount = geo.getAttribute("position")?.count ?? 0;
      if (!geo.getAttribute("aBakeUv")) {
        const uv = geo.getAttribute("uv");
        if (uv) geo.setAttribute("aBakeUv", uv.clone());
        else geo.setAttribute("aBakeUv", new THREE.BufferAttribute(new Float32Array(vCount * 2), 2));
      }
      if (!geo.getAttribute("aBakeTangent")) {
        const t = new Float32Array(vCount * 4);
        for (let i = 0; i < vCount; i += 1) t[i * 4 + 3] = 1;
        geo.setAttribute("aBakeTangent", new THREE.BufferAttribute(t, 4));
      }
      disposableGeos.push(geo);
    }
    let mesh;
    if (m instanceof THREE.InstancedMesh) {
      mesh = new THREE.InstancedMesh(geo, material, m.count);
      mesh.instanceMatrix.copy(m.instanceMatrix);
      if (m.instanceColor) mesh.instanceColor = new THREE.InstancedBufferAttribute(new Float32Array(m.instanceColor.array), m.instanceColor.itemSize);
    } else {
      mesh = new THREE.Mesh(geo, material);
    }
    mesh.matrixAutoUpdate = false; mesh.matrix.copy(m.matrixWorld); mesh.matrixWorld.copy(m.matrixWorld); mesh.frustumCulled = false;
    scene.add(mesh); bakeMeshes.push(mesh);
  }
  return { scene, bakeMeshes, disposableGeos };
}

export function finalizeBakePayload(p) {
  const { alphaMode, alphaCutoff } = extractAlphaMetadata(p.sourceMaterial);
  const { extensions, dispersion } = extractKhrExtensions(p.sourceMaterial, p.isUnlit);
  const factors = extractMaterialFactors(p.sourceMaterial);
  return {
    materialId: p.materialId, materialName: p.sourceMaterial.name || p.sourceMaterial.type,
    sourceMaterialType: p.sourceMaterial.userData?.sourceMaterialType || p.sourceMaterial.type, rendererPath: p.rendererPath,
    width: p.resolution, height: p.resolution, bakeWidth: p.bakeWidth, bakeHeight: p.bakeHeight,
    ssaaFactor: p.ssaaFactor, originBottomLeft: p.originBottomLeft, usedMrt: p.usedMrt,
    jfaPasses: p.jfaPasses, baseColorIsSrgb: !!p.baseColorIsSrgb,
    baseColor: p.baseColor, normal: p.normal, orm: p.orm, emissive: p.emissive, coverage: p.coverage,
    extraChannels: p.extraChannels || {}, alphaMode, alphaCutoff,
    doubleSided: p.sourceMaterial.side === THREE.DoubleSide,
    usesVertexColors: !!p.sourceMaterial.vertexColors,
    usesSourceUvTransform: hasSourceUvTransform(p.sourceMaterial),
    baseColorFactor: factors.baseColorFactor, metallicFactor: factors.metallicFactor,
    roughnessFactor: factors.roughnessFactor, emissiveFactor: factors.emissiveFactor,
    extensions, dispersion, diagnostics: collectShaderDiagnostics(p.sourceMaterial, p.options.sourceCode),
    bakeDurationMs: Math.max(0, p.bakeDurationMs), jfaDurationMs: Math.max(0, p.jfaDurationMs), aoDurationMs: Math.max(0, p.aoDurationMs),
  };
}

function makeCoverageMaterial() {
  return new THREE.ShaderMaterial({
    vertexShader: `attribute vec2 aBakeUv;\nvoid main() { gl_Position = vec4(aBakeUv * 2.0 - 1.0, 0.0, 1.0); }`,
    fragmentShader: `void main() { gl_FragColor = vec4(1.0, 1.0, 1.0, 1.0); }`,
    side: THREE.DoubleSide, depthTest: false, depthWrite: false, transparent: false, blending: THREE.NoBlending,
  });
}

function makeMrt5(w, h) {
  const rt = new THREE.WebGLRenderTarget(w, h, { count: 5, format: THREE.RGBAFormat, type: THREE.FloatType, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter, depthBuffer: false, stencilBuffer: false, samples: 0, generateMipmaps: false });
  const specs = [["baseColor", THREE.FloatType], ["normal", THREE.HalfFloatType], ["orm", THREE.UnsignedByteType], ["emissive", THREE.HalfFloatType], ["coverage", THREE.UnsignedByteType]];
  for (let i = 0; i < specs.length; i += 1) if (rt.textures[i]) { rt.textures[i].name = specs[i][0]; rt.textures[i].type = specs[i][1]; }
  return rt;
}

function makeSingleRt(w, h) {
  return new THREE.WebGLRenderTarget(w, h, { format: THREE.RGBAFormat, type: THREE.FloatType, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter, depthBuffer: false, stencilBuffer: false, samples: 0, generateMipmaps: false });
}

export class WebGl2Baker {
  constructor(renderer) {
    this.renderer = renderer;
    const gl = renderer.getContext();
    this.supportsMrt5 = Number(gl.getParameter(gl.MAX_DRAW_BUFFERS) ?? 1) >= 5 && !!gl.getExtension("EXT_color_buffer_float");
    this.maxAnisotropy = typeof renderer.capabilities?.getMaxAnisotropy === "function" ? renderer.capabilities.getMaxAnisotropy() : 1;
  }

  bakeMaterialMeshes(meshes, material, opts = {}, materialId = material.uuid) {
    const t0 = realPerformanceNow();
    const resolution = opts.resolution ?? BAKE_DEFAULTS.resolution;
    const ssaaFactor = opts.ssaaFactor ?? BAKE_DEFAULTS.ssaaFactor;
    const w = resolution * ssaaFactor, h = resolution * ssaaFactor;
    const cat = classifyCategory(material);
    const isUnlit = cat === "custom-shader" || cat === "unlit-builtin";
    const extraNames = cat === "pbr-standard" ? detectExtraExtensionChannels(material) : [];
    const useMrt = this.supportsMrt5 && !opts.forceMultipass && cat !== "custom-shader" && !usesDirectFragColor(material);
    const chanUniform = { value: 0 };
    const restoreTex = boostTexturesForBake(material, this.maxAnisotropy);
    const bakeMat = createPatchedBakeMaterial(material, cat, useMrt, chanUniform);
    const extraMat = extraNames.length > 0 && useMrt ? createPatchedBakeMaterial(material, cat, false, chanUniform) : null;
    const { scene, bakeMeshes, disposableGeos } = buildBakeScene(meshes, bakeMat);
    const cam = createBakeCamera();

    const prevRt = this.renderer.getRenderTarget(), prevTm = this.renderer.toneMapping;
    const prevCs = this.renderer.outputColorSpace, prevAc = this.renderer.autoClear;
    const prevCol = new THREE.Color(); this.renderer.getClearColor(prevCol);
    const prevAlpha = this.renderer.getClearAlpha();
    this.renderer.toneMapping = THREE.NoToneMapping;
    this.renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    this.renderer.autoClear = false;
    this.renderer.setClearColor(0, 0);

    const skipJfa = !!opts.skipJfa;
    const jfa = new WebGlJfa(w, h, skipJfa);
    let mrtRt = null, covMat = null;
    const singleRts = [], extraRts = new Map();
    try {
      let baseTex, normTex = null, ormTex = null, emitTex = null, covTex;
      if (useMrt) {
        mrtRt = makeMrt5(w, h);
        this.renderer.setRenderTarget(mrtRt); this.renderer.clear(true, false, false);
        this.renderer.render(scene, cam);
        [baseTex, normTex, ormTex, emitTex, covTex] = mrtRt.textures;
      } else if (cat === "custom-shader") {
        const bRt = makeSingleRt(w, h), cRt = makeSingleRt(w, h);
        singleRts.push(bRt, cRt);
        this.renderer.setRenderTarget(bRt); this.renderer.clear(true, false, false);
        this.renderer.render(scene, cam);
        covMat = makeCoverageMaterial(); scene.overrideMaterial = covMat;
        this.renderer.setRenderTarget(cRt); this.renderer.clear(true, false, false);
        this.renderer.render(scene, cam);
        scene.overrideMaterial = null;
        baseTex = bRt.texture; covTex = cRt.texture;
      } else {
        for (let ch = 0; ch < 5; ch += 1) {
          const rt = makeSingleRt(w, h); singleRts.push(rt);
          chanUniform.value = ch;
          this.renderer.setRenderTarget(rt); this.renderer.clear(true, false, false);
          this.renderer.render(scene, cam);
        }
        [baseTex, normTex, ormTex, emitTex, covTex] = singleRts.map((r) => r.texture);
      }

      if (extraNames.length > 0) {
        if (extraMat) for (const bm of bakeMeshes) bm.material = extraMat;
        for (const name of extraNames) {
          const rt = makeSingleRt(w, h); extraRts.set(name, rt);
          chanUniform.value = EXTRA_CHANNEL_CODES[name];
          this.renderer.setRenderTarget(rt); this.renderer.clear(true, false, false);
          this.renderer.render(scene, cam);
        }
      }

      const tBakeEnd = realPerformanceNow();
      const streamDs = skipJfa && ssaaFactor > 1 && w * h > MAX_RAW_AOV_TEXELS;
      const outBakeW = streamDs ? resolution : w, outBakeH = streamDs ? resolution : h;
      const px = outBakeW * outBakeH;
      let baseColor, normal, orm, emissive, coverage, jfaPasses = 0;
      const extraChannels = {};
      if (streamDs) {
        const stepRows = computeAlignedStripRows(w, h, ssaaFactor);
        const covMask = new Uint8Array(w * h);
        coverage = new Float32Array(px * 4);
        const stripF32 = new Float32Array(w * stepRows * 4);
        const stripU8 = mrtRt ? new Uint8Array(w * stepRows * 4) : null;
        for (let y0 = 0; y0 < h; y0 += stepRows) {
          const rows = Math.min(stepRows, h - y0);
          if (mrtRt && stripU8) {
            this.renderer.readRenderTargetPixels(mrtRt, 0, y0, w, rows, stripU8, undefined, 4);
            const n = w * rows * 4;
            for (let i = 0; i < n; i += 1) stripF32[i] = (stripU8[i] ?? 0) / 255;
          } else {
            this.renderer.readRenderTargetPixels(singleRts[singleRts.length - 1], 0, y0, w, rows, stripF32);
          }
          accumulateCoverageStrip(stripF32, w, y0, rows, ssaaFactor, covMask, coverage);
        }
        const readGlTexDs = (tex, isNorm = false) => {
          const out = new Float32Array(px * 4);
          const rt = this.renderer.getRenderTarget(), tm = this.renderer.toneMapping, ac = this.renderer.autoClear;
          this.renderer.toneMapping = THREE.NoToneMapping; this.renderer.autoClear = false;
          try {
            jfa.copyMat.uniforms.uSourceTex.value = tex; jfa.quad.material = jfa.copyMat;
            this.renderer.setRenderTarget(jfa.resolveTarget); this.renderer.render(jfa.scene, jfa.camera);
            for (let y0 = 0; y0 < h; y0 += stepRows) {
              const rows = Math.min(stepRows, h - y0);
              this.renderer.readRenderTargetPixels(jfa.resolveTarget, 0, y0, w, rows, stripF32);
              accumulateChannelStrip(stripF32, w, y0, rows, ssaaFactor, covMask, out, isNorm);
            }
          } finally {
            this.renderer.setRenderTarget(rt); this.renderer.toneMapping = tm; this.renderer.autoClear = ac;
          }
          return out;
        };
        baseColor = readGlTexDs(baseTex, false);
        normal = normTex ? readGlTexDs(normTex, true) : fillConstantRgba(px, [0.5, 0.5, 1, 1]);
        orm = ormTex ? readGlTexDs(ormTex, false) : fillConstantRgba(px, [1, 1, 0, 1]);
        emissive = emitTex ? readGlTexDs(emitTex, false) : fillConstantRgba(px, [0, 0, 0, 1]);
        for (const [name, rt] of extraRts.entries()) extraChannels[name] = readGlTexDs(rt.texture, name === "clearcoatNormal");
      } else if (skipJfa) {
        baseColor = jfa.readTextureToFloatArray(this.renderer, baseTex);
        normal = normTex ? jfa.readTextureToFloatArray(this.renderer, normTex) : fillConstantRgba(px, [0.5, 0.5, 1, 1]);
        orm = ormTex ? jfa.readTextureToFloatArray(this.renderer, ormTex) : fillConstantRgba(px, [1, 1, 0, 1]);
        emissive = emitTex ? jfa.readTextureToFloatArray(this.renderer, emitTex) : fillConstantRgba(px, [0, 0, 0, 1]);
        for (const [name, rt] of extraRts.entries()) extraChannels[name] = jfa.readTextureToFloatArray(this.renderer, rt.texture);
      } else {
        jfa.computeSeedMap(this.renderer, covTex);
        baseColor = jfa.resolveAovToFloatArray(this.renderer, baseTex, [0, 0, 0, 1]);
        normal = normTex ? jfa.resolveAovToFloatArray(this.renderer, normTex, [0.5, 0.5, 1, 1]) : fillConstantRgba(px, [0.5, 0.5, 1, 1]);
        orm = ormTex ? jfa.resolveAovToFloatArray(this.renderer, ormTex, [1, 1, 0, 1]) : fillConstantRgba(px, [1, 1, 0, 1]);
        emissive = emitTex ? jfa.resolveAovToFloatArray(this.renderer, emitTex, [0, 0, 0, 1]) : fillConstantRgba(px, [0, 0, 0, 1]);
        for (const [name, rt] of extraRts.entries()) extraChannels[name] = jfa.resolveAovToFloatArray(this.renderer, rt.texture, EXTRA_FALLBACKS[name]);
        jfaPasses = jfa.passCount;
      }
      if (!streamDs) {
        if (mrtRt) {
          const u8 = new Uint8Array(px * 4);
          this.renderer.readRenderTargetPixels(mrtRt, 0, 0, w, h, u8, undefined, 4);
          coverage = new Float32Array(px * 4);
          for (let i = 0; i < px * 4; i += 1) coverage[i] = (u8[i] ?? 0) / 255;
        } else {
          coverage = new Float32Array(px * 4);
          this.renderer.readRenderTargetPixels(singleRts[singleRts.length - 1], 0, 0, w, h, coverage);
        }
      }
      const tJfaEnd = realPerformanceNow();
      const aoRes = applyOptionalAoToOrm(bakeMeshes, orm, outBakeW, outBakeH, true, opts);
      return Object.assign(finalizeBakePayload({
        materialId, sourceMaterial: material, isUnlit,
        rendererPath: isUnlit ? "unlit" : "webgl2-mrt",
        resolution, bakeWidth: outBakeW, bakeHeight: outBakeH, ssaaFactor, originBottomLeft: true,
        usedMrt: useMrt, jfaPasses,
        baseColorIsSrgb: cat === "custom-shader" && detectCustomShaderIsSrgb(material),
        baseColor, normal, orm: aoRes.orm, emissive, coverage, extraChannels,
        bakeDurationMs: tBakeEnd - t0, jfaDurationMs: skipJfa ? 0 : tJfaEnd - tBakeEnd,
        aoDurationMs: aoRes.aoDurationMs, options: opts,
      }), { preDownsampled: streamDs });
    } finally {
      restoreTex(); jfa.dispose(); mrtRt?.dispose();
      for (const rt of singleRts) rt.dispose();
      for (const rt of extraRts.values()) rt.dispose();
      covMat?.dispose(); bakeMat.dispose(); extraMat?.dispose();
      for (const g of disposableGeos) g.dispose();
      this.renderer.setRenderTarget(prevRt); this.renderer.toneMapping = prevTm;
      this.renderer.outputColorSpace = prevCs; this.renderer.autoClear = prevAc;
      this.renderer.setClearColor(prevCol, prevAlpha);
    }
  }
}
