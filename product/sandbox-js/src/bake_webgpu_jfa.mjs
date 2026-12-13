import { THREE_TSL, THREE_WEBGPU } from "./vendor_refs.mjs";
import {
  accumulateChannelStrip,
  accumulateCoverageStrip,
  computeAlignedStripRows,
  computeJfaSteps,
} from "./jfa_ao.mjs";

export function toF32(arr) {
  if (arr instanceof Float32Array) return arr;
  const out = new Float32Array(arr.length);
  for (let i = 0; i < arr.length; i += 1) out[i] = arr[i] ?? 0;
  return out;
}

export async function readWgRtStriped(renderer, rt, w, h, attachmentIndex = 0) {
  const out = new Float32Array(w * h * 4);
  const stepRows = computeAlignedStripRows(w, h, 1);
  for (let y0 = 0; y0 < h; y0 += stepRows) {
    const rows = Math.min(stepRows, h - y0);
    const chunk = toF32(await renderer.readRenderTargetPixelsAsync(rt, 0, y0, w, rows, attachmentIndex));
    out.set(chunk.subarray(0, w * rows * 4), y0 * w * 4);
  }
  return out;
}

export async function readWgCoverageDownsampled(renderer, rt, w, h, attachmentIndex, factor) {
  const nw = Math.floor(w / factor), nh = Math.floor(h / factor);
  const covMask = new Uint8Array(w * h), outCov = new Float32Array(nw * nh * 4);
  const stepRows = computeAlignedStripRows(w, h, factor);
  for (let y0 = 0; y0 < h; y0 += stepRows) {
    const rows = Math.min(stepRows, h - y0);
    const chunk = toF32(await renderer.readRenderTargetPixelsAsync(rt, 0, y0, w, rows, attachmentIndex));
    accumulateCoverageStrip(chunk, w, y0, rows, factor, covMask, outCov);
  }
  return { covMask, coverage: outCov };
}

export async function readWgChannelDownsampled(renderer, rt, w, h, attachmentIndex, factor, covMask, isNormal = false) {
  const nw = Math.floor(w / factor), nh = Math.floor(h / factor);
  const out = new Float32Array(nw * nh * 4);
  const stepRows = computeAlignedStripRows(w, h, factor);
  for (let y0 = 0; y0 < h; y0 += stepRows) {
    const rows = Math.min(stepRows, h - y0);
    const chunk = toF32(await renderer.readRenderTargetPixelsAsync(rt, 0, y0, w, rows, attachmentIndex));
    accumulateChannelStrip(chunk, w, y0, rows, factor, covMask, out, isNormal);
  }
  return out;
}

export function makeWgRt(w, h, count = 1) {
  return new THREE_WEBGPU.RenderTarget(w, h, {
    ...(count > 1 ? { count } : {}),
    type: THREE_WEBGPU.FloatType, format: THREE_WEBGPU.RGBAFormat,
    minFilter: THREE_WEBGPU.NearestFilter, magFilter: THREE_WEBGPU.NearestFilter,
    depthBuffer: false, stencilBuffer: false, samples: 0, generateMipmaps: false,
  });
}

function makeQuadMat(outNode) {
  const m = new THREE_WEBGPU.MeshBasicNodeMaterial();
  m.side = THREE_WEBGPU.DoubleSide; m.depthTest = false; m.depthWrite = false;
  m.transparent = false; m.blending = THREE_WEBGPU.NoBlending;
  const p = THREE_TSL.attribute("position", "vec3");
  m.vertexNode = THREE_TSL.vec4(p.x, p.y, THREE_TSL.float(0), THREE_TSL.float(1));
  m.outputNode = outNode;
  return m;
}

