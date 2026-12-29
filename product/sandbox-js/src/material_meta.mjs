import { THREE, THREE_TSL } from "./vendor_refs.mjs";

export const BAKE_DEFAULTS = {
  resolution: 1024,
  ssaaFactor: 2,
  downsampleFilter: "box",
  bakeAo: false,
  aoRayCount: 64,
  aoRadius: 0.75,
  aoBias: 1e-4,
  forceMultipass: false,
};

const DIAGNOSTIC_RULES = [
  {
    code: "T2A_UNBAKEABLE_VIEW_DEPENDENT",
    kind: "view-dependent",
    severity: "warning",
    regex: /\b(cameraPosition|viewDir|vViewPosition|cameraViewMatrix|positionViewDirection|normalView|viewDirection)\b/,
    message: "View-dependent shading term detected; baked textures capture a single frozen view angle.",
    remediation: "Use physical PBR IOR/clearcoat/sheen parameters or accept static unlit approximation.",
  },
  {
    code: "T2A_UNBAKEABLE_SCREEN_SPACE",
    kind: "screen-space",
    severity: "warning",
    regex: /\b(gl_FragCoord|screenUV|viewportUV|viewportCoordinate|viewportResolution)\b/,
    message: "Screen-space coordinate term detected; UV-space baking has no camera viewport pixel coordinate.",
    remediation: "Express procedural patterns in object-space, world-space, or explicit UV space.",
  },
  {
    code: "T2A_UNBAKEABLE_RAYMARCH_SDF",
    kind: "raymarch-sdf",
    severity: "error",
    regex: /\b(raymarch|sdSphere|sdBox|sdTorus|sdCapsule|sdOctahedron|marchSteps)\b/i,
    message: "Raymarched SDF shader detected; volumetric raymarching cannot bake into a single surface map.",
    remediation: "Polygonize the SDF field to mesh geometry before baking.",
  },
  {
    code: "T2A_UNBAKEABLE_TIME_VARYING",
    kind: "time-varying",
    severity: "warning",
    regex: /\b(uTime|u_time|iTime|elapsedTime|getElapsedTime)\b/,
    message: "Time-varying animation term detected; static bake freezes shader state at freezeTimeSec.",
    remediation: "Set freezeTimeSec to the desired hero frame or export animated engine shaders.",
  },
];

export function clamp01(v) {
  return Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : 0;
}

function colorToRgb(c) {
  if (c && typeof c.r === "number" && typeof c.g === "number" && typeof c.b === "number") {
    return [c.r, c.g, c.b];
  }
  return null;
}

export function extractAlphaMetadata(mat) {
  if (mat.alphaTest > 0) return { alphaMode: "MASK", alphaCutoff: clamp01(mat.alphaTest) };
  if (mat.transparent || mat.opacity < 0.999) return { alphaMode: "BLEND", alphaCutoff: 0.5 };
  return { alphaMode: "OPAQUE", alphaCutoff: 0.5 };
}

export function hasSourceUvTransform(mat) {
  const slots = [
    "map", "normalMap", "bumpMap", "roughnessMap", "metalnessMap", "emissiveMap", "aoMap", "alphaMap",
    "clearcoatMap", "clearcoatRoughnessMap", "clearcoatNormalMap", "transmissionMap", "thicknessMap",
    "sheenColorMap", "sheenRoughnessMap", "iridescenceMap", "iridescenceThicknessMap",
    "anisotropyMap", "specularColorMap", "specularIntensityMap",
  ];
  for (const s of slots) {
    const tex = mat[s];
    if (tex && tex.isTexture) {
      if (
        tex.repeat.x !== 1 || tex.repeat.y !== 1 ||
        tex.offset.x !== 0 || tex.offset.y !== 0 || tex.rotation !== 0
      ) {
        return true;
      }
    }
  }
  return false;
}

export function isPhysicalMaterial(mat) {
  return !!(
    mat &&
    (mat.isMeshPhysicalMaterial === true ||
      mat.isMeshPhysicalNodeMaterial === true ||
      mat.type === "MeshPhysicalMaterial" ||
      mat.type === "MeshPhysicalNodeMaterial")
  );
}

export function mappedIridescenceNode(mat) {
  if (!mat.iridescenceMap?.isTexture || mat.iridescenceNode || !isPhysicalMaterial(mat)) return null;
  // WHY(platform): Three.js r187 WebGPU samples film thickness in green but materialIridescence omits the red strength map.
  return THREE_TSL.materialReference("iridescence", "float").mul(THREE_TSL.texture(mat.iridescenceMap).r);
}

const linearBytes = Array.from({ length: 256 }, (_, i) => {
  const v = i / 255;
  return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
});

