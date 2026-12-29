import { THREE_WEBGPU as W } from "./vendor_refs.mjs";

function address(mode) {
  if (mode === W.RepeatWrapping) return "repeat";
  if (mode === W.MirroredRepeatWrapping) return "mirror-repeat";
  if (mode === W.ClampToEdgeWrapping) return "clamp-to-edge";
  throw new Error("Unsupported native texture wrapping.");
}

function filter(mode) {
  return [W.NearestFilter, W.NearestMipmapNearestFilter, W.NearestMipmapLinearFilter].includes(mode) ? "nearest" : "linear";
}

function describe(backend, texture, id) {
  const gpu = backend.get(texture).texture;
  if (!gpu || gpu.dimension !== "2d" || gpu.depthOrArrayLayers !== 1 || gpu.sampleCount !== 1 ||
      !["rgba8unorm", "rgba8unorm-srgb", "rg16float", "rgba16float"].includes(gpu.format) || texture.isRenderTargetTexture ||
      texture.isVideoTexture || texture.mipmaps?.length) {
    throw new Error(`Unsupported native texture ${texture.name} (${gpu?.format}, ${gpu?.width}x${gpu?.height}, renderTarget=${!!texture.isRenderTargetTexture}, mips=${texture.mipmaps?.length}).`);
  }
  const mag = filter(texture.magFilter), min = filter(texture.minFilter);
  const linearMip = [W.NearestMipmapLinearFilter, W.LinearMipmapLinearFilter].includes(texture.minFilter);
  const mipmap = gpu.mipLevelCount <= 1 ? "none" : linearMip ? "linear" : "nearest";
  const anisotropy = [mag, min, mipmap].every(v => v === "linear") ? texture.anisotropy : 1;
  return {
    ...(gpu.format.endsWith("16float") ? { format: gpu.format } : {}),
    id, width: gpu.width, height: gpu.height, srgb: gpu.format === "rgba8unorm-srgb",
    wrapS: address(texture.wrapS), wrapT: address(texture.wrapT), mag, min, mipmap, anisotropy,
  };
}

export function textureBinding(backend, textures, texture, initial) {
  const previous = textures.get(texture);
  const id = previous?.info.id ?? textures.size;
  const info = describe(backend, texture, id);
  if (previous) {
    if (previous.version !== texture.version || JSON.stringify(info) !== JSON.stringify(previous.info)) {
      throw new Error("Animated native textures or sampler settings are unsupported.");
    }
  } else {
    if (!initial) throw new Error("Native texture binding changed during animation.");
    textures.set(texture, { version: texture.version, info });
  }
  return id;
}

export async function readRgba(device, source) {
  const { width, height } = source;
  const rowSize = width * (source.format === "rgba16float" ? 8 : 4), bytesPerRow = Math.ceil(rowSize / 256) * 256;
  if (!(source.usage & GPUTextureUsage.COPY_SRC)) throw new Error("Native texture does not allow GPU readback.");
  const bytes = new Uint8Array(rowSize * height);
  const strip = Math.min(height, Math.floor(Math.min(device.limits.maxBufferSize, 16777216) / bytesPerRow));
  if (strip < 1) throw new Error("Texture row exceeds GPU readback limit.");
  const buffer = device.createBuffer({ size: bytesPerRow * strip, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
  try {
    // WHY(invariant): `copyTextureToBuffer` preserves GPU row order and color bytes in fully transparent texels.
    for (let y = 0; y < height; y += strip) {
      const rows = Math.min(height - y, strip);
      const encoder = device.createCommandEncoder();
      encoder.copyTextureToBuffer({ texture: source, origin: [0, y, 0] }, { buffer, bytesPerRow }, [width, rows, 1]);
      device.queue.submit([encoder.finish()]);
      await buffer.mapAsync(GPUMapMode.READ);
      const mapped = new Uint8Array(buffer.getMappedRange());
      for (let r = 0; r < rows; r++) bytes.set(mapped.subarray(r * bytesPerRow, r * bytesPerRow + rowSize), (y + r) * rowSize);
      buffer.unmap();
    }
    return bytes;
  } finally {
    buffer.destroy();
  }
}
