import { THREE } from "./vendor_refs.mjs";
import { viewProbeVector } from "./view_rim_fit.mjs";

const VERT_HEADER = `
attribute vec2 aBakeUv;
attribute vec4 aBakeTangent;
uniform vec4 uT2aUvScaleBias;
varying vec3 vT2aGeoNormal;
varying vec3 vT2aGeoTangent;
varying float vT2aTangentSign;
varying vec3 vT2aWorldPos;
varying vec2 vT2aBakeUv;
`;
const VERT_PBR = `
#include <worldpos_vertex>
vT2aGeoNormal = normalize(transformedNormal);
vec3 t2aBakeT = (modelViewMatrix * vec4(aBakeTangent.xyz, 0.0)).xyz;
float t2aBakeTLen = length(t2aBakeT);
vT2aGeoTangent = t2aBakeTLen > 1e-5 ? (t2aBakeT / t2aBakeTLen) : vec3(0.0);
vT2aTangentSign = aBakeTangent.w;
vT2aWorldPos = mvPosition.xyz;
vT2aBakeUv = aBakeUv;
`;
const VERT_UNLIT = `
vT2aGeoNormal = vec3(0.0, 0.0, 1.0);
vT2aGeoTangent = vec3(0.0);
vT2aTangentSign = 1.0;
vT2aWorldPos = mvPosition.xyz;
vT2aBakeUv = aBakeUv;
`;
const MRT_OUTS = `
layout(location = 1) out highp vec4 t2aNormalOut;
layout(location = 2) out highp vec4 t2aOrmOut;
layout(location = 3) out highp vec4 t2aEmissiveOut;
layout(location = 4) out highp vec4 t2aCoverageOut;
`;
const FRAG_HELPER = `
varying vec3 vT2aGeoNormal;
varying vec3 vT2aGeoTangent;
varying float vT2aTangentSign;
varying vec3 vT2aWorldPos;
varying vec2 vT2aBakeUv;
uniform int uT2aBakeChannel;
void t2aComputeBakeTbn(out vec3 tVec, out vec3 bVec, out vec3 gN) {
  gN = normalize(vT2aGeoNormal);
  if (dot(vT2aGeoTangent, vT2aGeoTangent) > 0.25) {
    tVec = vT2aGeoTangent - gN * dot(vT2aGeoTangent, gN);
    float tLen = length(tVec);
    tVec = tLen > 1e-5 ? (tVec / tLen) : vec3(1.0, 0.0, 0.0);
    bVec = normalize(cross(gN, tVec) * vT2aTangentSign);
  } else {
    vec3 dp1 = dFdx(vT2aWorldPos);
    vec3 dp2 = dFdy(vT2aWorldPos);
    vec2 duv1 = dFdx(vT2aBakeUv);
    vec2 duv2 = dFdy(vT2aBakeUv);
    vec3 dp2perp = cross(dp2, gN);
    vec3 dp1perp = cross(gN, dp1);
    vec3 T = dp2perp * duv1.x + dp1perp * duv2.x;
    vec3 B = dp2perp * duv1.y + dp1perp * duv2.y;
    float invMax = max(dot(T, T), dot(B, B));
    if (invMax > 1e-10) {
      float s = inversesqrt(invMax);
      tVec = normalize(T * s);
      bVec = normalize(B * s);
    } else {
      vec3 up = abs(gN.z) < 0.999 ? vec3(0.0, 0.0, 1.0) : vec3(1.0, 0.0, 0.0);
      tVec = normalize(cross(up, gN));
      bVec = cross(gN, tVec);
    }
  }
}
vec3 t2aProjectToTangentSpace(vec3 perturbedN) {
  vec3 tVec; vec3 bVec; vec3 gN;
  t2aComputeBakeTbn(tVec, bVec, gN);
  vec3 pN = normalize(perturbedN);
  float nDot = dot(pN, gN);
  if (nDot < 0.0) pN = -pN;
  return normalize(vec3(dot(pN, tVec), dot(pN, bVec), dot(pN, gN))) * 0.5 + 0.5;
}
vec2 t2aProjectAnisoToBakeTangent(vec3 anisoWorld) {
  vec3 tVec; vec3 bVec; vec3 gN;
  t2aComputeBakeTbn(tVec, bVec, gN);
  vec2 av = vec2(dot(anisoWorld, tVec), dot(anisoWorld, bVec));
  float l = length(av);
  return l > 1e-5 ? (av / l) : vec2(1.0, 0.0);
}
`;