export function preserveSpecularPhase(mat, pixels) {
  if (!pixels || !(mat.iridescence > 0 || mat.iridescenceNode || mat.iridescenceMap)) return;
  const fresnel = (ior) => ((ior - 1) / (ior + 1)) ** 2;
  const threshold = fresnel(mat.iridescenceIOR) / fresnel(mat.ior);
  if (!(threshold > 0 && threshold <= 1)) return;

  // WHY(platform): Three.js WebGPU evalIridescence flips phase at baseIOR = filmIOR. sRGB bytes and linear alpha can round across it.
  const firstAbove = linearBytes.map((_, alpha) => linearBytes.findIndex((c) => c * (alpha / 255) >= threshold));
  for (let i = 0; i < pixels.length; i += 4) {
    const strength = pixels[i + 3];
    let alpha = Math.round(strength * 255);
    if (firstAbove[alpha] === -1 && Math.max(pixels[i], pixels[i + 1], pixels[i + 2]) * strength >= threshold) {
      alpha += 1;
      pixels[i + 3] = alpha / 255;
    }
    const boundary = firstAbove[alpha];
    if (!(boundary > 0)) continue;
    for (let j = i; j < i + 3; j++) {
      const c = pixels[j];
      pixels[j] = c * strength < threshold ? Math.min(c, linearBytes[boundary - 1]) : Math.max(c, linearBytes[boundary]);
    }
  }
}

export function extractKhrExtensions(mat, isUnlit = false) {
  const ext = {};
  if (isUnlit) {
    ext.unlit = true;
    return { extensions: ext, dispersion: undefined };
  }
  if (mat && (mat.isMeshPhongMaterial || mat.type === "MeshPhongMaterial")) {
    const sp = colorToRgb(mat.specular);
    const spMax = sp ? Math.max(sp[0], sp[1], sp[2]) : 0.004;
    if (spMax < 0.25) ext.specularFactor = clamp01(spMax * 4);
    return { extensions: ext, dispersion: undefined };
  }
  if (!isPhysicalMaterial(mat)) return { extensions: ext, dispersion: undefined };

  const cc = typeof mat.clearcoat === "number" ? mat.clearcoat : 0;
  if (cc > 0 || mat.clearcoatMap || mat.clearcoatNode || mat.clearcoatNormalMap || mat.clearcoatNormalNode) {
    ext.clearcoatFactor = clamp01(cc > 0 ? cc : 1);
    const ccr = typeof mat.clearcoatRoughness === "number" ? mat.clearcoatRoughness : 0;
    ext.clearcoatRoughnessFactor = clamp01(ccr);
  }
  const tr = typeof mat.transmission === "number" ? mat.transmission : 0;
  if (tr > 0 || mat.transmissionMap || mat.transmissionNode) {
    ext.transmissionFactor = clamp01(tr > 0 ? tr : 1);
  }
  const ior = typeof mat.ior === "number" ? mat.ior : 1.5;
  if (Math.abs(ior - 1.5) > 1e-4 || tr > 0 || mat.transmissionMap || mat.transmissionNode) {
    ext.ior = Math.max(1, ior);
  }
  const thick = typeof mat.thickness === "number" ? mat.thickness : 0;
  if (thick > 0 || mat.thicknessMap || mat.thicknessNode) {
    ext.thicknessFactor = thick > 0 ? thick : 1;
  }
  const attDist = typeof mat.attenuationDistance === "number" ? mat.attenuationDistance : Infinity;
  if (Number.isFinite(attDist) && attDist > 0) ext.attenuationDistance = attDist;
  const attCol = colorToRgb(mat.attenuationColor);
  if (attCol && (thick > 0 || tr > 0 || mat.transmissionMap || mat.transmissionNode)) {
    ext.attenuationColor = attCol;
  }
  const irid = typeof mat.iridescence === "number" ? mat.iridescence : 0;
  if (irid > 0 || mat.iridescenceMap || mat.iridescenceNode) {
    ext.iridescenceFactor = clamp01(irid > 0 ? irid : 1);
    const iIor = typeof mat.iridescenceIOR === "number" ? mat.iridescenceIOR : 1.3;
    ext.iridescenceIor = Math.max(1, iIor);
    const tMin = typeof mat.iridescenceThicknessMinimum === "number"
      ? mat.iridescenceThicknessMinimum
      : Array.isArray(mat.iridescenceThicknessRange) ? Number(mat.iridescenceThicknessRange[0]) : NaN;
    const tMax = typeof mat.iridescenceThicknessMaximum === "number"
      ? mat.iridescenceThicknessMaximum
      : Array.isArray(mat.iridescenceThicknessRange) ? Number(mat.iridescenceThicknessRange[1]) : NaN;
    if (Number.isFinite(tMin) && Number.isFinite(tMax) && tMax >= tMin) {
      ext.iridescenceThicknessMinimum = Math.max(0, tMin);
      ext.iridescenceThicknessMaximum = Math.max(0, tMax);
    }
  }
  const sheen = typeof mat.sheen === "number" ? mat.sheen : 0;
  if (sheen > 0 || mat.sheenColorMap || mat.sheenRoughnessMap || mat.sheenNode) {
    const sc = colorToRgb(mat.sheenColor) ?? [1, 1, 1];
    const mult = sheen > 0 ? sheen : 1;
    ext.sheenColorFactor = [sc[0] * mult, sc[1] * mult, sc[2] * mult];
    const sr = typeof mat.sheenRoughness === "number" ? mat.sheenRoughness : 1;
    ext.sheenRoughnessFactor = clamp01(sr);
  }
  const specInt = typeof mat.specularIntensity === "number" ? mat.specularIntensity : 1;
  if (Math.abs(specInt - 1) > 1e-4 || mat.specularIntensityMap || mat.specularIntensityNode) {
    ext.specularFactor = clamp01(specInt);
  }
  const specCol = colorToRgb(mat.specularColor);
  if (
    specCol &&
    (specCol[0] !== 1 || specCol[1] !== 1 || specCol[2] !== 1 || mat.specularColorMap || mat.specularColorNode)
  ) {
    ext.specularColorFactor = specCol;
  }
  const aniso = typeof mat.anisotropy === "number" ? mat.anisotropy : 0;
  if (aniso > 0 || mat.anisotropyMap || mat.anisotropyNode) {
    ext.anisotropyStrength = clamp01(aniso > 0 ? aniso : 1);
    ext.anisotropyRotation = typeof mat.anisotropyRotation === "number" ? mat.anisotropyRotation : 0;
  }
  const dispersion = typeof mat.dispersion === "number" && mat.dispersion > 0 ? mat.dispersion : undefined;
  return { extensions: ext, dispersion };
}

