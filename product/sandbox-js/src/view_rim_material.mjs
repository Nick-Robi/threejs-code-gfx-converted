export const VIEW_RIM_VERTEX_PARS = `
varying vec3 vT2aRimViewPos;
varying vec3 vT2aRimNormal;
`;

export const VIEW_RIM_VERTEX_MAIN = `
vT2aRimViewPos = -mvPosition.xyz;
vec3 t2aRimNormal = normal;
#ifdef USE_INSTANCING
  t2aRimNormal = transpose(inverse(mat3(instanceMatrix))) * t2aRimNormal;
#endif
vT2aRimNormal = normalMatrix * t2aRimNormal;
`;

export const VIEW_RIM_FRAGMENT_PARS = `
uniform vec3 uT2aRimColor;
uniform float uT2aRimPower;
uniform vec2 uT2aRimFlags;
varying vec3 vT2aRimViewPos;
varying vec3 vT2aRimNormal;
vec3 t2aRimToSrgb(vec3 c) {
  return mix(c * 12.92, 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c));
}
vec3 t2aRimToLinear(vec3 c) {
  return mix(c / 12.92, pow((max(c, vec3(0.0)) + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
}
`;

export const VIEW_RIM_FRAGMENT_MAIN = `
{
  float t2aRimNv = dot(normalize(vT2aRimNormal), normalize(vT2aRimViewPos));
  t2aRimNv = uT2aRimFlags.y > 0.5 ? abs(t2aRimNv) : max(t2aRimNv, 0.0);
  vec3 t2aRim = uT2aRimColor * pow(clamp(1.0 - t2aRimNv, 0.0, 1.0), uT2aRimPower);
  diffuseColor.rgb = uT2aRimFlags.x > 0.5 ? t2aRimToLinear(t2aRimToSrgb(diffuseColor.rgb) + t2aRim) : diffuseColor.rgb + t2aRim;
}
`;

export function readViewRim(material) {
  const rim = material?.userData?.three2assetViewRim;
  const ok = rim && rim.model === "fresnel-additive" && Array.isArray(rim.color) && rim.color.length === 3
    && [0, 1, 2].every(i => Number.isFinite(rim.color[i]))
    && Number.isFinite(rim.strength) && rim.strength > 0 && Number.isFinite(rim.power) && rim.power > 0;
  return ok ? rim : null;
}

export function patchViewRimShader(shader, rim) {
  shader.uniforms.uT2aRimColor = { value: rim.color.map((c) => c * rim.strength) };
  shader.uniforms.uT2aRimPower = { value: rim.power };
  shader.uniforms.uT2aRimFlags = { value: [rim.colorSpace === "srgb" ? 1 : 0, rim.backface === "abs" ? 1 : 0] };
  shader.vertexShader = shader.vertexShader
    .replace("#include <common>", `#include <common>\n${VIEW_RIM_VERTEX_PARS}`)
    .replace("#include <project_vertex>", `#include <project_vertex>\n${VIEW_RIM_VERTEX_MAIN}`);
  shader.fragmentShader = shader.fragmentShader
    .replace("#include <common>", `#include <common>\n${VIEW_RIM_FRAGMENT_PARS}`)
    .replace("#include <color_fragment>", `#include <color_fragment>\n${VIEW_RIM_FRAGMENT_MAIN}`);
}

export function applyViewRimToMaterial(material) {
  const rim = readViewRim(material);
  if (!rim || material.userData.three2assetViewRimApplied) return false;
  material.userData.three2assetViewRimApplied = true;
  material.toneMapped = rim.toneMapped !== false;
  material.onBeforeCompile = (shader) => patchViewRimShader(shader, rim);
  material.customProgramCacheKey = () => "three2asset-view-rim";
  material.needsUpdate = true;
  return true;
}

export function applySourceToneMapping(material) {
  if (material.userData?.three2assetToneMapped !== false || material.toneMapped === false) return false;
  material.toneMapped = false;
  material.needsUpdate = true;
  return true;
}

export function applyViewRimToScene(root) {
  let applied = 0;
  root.traverse((obj) => {
    const mats = Array.isArray(obj.material) ? obj.material : obj.material ? [obj.material] : [];
    for (const mat of mats) {
      applySourceToneMapping(mat);
      if (applyViewRimToMaterial(mat)) applied += 1;
    }
  });
  return applied;
}
