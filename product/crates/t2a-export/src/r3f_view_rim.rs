const VIEW_RIM_MODULE: &str = include_str!("../../../sandbox-js/src/view_rim_material.mjs");
const VIEW_RIM_EXTRAS_KEY: &str = "\"three2assetViewRim\"";
const GLSL_CONSTS: [&str; 4] = [
    "VIEW_RIM_VERTEX_PARS",
    "VIEW_RIM_VERTEX_MAIN",
    "VIEW_RIM_FRAGMENT_PARS",
    "VIEW_RIM_FRAGMENT_MAIN",
];

const HELPER_TS: &str = r##"type Three2AssetViewRim = {
  model: string;
  color: [number, number, number];
  strength: number;
  power: number;
  colorSpace: "srgb" | "linear";
  backface: "clamp" | "abs";
  toneMapped: boolean;
};

export function applyThree2AssetViewRim(material: THREE.Material): void {
  const rim = material.userData.three2assetViewRim as Three2AssetViewRim | undefined;
  if (!rim || rim.model !== "fresnel-additive" || material.userData.three2assetViewRimApplied) return;
  material.userData.three2assetViewRimApplied = true;
  material.toneMapped = rim.toneMapped !== false;
  material.onBeforeCompile = (shader) => {
    shader.uniforms.uT2aRimColor = { value: new THREE.Vector3(...rim.color).multiplyScalar(rim.strength) };
    shader.uniforms.uT2aRimPower = { value: rim.power };
    shader.uniforms.uT2aRimFlags = { value: new THREE.Vector2(rim.colorSpace === "srgb" ? 1 : 0, rim.backface === "abs" ? 1 : 0) };
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", `#include <common>\n${VIEW_RIM_VERTEX_PARS}`)
      .replace("#include <project_vertex>", `#include <project_vertex>\n${VIEW_RIM_VERTEX_MAIN}`);
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <common>", `#include <common>\n${VIEW_RIM_FRAGMENT_PARS}`)
      .replace("#include <color_fragment>", `#include <color_fragment>\n${VIEW_RIM_FRAGMENT_MAIN}`);
  };
  material.customProgramCacheKey = () => "three2asset-view-rim";
  material.needsUpdate = true;
}

"##;

pub fn view_rim_runtime_module_js() -> String {
    VIEW_RIM_MODULE.replace('\r', "")
}

pub fn view_rim_glsl_const(name: &str) -> Option<String> {
    let marker = format!("export const {name} = `");
    let (_, rest) = VIEW_RIM_MODULE.split_once(marker.as_str())?;
    let (body, _) = rest.split_once('`')?;
    Some(body.replace('\r', ""))
}

pub fn gltf_has_view_rim(doc: &gltf::Gltf) -> bool {
    doc.as_json().materials.iter().any(|mat| {
        mat.extras
            .as_ref()
            .is_some_and(|raw| raw.get().contains(VIEW_RIM_EXTRAS_KEY))
    })
}

pub(crate) fn push_view_rim_helper(doc: &gltf::Gltf, tsx: &mut String) {
    if !gltf_has_view_rim(doc) {
        return;
    }
    for name in GLSL_CONSTS {
        let body = view_rim_glsl_const(name).unwrap_or_default();
        tsx.push_str(&format!("const {name} = `{body}`;\n\n"));
    }
    tsx.push_str(HELPER_TS);
}

pub(crate) fn push_view_rim_hook(doc: &gltf::Gltf, tsx: &mut String) {
    if gltf_has_view_rim(doc) {
        tsx.push_str(
            "  React.useMemo(() => Object.values(materials).forEach(applyThree2AssetViewRim), [materials]);\n",
        );
    }
}
