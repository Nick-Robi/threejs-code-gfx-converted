import { THREE } from "./vendor_refs.mjs";

export function computeJfaSteps(w, h) {
  const maxDim = Math.max(1, Math.floor(Math.max(w, h)));
  const maxPow = Math.max(0, Math.ceil(Math.log2(maxDim)) - 1);
  const steps = [];
  for (let p = maxPow; p >= 0; p -= 1) steps.push(1 << p);
  steps.push(1);
  return steps;
}

export function fillConstantRgba(pixelCount, rgba) {
  const out = new Float32Array(pixelCount * 4);
  for (let i = 0; i < pixelCount; i += 1) {
    const o = i * 4;
    out[o] = rgba[0]; out[o + 1] = rgba[1]; out[o + 2] = rgba[2]; out[o + 3] = rgba[3];
  }
  return out;
}

export const MAX_RAW_AOV_TEXELS = 4096 * 4096;
// WHY(platform): Cap UV bake tiles at 4096px (256 MiB RGBA32F) so 4K/8K SSAA=2 never OOMs 5.37 GiB MRTs on Windows WDDM.
export const MAX_TILE_DIM = 4096;
export const STRIP_MAX_BYTES = 64 * 1024 * 1024;

export function computeUvTileGrid(w, h, factor = 1, maxTileDim = MAX_TILE_DIM) {
  const step = Math.max(factor, maxTileDim - (maxTileDim % factor));
  const tilesX = Math.max(1, Math.ceil(w / step)), tilesY = Math.max(1, Math.ceil(h / step));
  const specs = [];
  for (let ty = 0; ty < tilesY; ty += 1) {
    const y0 = ty * step, tileH = Math.min(step, h - y0);
    for (let tx = 0; tx < tilesX; tx += 1) {
      const x0 = tx * step, tileW = Math.min(step, w - x0);
      specs.push({
        tx, ty, x0, y0, tileW, tileH,
        outX0: Math.floor(x0 / factor), outY0: Math.floor(y0 / factor),
        outW: Math.floor(tileW / factor), outH: Math.floor(tileH / factor),
      });
    }
  }
  return { step, tilesX, tilesY, specs };
}

export function uvTileScaleBias(spec, fullW, fullH, originBottomLeft) {
  const u0 = spec.x0 / fullW, u1 = (spec.x0 + spec.tileW) / fullW;
  const vBot = originBottomLeft ? spec.y0 / fullH : 1 - (spec.y0 + spec.tileH) / fullH;
  const vTop = originBottomLeft ? (spec.y0 + spec.tileH) / fullH : 1 - spec.y0 / fullH;
  const sx = 2 / (u1 - u0), sy = 2 / (vTop - vBot);
  return [sx, sy, -1 - u0 * sx, -1 - vBot * sy];
}

export function blitTileRgba(tile, tileW, tileH, dst, dstW, dstX0, dstY0) {
  const rowLen = tileW * 4;
  for (let r = 0; r < tileH; r += 1) {
    const srcOff = r * rowLen;
    dst.set(tile.subarray(srcOff, srcOff + rowLen), ((dstY0 + r) * dstW + dstX0) * 4);
  }
}

export function computeAlignedStripRows(w, h, factor = 1) {
  const rawRows = Math.max(factor, Math.floor(STRIP_MAX_BYTES / Math.max(16, w * 16)));
  const aligned = Math.max(factor, rawRows - (rawRows % factor));
  return Math.min(h, aligned);
}

export function accumulateCoverageStrip(strip, w, y0, rows, factor, covMask, outCov) {
  const nw = Math.floor(w / factor), outY0 = Math.floor(y0 / factor), outRows = Math.floor(rows / factor);
  for (let r = 0; r < rows; r += 1) {
    const srcOff = r * w * 4, maskOff = (y0 + r) * w;
    for (let x = 0; x < w; x += 1) {
      const i = srcOff + x * 4;
      covMask[maskOff + x] = (strip[i] ?? 0) > 0.5 && (strip[i + 3] ?? 0) > 0.5 ? 1 : 0;
    }
  }
  for (let oy = 0; oy < outRows; oy += 1) {
    const sy0 = y0 + oy * factor;
    for (let ox = 0; ox < nw; ox += 1) {
      const sx0 = ox * factor;
      let hit = 0;
      for (let dy = 0; dy < factor && !hit; dy += 1) {
        const mRow = (sy0 + dy) * w + sx0;
        for (let dx = 0; dx < factor; dx += 1) if (covMask[mRow + dx]) { hit = 1; break; }
      }
      const o = ((outY0 + oy) * nw + ox) * 4;
      outCov[o] = hit; outCov[o + 1] = hit; outCov[o + 2] = hit; outCov[o + 3] = hit;
    }
  }
}

