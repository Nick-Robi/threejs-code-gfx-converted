import { THREE } from "./vendor_refs.mjs";

export function createWebGlMaskTarget(w, h) {
  // WHY(invariant): `metrics.rs` thresholds this mask at 128, so it takes one centre sample per pixel like WebGPU, never MSAA.
  return new THREE.WebGLRenderTarget(w, h, {
    format: THREE.RGBAFormat, type: THREE.UnsignedByteType, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter,
    depthBuffer: true, stencilBuffer: false, samples: 0, generateMipmaps: false,
  });
}

export function assertBinaryCoverage(rgba, label) {
  for (let i = 0; i < rgba.length; i += 4) {
    const v = rgba[i];
    if (v !== 0 && v !== 255) {
      throw new Error(`${label} coverage mask is not binary (value ${v} at pixel ${i / 4}); it was rendered with multisampling or blending.`);
    }
  }
  return rgba;
}

export function renderWebGlCoverageMask(renderer, scene, camera, target, scratch, label) {
  if (target.samples > 0) throw new Error(`${label} coverage target must not be multisampled (samples ${target.samples}).`);
  renderer.setRenderTarget(target);
  renderer.render(scene, camera);
  renderer.readRenderTargetPixels(target, 0, 0, target.width, target.height, scratch);
  renderer.setRenderTarget(null);
  return assertBinaryCoverage(scratch, label);
}

export function encodeCoverageMaskToPng(canvas, ctx, rgba, w, h) {
  const img = ctx.createImageData(w, h), d = img.data, stride = w * 4;
  for (let y = 0; y < h; y += 1) {
    const sRow = (h - 1 - y) * stride, dRow = y * stride;
    for (let i = 0; i < stride; i += 4) {
      const v = rgba[sRow + i];
      d[dRow + i] = v; d[dRow + i + 1] = v; d[dRow + i + 2] = v; d[dRow + i + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);
  return canvas.toDataURL("image/png");
}
