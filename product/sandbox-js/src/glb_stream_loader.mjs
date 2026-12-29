import { GLTFLoader, KTX2Loader, MeshoptDecoder, THREE } from "./vendor_refs.mjs";
import { realFetch } from "./clock.mjs";
import { applyViewRimToScene } from "./view_rim_material.mjs";

const GL_FILTERS = {
  9728: "NearestFilter",
  9729: "LinearFilter",
  9984: "NearestMipmapNearestFilter",
  9985: "LinearMipmapNearestFilter",
  9986: "NearestMipmapLinearFilter",
  9987: "LinearMipmapLinearFilter",
};
const GL_WRAPS = {
  33071: "ClampToEdgeWrapping",
  33648: "MirroredRepeatWrapping",
  10497: "RepeatWrapping",
};

export function computeSafeDecodeCapDim(textureCount, rawWidth, rawHeight, maxTotalTextureBytes) {
  if (!maxTotalTextureBytes || maxTotalTextureBytes <= 0 || textureCount <= 0) return 0;
  const maxDim = Math.max(rawWidth, rawHeight);
  const bytesPerTex = (cap) => {
    const scale = cap < maxDim ? cap / maxDim : 1;
    const w = Math.max(1, Math.round(rawWidth * scale));
    const h = Math.max(1, Math.round(rawHeight * scale));
    return Math.ceil(w * h * 4 * 1.334);
  };
  if (textureCount * bytesPerTex(maxDim) <= maxTotalTextureBytes) return 0;
  for (const cap of [4096, 2048, 1024, 512]) {
    if (cap < maxDim && textureCount * bytesPerTex(cap) <= maxTotalTextureBytes) return cap;
  }
  return Math.min(maxDim, 512);
}

export async function loadGlbForRenderer(url, renderer, opts = {}) {
  const loader = new GLTFLoader();
  if (MeshoptDecoder) {
    if (MeshoptDecoder.ready && typeof MeshoptDecoder.ready.then === "function") {
      await MeshoptDecoder.ready;
    }
    loader.setMeshoptDecoder(MeshoptDecoder);
  }
  let ktx2Loader = null;
  if (KTX2Loader) {
    ktx2Loader = new KTX2Loader();
    ktx2Loader.setTranscoderPath("/basis/");
    if (
      renderer
      && (renderer.isWebGPURenderer ? typeof renderer.hasFeature === "function" : Boolean(renderer.extensions))
    ) {
      ktx2Loader.detectSupport(renderer);
    }
    loader.setKTX2Loader(ktx2Loader);
  }
  const deferred = new Map();
  loader.register((parser) => ({
    name: "T2A_STREAMING_TEXTURES",
    loadTexture(textureIndex) {
      const json = parser.json;
      const texDef = json.textures?.[textureIndex];
      if (texDef?.extensions?.KHR_texture_basisu) return null;
      const srcIdx = texDef?.source;
      const srcDef = srcIdx !== undefined ? json.images?.[srcIdx] : null;
      if (!srcDef || typeof srcDef.uri !== "string" || srcDef.bufferView !== undefined) return null;
      if (deferred.has(textureIndex)) return Promise.resolve(deferred.get(textureIndex).tex);
      const tex = new THREE.Texture();
      tex.flipY = false;
      tex.name = texDef.name || srcDef.name || "";
      const samp = (json.samplers && texDef.sampler !== undefined ? json.samplers[texDef.sampler] : null) || {};
      tex.magFilter = THREE[GL_FILTERS[samp.magFilter]] || THREE.LinearFilter;
      tex.minFilter = THREE[GL_FILTERS[samp.minFilter]] || THREE.LinearMipmapLinearFilter;
      tex.wrapS = THREE[GL_WRAPS[samp.wrapS]] || THREE.RepeatWrapping;
      tex.wrapT = THREE[GL_WRAPS[samp.wrapT]] || THREE.RepeatWrapping;
      tex.generateMipmaps = tex.minFilter !== THREE.NearestFilter && tex.minFilter !== THREE.LinearFilter;
      parser.associations.set(tex, { textures: textureIndex });
      deferred.set(textureIndex, { tex, uri: srcDef.uri });
      return Promise.resolve(tex);
    },
  }));

  let gltf;
  try {
    gltf = await loader.loadAsync(url);
  } finally {
    if (ktx2Loader && typeof ktx2Loader.dispose === "function") {
      ktx2Loader.dispose();
    }
  }
  const loadedTextures = new Set();
  function disposeTextures() {
    for (const texture of loadedTextures) texture.dispose();
    loadedTextures.clear();
  }
  try {
    const allTexBySource = new Map();
    gltf.scene.traverse((obj) => {
      const mats = Array.isArray(obj.material) ? obj.material : obj.material ? [obj.material] : [];
      for (const mat of mats) {
        if (!mat) continue;
        for (const val of Object.values(mat)) {
          if (val && val.isTexture && val.source) {
            let set = allTexBySource.get(val.source);
            if (!set) { set = new Set(); allTexBySource.set(val.source, set); }
            set.add(val);
            loadedTextures.add(val);
          }
        }
      }
    });
    applyViewRimToScene(gltf.scene);
    if (deferred.size > 0 && renderer && typeof renderer.initTexture === "function") {
      const rawAniso = typeof renderer.getMaxAnisotropy === "function"
        ? renderer.getMaxAnisotropy()
        : typeof renderer.capabilities?.getMaxAnisotropy === "function"
          ? renderer.capabilities.getMaxAnisotropy()
          : 16;
      const targetAniso = Math.min(16, Math.max(1, Math.floor(rawAniso || 1)));
      const uriBySource = new Map();
      for (const { tex, uri } of deferred.values()) uriBySource.set(tex.source, uri);
      // WHY(platform): Chromium Blink PartitionAlloc caps live SkBitmaps at ~4 GiB; upload and close one 8K ImageBitmap at a time.
      for (const [source, uri] of uriBySource.entries()) {
        const resp = await (realFetch || fetch)(uri);
        if (!resp.ok) throw new Error(`Failed to stream GLB texture ${uri}: HTTP ${resp.status}`);
        const blob = await resp.blob();
        let bmp = await createImageBitmap(blob, {
          imageOrientation: "none",
          premultiplyAlpha: "none",
          colorSpaceConversion: "none",
        });
        try {
          const capDim = computeSafeDecodeCapDim(
            uriBySource.size,
            bmp.width,
            bmp.height,
            opts.maxTotalTextureBytes || 0,
          );
          if (capDim > 0 && Math.max(bmp.width, bmp.height) > capDim) {
            const scale = capDim / Math.max(bmp.width, bmp.height);
            const resizeWidth = Math.max(1, Math.round(bmp.width * scale));
            const resizeHeight = Math.max(1, Math.round(bmp.height * scale));
            bmp.close();
            bmp = null;
            bmp = await createImageBitmap(blob, {
              imageOrientation: "none",
              premultiplyAlpha: "none",
              colorSpaceConversion: "none",
              resizeWidth,
              resizeHeight,
              resizeQuality: "high",
            });
          }
          const bw = bmp.width, bh = bmp.height;
          const group = allTexBySource.get(source) || new Set();
          for (const t of group) {
            if (t.generateMipmaps) t.anisotropy = targetAniso;
            t.version += 1;
          }
          source.data = bmp;
          source.needsUpdate = true;
          for (const t of group) renderer.initTexture(t);
          source.data = { width: bw, height: bh };
        } finally {
          bmp?.close();
        }
      }
    }
    return { gltf, disposeTextures };
  } catch (error) {
    disposeTextures();
    throw error;
  }
}