export function detectExtraExtensionChannels(mat) {
  if (!isPhysicalMaterial(mat)) return [];
  const channels = [];
  if (mat.clearcoatMap || mat.clearcoatRoughnessMap || mat.clearcoatNode || mat.clearcoatRoughnessNode) {
    channels.push("clearcoat");
  }
  if (mat.clearcoatNormalMap || mat.clearcoatNormalNode) {
    channels.push("clearcoatNormal");
  }
  if (mat.transmissionMap || mat.thicknessMap || mat.transmissionNode || mat.thicknessNode) {
    channels.push("transmission");
  }
  if (mat.sheenColorMap || mat.sheenRoughnessMap || mat.sheenNode || mat.sheenRoughnessNode) {
    channels.push("sheen");
  }
  if (
    mat.iridescenceMap || mat.iridescenceThicknessMap ||
    mat.iridescenceNode || mat.iridescenceThicknessNode
  ) {
    channels.push("iridescence");
  }
  if (mat.anisotropyMap || mat.anisotropyNode) {
    channels.push("anisotropy");
  }
  if (
    mat.specularColorMap || mat.specularIntensityMap ||
    mat.specularColorNode || mat.specularIntensityNode
  ) {
    channels.push("specular");
  }
  return channels;
}

export function detectCustomShaderIsSrgb(mat) {
  if (!mat || !(mat.isShaderMaterial || mat.isRawShaderMaterial)) return false;
  const frag = typeof mat.fragmentShader === "string" ? mat.fragmentShader : "";
  return !/(?:colorspace_fragment|linearToOutputTexel|LinearTosRGB|sRGBTransferOETF)/.test(frag);
}

export function collectShaderDiagnostics(mat, sourceCode) {
  const parts = [];
  if (sourceCode) parts.push(sourceCode);
  if (typeof mat.vertexShader === "string") parts.push(mat.vertexShader);
  if (typeof mat.fragmentShader === "string") parts.push(mat.fragmentShader);
  if (typeof mat.onBeforeCompile === "function" && mat.onBeforeCompile !== THREE.Material.prototype.onBeforeCompile) {
    parts.push(mat.onBeforeCompile.toString());
  }
  const joined = parts.join("\n");
  const out = [];
  for (const r of DIAGNOSTIC_RULES) {
    const m = r.regex.exec(joined);
    if (m) {
      out.push({
        code: r.code, severity: r.severity, kind: r.kind,
        message: r.message, symbol: m[1] ?? m[0], remediation: r.remediation,
      });
    }
  }
  if (
    mat.isShaderMaterial || mat.isRawShaderMaterial || mat.isMeshToonMaterial ||
    mat.type === "ShaderMaterial" || mat.type === "RawShaderMaterial" || mat.type === "MeshToonMaterial"
  ) {
    out.push({
      code: "T2A_CUSTOM_SHADER_UNLIT_BAKE",
      severity: "warning",
      kind: "custom-shader-unlit",
      message: "Custom ShaderMaterial/ToonMaterial bypasses standard PBR lights and bakes to KHR_materials_unlit.",
      symbol: mat.type,
      remediation: "Use MeshStandardMaterial/MeshPhysicalMaterial or TSL NodeMaterial for full PBR AOVs.",
    });
  }
  return out;
}