const EXTRA_DISPATCH_GLSL = `
if (uT2aBakeChannel == 5) {
  float cc = 0.0; float ccr = 0.0;
  #ifdef USE_CLEARCOAT
    cc = clearcoat; ccr = clearcoatRoughness;
    #ifdef USE_CLEARCOATMAP
      cc *= texture2D(clearcoatMap, vClearcoatMapUv).x;
    #endif
    #ifdef USE_CLEARCOAT_ROUGHNESSMAP
      ccr *= texture2D(clearcoatRoughnessMap, vClearcoatRoughnessMapUv).y;
    #endif
  #endif
  gl_FragColor = vec4(clamp(cc, 0.0, 1.0), clamp(ccr, 0.0, 1.0), 0.0, 1.0);
  return;
} else if (uT2aBakeChannel == 6) {
  vec3 ccn = vec3(0.5, 0.5, 1.0);
  #ifdef USE_CLEARCOAT
    ccn = t2aProjectToTangentSpace(clearcoatNormal);
  #endif
  gl_FragColor = vec4(ccn, 1.0);
  return;
} else if (uT2aBakeChannel == 7) {
  float tr = 0.0; float th = 1.0;
  #ifdef USE_TRANSMISSION
    tr = transmission;
    #ifdef USE_TRANSMISSIONMAP
      tr *= texture2D(transmissionMap, vTransmissionMapUv).r;
    #endif
    #ifdef USE_THICKNESSMAP
      th = texture2D(thicknessMap, vThicknessMapUv).g;
    #endif
  #endif
  gl_FragColor = vec4(clamp(tr, 0.0, 1.0), clamp(th, 0.0, 1.0), 0.0, 1.0);
  return;
} else if (uT2aBakeChannel == 8) {
  vec3 sc = vec3(0.0); float sr = 1.0;
  #ifdef USE_SHEEN
    sc = sheenColor; sr = clamp(sheenRoughness, 0.0001, 1.0);
    #ifdef USE_SHEEN_COLORMAP
      sc *= texture2D(sheenColorMap, vSheenColorMapUv).rgb;
    #endif
    #ifdef USE_SHEEN_ROUGHNESSMAP
      sr *= texture2D(sheenRoughnessMap, vSheenRoughnessMapUv).a;
    #endif
  #endif
  gl_FragColor = vec4(max(sc, vec3(0.0)), clamp(sr, 0.0, 1.0));
  return;
} else if (uT2aBakeChannel == 9) {
  float ir = 0.0; float it = 1.0;
  #ifdef USE_IRIDESCENCE
    ir = iridescence;
    #ifdef USE_IRIDESCENCEMAP
      ir *= texture2D(iridescenceMap, vIridescenceMapUv).r;
    #endif
    #ifdef USE_IRIDESCENCE_THICKNESSMAP
      it = texture2D(iridescenceThicknessMap, vIridescenceThicknessMapUv).g;
    #endif
  #endif
  gl_FragColor = vec4(clamp(ir, 0.0, 1.0), clamp(it, 0.0, 1.0), 0.0, 1.0);
  return;
} else if (uT2aBakeChannel == 10) {
  vec2 av = vec2(1.0, 0.0); float astr = 0.0;
  #ifdef USE_ANISOTROPY
    #ifdef USE_ANISOTROPYMAP
      mat2 am = mat2(anisotropyVector.x, anisotropyVector.y, -anisotropyVector.y, anisotropyVector.x);
      vec3 ap = texture2D(anisotropyMap, vAnisotropyMapUv).rgb;
      vec2 rawV = am * normalize(2.0 * ap.rg - vec2(1.0)) * ap.b;
    #else
      vec2 rawV = anisotropyVector;
    #endif
    astr = length(rawV);
    vec2 srcDir = astr > 1e-5 ? (rawV / astr) : vec2(1.0, 0.0);
    // WHY(spec): Reproject source-UV anisotropy tangent into the baked MikkTSpace tangent frame.
    vec3 anisoWorld = tbn[0] * srcDir.x + tbn[1] * srcDir.y;
    av = t2aProjectAnisoToBakeTangent(anisoWorld);
  #endif
  gl_FragColor = vec4(av * 0.5 + 0.5, clamp(astr, 0.0, 1.0), 1.0);
  return;
} else if (uT2aBakeChannel == 11) {
  vec3 spc = vec3(1.0); float spi = 1.0;
  #ifdef USE_SPECULAR
    spc = specularColor; spi = specularIntensity;
    #ifdef USE_SPECULAR_COLORMAP
      spc *= texture2D(specularColorMap, vSpecularColorMapUv).rgb;
    #endif
    #ifdef USE_SPECULAR_INTENSITYMAP
      spi *= texture2D(specularIntensityMap, vSpecularIntensityMapUv).a;
    #endif
  #endif
  gl_FragColor = vec4(max(spc, vec3(0.0)), clamp(spi, 0.0, 1.0));
  return;
}
`;