export class WebGpuJfa {
  constructor(w, h) {
    const T = THREE_TSL;
    this.width = w; this.height = h;
    this.steps = computeJfaSteps(w, h); this.passCount = this.steps.length;
    this.seedA = makeWgRt(w, h); this.seedB = makeWgRt(w, h); this.resolveTarget = makeWgRt(w, h);
    this.activeSeedTarget = this.seedA;
    this.scene = new THREE_WEBGPU.Scene(); this.camera = new THREE_WEBGPU.OrthographicCamera(-1, 1, 1, -1, 0, 1);
    this.stepUniform = T.uniform(1); this.fallbackUniform = T.uniform(new THREE_WEBGPU.Vector4(0, 0, 0, 1));
    this.covTexNode = T.texture(this.seedB.texture);
    this.resolveSeedNode = T.texture(this.seedA.texture);
    this.resolveSrcNode = T.texture(this.seedB.texture);
    const minC = T.vec2(0, 0), maxC = T.vec2(w - 1, h - 1);
    const buildFlood = (tex) => {
      const tn = T.texture(tex);
      const fn = T.Fn(() => {
        const self = T.floor(T.viewportCoordinate.xy), pos = self.add(0.5);
        const best = T.vec2(-1, -1).toVar(), bestD = T.float(1e30).toVar();
        for (let dy = -1; dy <= 1; dy += 1) {
          for (let dx = -1; dx <= 1; dx += 1) {
            const sc = T.ivec2(T.clamp(self.add(T.vec2(this.stepUniform.mul(dx), this.stepUniform.mul(dy))), minC, maxC));
            const s = T.vec4(tn.load(sc)), diff = s.xy.sub(pos), d2 = T.dot(diff, diff);
            const better = s.x.greaterThanEqual(0).and(d2.lessThan(bestD));
            bestD.assign(T.select(better, d2, bestD)); best.assign(T.select(better, s.xy, best));
          }
        }
        return T.select(best.x.greaterThanEqual(0), T.vec4(best.x, best.y, T.float(1), T.float(1)), T.vec4(-1, -1, 0, 1));
      });
      return makeQuadMat(fn());
    };
    this.seedMat = makeQuadMat(T.Fn(() => {
      const c = T.clamp(T.floor(T.viewportCoordinate.xy), minC, maxC);
      const mask = T.vec4(this.covTexNode.load(T.ivec2(c))).r;
      const p = c.add(0.5);
      return T.select(mask.greaterThan(0.5), T.vec4(p.x, p.y, T.float(1), T.float(1)), T.vec4(-1, -1, 0, 1));
    })());
    this.floodAtoB = buildFlood(this.seedA.texture);
    this.floodBtoA = buildFlood(this.seedB.texture);
    this.resolveMat = makeQuadMat(T.Fn(() => {
      const c = T.clamp(T.floor(T.viewportCoordinate.xy), minC, maxC);
      const seed = T.vec4(this.resolveSeedNode.load(T.ivec2(c)));
      const src = T.vec4(this.resolveSrcNode.load(T.ivec2(T.clamp(T.floor(seed.xy), minC, maxC))));
      return T.select(seed.x.greaterThanEqual(0), src, this.fallbackUniform);
    })());
    this.quad = new THREE_WEBGPU.Mesh(new THREE_WEBGPU.PlaneGeometry(2, 2), this.seedMat);
    this.quad.frustumCulled = false; this.scene.add(this.quad);
  }
  async computeSeedMap(renderer, covTex) {
    const rt = renderer.getRenderTarget(), tm = renderer.toneMapping, ac = renderer.autoClear;
    renderer.toneMapping = THREE_WEBGPU.NoToneMapping; renderer.autoClear = false;
    try {
      this.covTexNode.value = covTex; this.quad.material = this.seedMat;
      renderer.setRenderTarget(this.seedA); await renderer.renderAsync(this.scene, this.camera);
      let aToB = true;
      for (const s of this.steps) {
        this.stepUniform.value = s;
        this.quad.material = aToB ? this.floodAtoB : this.floodBtoA;
        renderer.setRenderTarget(aToB ? this.seedB : this.seedA);
        await renderer.renderAsync(this.scene, this.camera);
        aToB = !aToB;
      }
      this.activeSeedTarget = aToB ? this.seedA : this.seedB;
      return this.activeSeedTarget.texture;
    } finally {
      renderer.setRenderTarget(rt); renderer.toneMapping = tm; renderer.autoClear = ac;
    }
  }
  async resolveAovToFloatArray(renderer, srcTex, fb = [0, 0, 0, 1]) {
    const rt = renderer.getRenderTarget(), tm = renderer.toneMapping, ac = renderer.autoClear;
    renderer.toneMapping = THREE_WEBGPU.NoToneMapping; renderer.autoClear = false;
    try {
      this.resolveSeedNode.value = this.activeSeedTarget.texture;
      this.resolveSrcNode.value = srcTex;
      this.fallbackUniform.value.set(fb[0], fb[1], fb[2], fb[3]);
      this.quad.material = this.resolveMat;
      renderer.setRenderTarget(this.resolveTarget); await renderer.renderAsync(this.scene, this.camera);
      return await readWgRtStriped(renderer, this.resolveTarget, this.width, this.height, 0);
    } finally {
      renderer.setRenderTarget(rt); renderer.toneMapping = tm; renderer.autoClear = ac;
    }
  }
  dispose() {
    this.seedA.dispose(); this.seedB.dispose(); this.resolveTarget.dispose();
    this.quad.geometry.dispose(); this.seedMat.dispose(); this.floodAtoB.dispose();
    this.floodBtoA.dispose(); this.resolveMat.dispose();
  }
}