export function accumulateChannelStrip(strip, w, y0, rows, factor, covMask, out, isNormal = false) {
  const nw = Math.floor(w / factor), outY0 = Math.floor(y0 / factor), outRows = Math.floor(rows / factor);
  for (let oy = 0; oy < outRows; oy += 1) {
    const sy0 = oy * factor, maskY0 = y0 + sy0;
    for (let ox = 0; ox < nw; ox += 1) {
      const sx0 = ox * factor, o = ((outY0 + oy) * nw + ox) * 4;
      if (isNormal) {
        let nx = 0, ny = 0, nz = 0, cnt = 0;
        for (let dy = 0; dy < factor; dy += 1) {
          const sRow = (sy0 + dy) * w + sx0, mRow = (maskY0 + dy) * w + sx0;
          for (let dx = 0; dx < factor; dx += 1) {
            if (covMask && !covMask[mRow + dx]) continue;
            const i = (sRow + dx) * 4;
            nx += (strip[i] ?? 0.5) * 2 - 1; ny += (strip[i + 1] ?? 0.5) * 2 - 1; nz += (strip[i + 2] ?? 1) * 2 - 1;
            cnt += 1;
          }
        }
        const len = cnt > 0 ? Math.hypot(nx, ny, nz) : 0;
        if (len > 1e-6) { out[o] = (nx / len) * 0.5 + 0.5; out[o + 1] = (ny / len) * 0.5 + 0.5; out[o + 2] = (nz / len) * 0.5 + 0.5; }
        else { out[o] = 0.5; out[o + 1] = 0.5; out[o + 2] = 1; }
        out[o + 3] = 1;
      } else {
        let cr = 0, cg = 0, cb = 0, ca = 0, cnt = 0;
        for (let dy = 0; dy < factor; dy += 1) {
          const sRow = (sy0 + dy) * w + sx0, mRow = (maskY0 + dy) * w + sx0;
          for (let dx = 0; dx < factor; dx += 1) {
            if (covMask && !covMask[mRow + dx]) continue;
            const i = (sRow + dx) * 4;
            cr += strip[i] ?? 0; cg += strip[i + 1] ?? 0; cb += strip[i + 2] ?? 0; ca += strip[i + 3] ?? 0;
            cnt += 1;
          }
        }
        if (cnt > 0) {
          const inv = 1 / cnt;
          out[o] = cr * inv; out[o + 1] = cg * inv; out[o + 2] = cb * inv; out[o + 3] = ca * inv;
        }
      }
    }
  }
}

export function downsampleRgba(src, w, h, factor) {
  if (factor <= 1) return new Float32Array(src);
  const nw = Math.max(1, Math.floor(w / factor)), nh = Math.max(1, Math.floor(h / factor));
  const out = new Float32Array(nw * nh * 4);
  const inv = 1 / (factor * factor);
  for (let y = 0; y < nh; y += 1) {
    const sy0 = y * factor;
    for (let x = 0; x < nw; x += 1) {
      const sx0 = x * factor;
      let r = 0, g = 0, b = 0, a = 0;
      for (let dy = 0; dy < factor; dy += 1) {
        const row = (sy0 + dy) * w;
        for (let dx = 0; dx < factor; dx += 1) {
          const i = (row + sx0 + dx) * 4;
          r += src[i] ?? 0; g += src[i + 1] ?? 0; b += src[i + 2] ?? 0; a += src[i + 3] ?? 0;
        }
      }
      const o = (y * nw + x) * 4;
      out[o] = r * inv; out[o + 1] = g * inv; out[o + 2] = b * inv; out[o + 3] = a * inv;
    }
  }
  return out;
}