export function classifyCategory(mat) {
  if (mat.isMeshStandardMaterial || mat.isMeshPhysicalMaterial || mat.type === "MeshStandardMaterial" || mat.type === "MeshPhysicalMaterial") return "pbr-standard";
  if (mat.isMeshLambertMaterial || mat.isMeshPhongMaterial || mat.type === "MeshLambertMaterial" || mat.type === "MeshPhongMaterial") return "classic-lit";
  if (mat.isShaderMaterial || mat.isRawShaderMaterial || mat.type === "ShaderMaterial" || mat.type === "RawShaderMaterial") return "custom-shader";
  return "unlit-builtin";
}

export function usesDirectFragColor(mat) {
  if (mat.glslVersion === THREE.GLSL3) return true;
  if (typeof mat.onBeforeCompile === "function" && mat.onBeforeCompile !== THREE.Material.prototype.onBeforeCompile) {
    return /\b(?:gl_FragColor|pc_fragColor|csm_FragColor)\s*=/.test(mat.onBeforeCompile.toString());
  }
  return false;
}

export function appendToShaderMain(src, code) {
  const masked = src.replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, text => " ".repeat(text.length));
  const main = /\bvoid\s+main\s*\(\s*(?:void\s*)?\)\s*\{/.exec(masked);
  if (!main) throw new Error("Cannot locate GLSL main body for baking.");
  const start = main.index + main[0].length;
  let depth = 1;
  for (let i = start; i < masked.length; i++) {
    if (masked[i] === "{") depth++;
    if (masked[i] !== "}" || --depth !== 0) continue;
    if (/\breturn\b/.test(masked.slice(start, i))) throw new Error("Unsupported early return in GLSL main during baking.");
    return src.slice(0, i) + "\n" + code + "\n" + src.slice(i);
  }
  throw new Error("Unclosed GLSL main body during baking.");
}

function appendUvGlPos(src, extraLines = "") {
  return appendToShaderMain(src, extraLines + "\n  gl_Position = vec4(aBakeUv * uT2aUvScaleBias.xy + uT2aUvScaleBias.zw, 0.0, 1.0);");
}