export function extractMaterialFactors(mat) {
  const col = mat.color && typeof mat.color.r === "number" ? mat.color : { r: 1, g: 1, b: 1 };
  const em = mat.emissive && typeof mat.emissive.r === "number" ? mat.emissive : { r: 0, g: 0, b: 0 };
  const metal = typeof mat.metalness === "number" ? clamp01(mat.metalness) : 0;
  const rough = typeof mat.roughness === "number" ? clamp01(mat.roughness) : 1;
  return {
    baseColorFactor: [col.r, col.g, col.b, clamp01(mat.opacity ?? 1)],
    metallicFactor: metal,
    roughnessFactor: rough,
    emissiveFactor: [em.r, em.g, em.b],
  };
}

export function isWorldSpaceShader(mat) {
  if (!mat) return false;
  if (
    mat.isShaderMaterial ||
    mat.isRawShaderMaterial ||
    mat.type === "ShaderMaterial" ||
    mat.type === "RawShaderMaterial" ||
    mat.onBeforeCompile !== THREE.Material.prototype.onBeforeCompile
  ) {
    return true;
  }
  return !!(
    mat.isNodeMaterial &&
    (mat.colorNode || mat.positionNode || mat.normalNode || mat.roughnessNode || mat.metalnessNode || mat.emissiveNode)
  );
}

export function buildMaterialSummary(id, mat) {
  const isNode = !!(mat && mat.isNodeMaterial);
  const isUnlit = !!(mat.isShaderMaterial || mat.isRawShaderMaterial || mat.isMeshBasicMaterial || mat.isMeshToonMaterial);
  const { alphaMode, alphaCutoff } = extractAlphaMetadata(mat);
  const { extensions, dispersion } = extractKhrExtensions(mat, isUnlit);
  const factors = extractMaterialFactors(mat);
  return {
    materialId: id,
    name: mat.name || mat.type || id,
    sourceMaterialType: mat.userData?.sourceMaterialType || mat.type || "Material",
    isNodeMaterial: isNode,
    rendererPath: isUnlit ? "unlit" : isNode ? "webgpu-tsl" : "webgl2-mrt",
    alphaMode,
    alphaCutoff,
    doubleSided: mat.side === THREE.DoubleSide,
    usesVertexColors: !!mat.vertexColors,
    usesSourceUvTransform: hasSourceUvTransform(mat),
    usesWorldSpaceShading: isWorldSpaceShader(mat),
    baseColorFactor: factors.baseColorFactor,
    metallicFactor: factors.metallicFactor,
    roughnessFactor: factors.roughnessFactor,
    emissiveFactor: factors.emissiveFactor,
    ...(dispersion !== undefined ? { dispersion } : {}),
    extensions,
    diagnostics: collectShaderDiagnostics(mat),
  };
}

export function boostTexturesForBake(mat, maxAnisotropy) {
  const saved = [];
  if (!mat) return () => {};
  const seen = new Set();
  const seenObjs = new WeakSet();
  const targetAniso = Math.min(16, Math.max(1, Math.floor(maxAnisotropy || 1)));
  const visit = (tex) => {
    if (!tex || !tex.isTexture || seen.has(tex)) return;
    seen.add(tex);
    if (
      targetAniso > 1 &&
      tex.anisotropy < targetAniso &&
      tex.generateMipmaps !== false &&
      tex.minFilter !== THREE.NearestFilter &&
      tex.minFilter !== THREE.LinearFilter
    ) {
      saved.push({ tex, prevAniso: tex.anisotropy });
      tex.anisotropy = targetAniso;
      tex.needsUpdate = true;
    }
  };
  const walkNode = (node, depth) => {
    if (!node || typeof node !== "object" || depth > 12 || seenObjs.has(node)) return;
    seenObjs.add(node);
    if (node.isTexture) { visit(node); return; }
    if (node.value && node.value.isTexture) visit(node.value);
    for (const v of Object.values(node)) {
      if (v && typeof v === "object") {
        if (v.isTexture) visit(v);
        else if (v.isNode || Array.isArray(v)) walkNode(v, depth + 1);
      }
    }
  };
  for (const val of Object.values(mat)) {
    if (val?.isTexture) visit(val);
    else if (val?.isNode) walkNode(val, 0);
  }
  if (mat.uniforms) {
    for (const u of Object.values(mat.uniforms)) visit(u?.value);
  }
  return () => {
    for (const s of saved) {
      s.tex.anisotropy = s.prevAniso;
      s.tex.needsUpdate = true;
    }
  };
}