export function downsampleNormal(src, w, h, factor) {
  if (factor <= 1) return new Float32Array(src);
  const nw = Math.max(1, Math.floor(w / factor)), nh = Math.max(1, Math.floor(h / factor));
  const out = new Float32Array(nw * nh * 4);
  for (let y = 0; y < nh; y += 1) {
    const sy0 = y * factor;
    for (let x = 0; x < nw; x += 1) {
      const sx0 = x * factor;
      let nx = 0, ny = 0, nz = 0;
      for (let dy = 0; dy < factor; dy += 1) {
        const row = (sy0 + dy) * w;
        for (let dx = 0; dx < factor; dx += 1) {
          const i = (row + sx0 + dx) * 4;
          nx += (src[i] ?? 0.5) * 2 - 1; ny += (src[i + 1] ?? 0.5) * 2 - 1; nz += (src[i + 2] ?? 1) * 2 - 1;
        }
      }
      const len = Math.hypot(nx, ny, nz), o = (y * nw + x) * 4;
      if (len > 1e-6) { out[o] = (nx / len) * 0.5 + 0.5; out[o + 1] = (ny / len) * 0.5 + 0.5; out[o + 2] = (nz / len) * 0.5 + 0.5; }
      else { out[o] = 0.5; out[o + 1] = 0.5; out[o + 2] = 1; }
      out[o + 3] = 1;
    }
  }
  return out;
}

const JFA_VERT = `in vec3 position;\nvoid main() { gl_Position = vec4(position.xy, 0.0, 1.0); }`;
const JFA_SEED_FRAG = `precision highp float;
uniform sampler2D uCoverageTex;
out vec4 fragColor;
void main() {
  float mask = texelFetch(uCoverageTex, ivec2(gl_FragCoord.xy), 0).r;
  fragColor = mask > 0.5 ? vec4(floor(gl_FragCoord.xy) + 0.5, 1.0, 1.0) : vec4(-1.0, -1.0, 0.0, 1.0);
}`;
const JFA_FLOOD_FRAG = `precision highp float;
uniform sampler2D uSeedTex;
uniform ivec2 uTexSize;
uniform int uStep;
out vec4 fragColor;
void main() {
  ivec2 selfCoord = ivec2(gl_FragCoord.xy);
  vec2 selfPos = vec2(selfCoord) + 0.5;
  vec2 bestSeed = vec2(-1.0, -1.0);
  float bestD2 = 1e30;
  for (int dy = -1; dy <= 1; dy++) {
    for (int dx = -1; dx <= 1; dx++) {
      ivec2 sc = clamp(selfCoord + ivec2(dx, dy) * uStep, ivec2(0), uTexSize - 1);
      vec4 cand = texelFetch(uSeedTex, sc, 0);
      if (cand.x >= 0.0) {
        vec2 diff = cand.xy - selfPos;
        float d2 = dot(diff, diff);
        if (d2 < bestD2) { bestD2 = d2; bestSeed = cand.xy; }
      }
    }
  }
  fragColor = bestSeed.x >= 0.0 ? vec4(bestSeed, 1.0, 1.0) : vec4(-1.0, -1.0, 0.0, 1.0);
}`;
const JFA_COPY_FRAG = `precision highp float;
uniform sampler2D uSourceTex;
out vec4 fragColor;
void main() { fragColor = texelFetch(uSourceTex, ivec2(gl_FragCoord.xy), 0); }`;
const JFA_RESOLVE_FRAG = `precision highp float;
uniform sampler2D uSeedTex;
uniform sampler2D uSourceTex;
uniform ivec2 uTexSize;
uniform vec4 uFallbackValue;
out vec4 fragColor;
void main() {
  vec4 seed = texelFetch(uSeedTex, ivec2(gl_FragCoord.xy), 0);
  if (seed.x >= 0.0) {
    ivec2 src = clamp(ivec2(floor(seed.xy)), ivec2(0), uTexSize - 1);
    fragColor = texelFetch(uSourceTex, src, 0);
  } else {
    fragColor = uFallbackValue;
  }
}`;

function makeFloatRt(w, h) {
  return new THREE.WebGLRenderTarget(w, h, {
    type: THREE.FloatType, format: THREE.RGBAFormat, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter,
    depthBuffer: false, stencilBuffer: false, samples: 0, generateMipmaps: false,
  });
}

function makeRawMat(frag, uniforms) {
  return new THREE.RawShaderMaterial({
    glslVersion: THREE.GLSL3, vertexShader: JFA_VERT, fragmentShader: frag,
    uniforms, depthTest: false, depthWrite: false, blending: THREE.NoBlending,
  });
}