function insertAfterVersion(src, header) {
  const m = /^(\s*#version[^\n]*\n)/.exec(src);
  return m ? m[1] + header + src.slice(m[1].length) : header + src;
}

const VIEW_PROBE_GLSL = `
uniform vec3 uT2aViewProbe;
vec3 t2aProbeView(vec3 n) {
  vec3 t = normalize(cross(abs(n.y) < 0.9 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0), n));
  return n * uT2aViewProbe.x + (t * cos(uT2aViewProbe.z) + cross(n, t) * sin(uT2aViewProbe.z)) * uT2aViewProbe.y;
}
`;

function patchCustomShaderMaterial(cloned, orig, scaleBiasUniform, viewProbeUniform) {
  const isGlsl3 = orig.isRawShaderMaterial === true && cloned.glslVersion === THREE.GLSL3;
  const attrDecl = (isGlsl3 ? "in vec2 aBakeUv;\n" : "attribute vec2 aBakeUv;\n") + "uniform vec4 uT2aUvScaleBias;\n";
  let vs = cloned.vertexShader;
  let fs = cloned.fragmentShader;
  if (!/\baBakeUv\b/.test(vs)) vs = insertAfterVersion(vs, attrDecl);
  else if (!/\buT2aUvScaleBias\b/.test(vs)) vs = insertAfterVersion(vs, "uniform vec4 uT2aUvScaleBias;\n");
  cloned.uniforms = Object.assign({}, cloned.uniforms || {}, { uT2aUvScaleBias: scaleBiasUniform });
  const usesCamPos = !orig.isRawShaderMaterial && /\bcameraPosition\b/.test(fs + "\n" + vs);
  let extraVert = "";
  if (usesCamPos) {
    const varyings = "varying vec3 vT2aBakeWorldPos;\nvarying vec3 vT2aBakeWorldNormal;\n";
    // WHY(invariant): `uT2aViewProbe` defaults to `viewProbeVector()`, a camera on the normal, so the base bake holds no rim.
    vs = insertAfterVersion(vs, varyings + VIEW_PROBE_GLSL);
    fs = insertAfterVersion(fs, varyings + VIEW_PROBE_GLSL);
    cloned.uniforms.uT2aViewProbe = viewProbeUniform;
    cloned.userData.t2aViewProbeSteerable = true;
    extraVert = `vT2aBakeWorldPos = (modelMatrix * vec4(position, 1.0)).xyz;\nvT2aBakeWorldNormal = mat3(modelMatrix) * normal;`;
    const virtCamFrag = "(vT2aBakeWorldPos + t2aProbeView(length(vT2aBakeWorldNormal) > 1e-5 ? normalize(vT2aBakeWorldNormal) : vec3(0.0, 0.0, 1.0)) * 3.0)";
    const virtCamVert = "((modelMatrix * vec4(position, 1.0)).xyz + t2aProbeView(normalize(mat3(modelMatrix) * normal + vec3(0.0, 0.0, 1e-5))) * 3.0)";
    fs = fs.replace(/\bcameraPosition\b/g, virtCamFrag);
    vs = vs.replace(/\bcameraPosition\b/g, virtCamVert);
  }
  cloned.vertexShader = appendUvGlPos(vs, extraVert);
  cloned.fragmentShader = fs;
  cloned.needsUpdate = true;
}

function buildChannelSnippet(cat, useMrt, matType) {
  const outBlock = useMrt
    ? `gl_FragColor = t2aBaseOut; t2aNormalOut = t2aNormVal; t2aOrmOut = t2aOrmVal; t2aEmissiveOut = t2aEmitVal; t2aCoverageOut = t2aCovVal; return;`
    : `${EXTRA_DISPATCH_GLSL}
if (uT2aBakeChannel == 0) { gl_FragColor = t2aBaseOut; }
else if (uT2aBakeChannel == 1) { gl_FragColor = t2aNormVal; }
else if (uT2aBakeChannel == 2) { gl_FragColor = t2aOrmVal; }
else if (uT2aBakeChannel == 3) { gl_FragColor = t2aEmitVal; }
else { gl_FragColor = t2aCovVal; }
return;`;
  if (cat === "pbr-standard" || cat === "classic-lit") {
    const roughExpr = cat === "pbr-standard"
      ? "clamp(roughnessFactor, 0.0, 1.0)"
      : matType === "MeshPhongMaterial"
        ? "clamp(mix(0.95, pow(2.0 / (max(shininess, 0.0) + 2.0), 0.25), smoothstep(0.0, 0.25, max(specular.r, max(specular.g, specular.b)) * specularStrength)), 0.04, 1.0)"
        : "1.0";
    const metalExpr = cat === "pbr-standard" ? "clamp(metalnessFactor, 0.0, 1.0)" : "0.0";
    return `
float t2aAo = 1.0;
#ifdef USE_AOMAP
  t2aAo = clamp((texture2D(aoMap, vAoMapUv).r - 1.0) * aoMapIntensity + 1.0, 0.0, 1.0);
#endif
vec4 t2aBaseOut = vec4(max(diffuseColor.rgb, vec3(0.0)), clamp(diffuseColor.a, 0.0, 1.0));
vec4 t2aNormVal = vec4(t2aProjectToTangentSpace(normal), 1.0);
vec4 t2aOrmVal = vec4(t2aAo, ${roughExpr}, ${metalExpr}, 1.0);
vec4 t2aEmitVal = vec4(max(totalEmissiveRadiance, vec3(0.0)), 1.0);
vec4 t2aCovVal = vec4(1.0, 1.0, 1.0, 1.0);
${outBlock}`;
  }
  const colorExpr = matType === "MeshMatcapMaterial"
    ? "max(outgoingLight, vec3(0.0))"
    : matType === "MeshToonMaterial"
      ? "max(diffuseColor.rgb + totalEmissiveRadiance, vec3(0.0))"
      : "max(diffuseColor.rgb, vec3(0.0))";
  return `
vec4 t2aBaseOut = vec4(${colorExpr}, clamp(diffuseColor.a, 0.0, 1.0));
vec4 t2aNormVal = vec4(0.5, 0.5, 1.0, 1.0);
vec4 t2aOrmVal = vec4(1.0, 1.0, 0.0, 1.0);
vec4 t2aEmitVal = vec4(0.0, 0.0, 0.0, 1.0);
vec4 t2aCovVal = vec4(1.0, 1.0, 1.0, 1.0);
${outBlock}`;
}

export function createPatchedBakeMaterial(orig, cat, useMrt, chanUniform, scaleBiasUniform = { value: new THREE.Vector4(2, 2, -1, -1) }, viewProbeUniform = { value: new THREE.Vector3().fromArray(viewProbeVector()) }) {
  const mat = orig.clone();
  const origObc = orig.onBeforeCompile;
  const cacheKey = orig.customProgramCacheKey?.() ?? orig.type;
  mat.side = THREE.DoubleSide; mat.depthTest = false; mat.depthWrite = false;
  mat.transparent = false; mat.blending = THREE.NoBlending; mat.alphaTest = 0;
  if (cat === "custom-shader") {
    patchCustomShaderMaterial(mat, orig, scaleBiasUniform, viewProbeUniform);
    return mat;
  }
  mat.customProgramCacheKey = () => `t2a-uvbake-${cat}-${useMrt ? "mrt5" : "mp"}-${cacheKey}`;
  mat.onBeforeCompile = (shader, r) => {
    if (typeof origObc === "function" && origObc !== THREE.Material.prototype.onBeforeCompile) origObc.call(mat, shader, r);
    shader.uniforms.uT2aBakeChannel = chanUniform;
    shader.uniforms.uT2aUvScaleBias = scaleBiasUniform;
    shader.vertexShader = shader.vertexShader.replace("#include <common>", `#include <common>\n${VERT_HEADER}`);
    const isLit = cat === "pbr-standard" || cat === "classic-lit";
    if (isLit && shader.vertexShader.includes("#include <worldpos_vertex>")) {
      shader.vertexShader = shader.vertexShader.replace("#include <worldpos_vertex>", VERT_PBR);
    } else if (shader.vertexShader.includes("#include <project_vertex>")) {
      shader.vertexShader = shader.vertexShader.replace("#include <project_vertex>", `#include <project_vertex>\n${isLit ? VERT_PBR.replace("#include <worldpos_vertex>", "") : VERT_UNLIT}`);
    }
    shader.vertexShader = appendUvGlPos(shader.vertexShader);
    const fHead = useMrt ? `${MRT_OUTS}\n${FRAG_HELPER}` : FRAG_HELPER;
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <common>", `#include <common>\n${fHead}`)
      .replace("#include <alphatest_fragment>", "")
      .replace("#include <alphahash_fragment>", "");
    if (shader.fragmentShader.includes("#include <normal_fragment_begin>")) {
      shader.fragmentShader = shader.fragmentShader.replace(
        "#include <normal_fragment_begin>",
        THREE.ShaderChunk.normal_fragment_begin.replace(/float\s+faceDirection\s*=\s*gl_FrontFacing\s*\?\s*1\.0\s*:\s*-\s*1\.0\s*;/, "float faceDirection = 1.0;"),
      );
    }
    const body = buildChannelSnippet(cat, useMrt, orig.type);
    const anchors = ["#include <lights_physical_fragment>", "#include <lights_phong_fragment>", "#include <lights_lambert_fragment>", "#include <lights_toon_fragment>", "#include <opaque_fragment>"];
    let injected = false;
    for (const a of anchors) {
      if (shader.fragmentShader.includes(a)) {
        shader.fragmentShader = shader.fragmentShader.replace(a, `${body}\n${a}`);
        injected = true;
        break;
      }
    }
    if (!injected) shader.fragmentShader = appendToShaderMain(shader.fragmentShader, body);
  };
  mat.needsUpdate = true;
  return mat;
}