export class WebGlJfa {
  constructor(w, h, skipJfa = false) {
    this.width = w; this.height = h;
    this.steps = computeJfaSteps(w, h); this.passCount = this.steps.length;
    this.seedA = skipJfa ? null : makeFloatRt(w, h); this.seedB = skipJfa ? null : makeFloatRt(w, h);
    this.resolveTarget = makeFloatRt(w, h); this.activeSeedTarget = this.seedA;
    this.scene = new THREE.Scene(); this.camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
    this.seedMat = makeRawMat(JFA_SEED_FRAG, { uCoverageTex: { value: null } });
    this.floodMat = makeRawMat(JFA_FLOOD_FRAG, { uSeedTex: { value: null }, uTexSize: { value: new THREE.Vector2(w, h) }, uStep: { value: 1 } });
    this.resolveMat = makeRawMat(JFA_RESOLVE_FRAG, { uSeedTex: { value: null }, uSourceTex: { value: null }, uTexSize: { value: new THREE.Vector2(w, h) }, uFallbackValue: { value: new THREE.Vector4(0, 0, 0, 1) } });
    this.copyMat = makeRawMat(JFA_COPY_FRAG, { uSourceTex: { value: null } });
    this.quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this.seedMat);
    this.quad.frustumCulled = false; this.scene.add(this.quad);
  }
  computeSeedMap(renderer, covTex) {
    const rt = renderer.getRenderTarget(), tm = renderer.toneMapping, ac = renderer.autoClear;
    renderer.toneMapping = THREE.NoToneMapping; renderer.autoClear = false;
    try {
      this.seedMat.uniforms.uCoverageTex.value = covTex; this.quad.material = this.seedMat;
      renderer.setRenderTarget(this.seedA); renderer.render(this.scene, this.camera);
      let a = this.seedA, b = this.seedB;
      this.quad.material = this.floodMat;
      for (const step of this.steps) {
        this.floodMat.uniforms.uSeedTex.value = a.texture; this.floodMat.uniforms.uStep.value = step;
        renderer.setRenderTarget(b); renderer.render(this.scene, this.camera);
        const tmp = a; a = b; b = tmp;
      }
      this.activeSeedTarget = a;
      return a.texture;
    } finally {
      renderer.setRenderTarget(rt); renderer.toneMapping = tm; renderer.autoClear = ac;
    }
  }
  resolveAovToFloatArray(renderer, srcTex, fallback = [0, 0, 0, 1]) {
    const rt = renderer.getRenderTarget(), tm = renderer.toneMapping, ac = renderer.autoClear;
    renderer.toneMapping = THREE.NoToneMapping; renderer.autoClear = false;
    try {
      this.resolveMat.uniforms.uSeedTex.value = this.activeSeedTarget.texture;
      this.resolveMat.uniforms.uSourceTex.value = srcTex;
      this.resolveMat.uniforms.uFallbackValue.value.set(fallback[0], fallback[1], fallback[2], fallback[3]);
      this.quad.material = this.resolveMat;
      renderer.setRenderTarget(this.resolveTarget); renderer.render(this.scene, this.camera);
      const out = new Float32Array(this.width * this.height * 4);
      renderer.readRenderTargetPixels(this.resolveTarget, 0, 0, this.width, this.height, out);
      return out;
    } finally {
      renderer.setRenderTarget(rt); renderer.toneMapping = tm; renderer.autoClear = ac;
    }
  }
  readTextureToFloatArray(renderer, srcTex) {
    const rt = renderer.getRenderTarget(), tm = renderer.toneMapping, ac = renderer.autoClear;
    renderer.toneMapping = THREE.NoToneMapping; renderer.autoClear = false;
    try {
      this.copyMat.uniforms.uSourceTex.value = srcTex; this.quad.material = this.copyMat;
      renderer.setRenderTarget(this.resolveTarget); renderer.render(this.scene, this.camera);
      const out = new Float32Array(this.width * this.height * 4);
      const stepRows = computeAlignedStripRows(this.width, this.height, 1);
      if (stepRows >= this.height) {
        renderer.readRenderTargetPixels(this.resolveTarget, 0, 0, this.width, this.height, out);
      } else {
        const strip = new Float32Array(this.width * stepRows * 4);
        for (let y0 = 0; y0 < this.height; y0 += stepRows) {
          const rows = Math.min(stepRows, this.height - y0);
          renderer.readRenderTargetPixels(this.resolveTarget, 0, y0, this.width, rows, strip);
          out.set(strip.subarray(0, this.width * rows * 4), y0 * this.width * 4);
        }
      }
      return out;
    } finally {
      renderer.setRenderTarget(rt); renderer.toneMapping = tm; renderer.autoClear = ac;
    }
  }
  dispose() {
    this.seedA?.dispose(); this.seedB?.dispose(); this.resolveTarget.dispose();
    this.quad.geometry.dispose(); this.seedMat.dispose(); this.floodMat.dispose();
    this.resolveMat.dispose(); this.copyMat.dispose();
  }
}
