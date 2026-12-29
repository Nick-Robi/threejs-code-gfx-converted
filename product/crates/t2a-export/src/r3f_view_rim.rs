use std::fs;
use std::path::{Path, PathBuf};

use t2a_types::{T2aError, T2aResult};

const VIEW_RIM_MODULE: &str = include_str!("../../../sandbox-js/src/view_rim_material.mjs");
const VIEW_RIM_EXTRAS_KEY: &str = "\"three2assetViewRim\"";
const TONE_MAPPED_EXTRAS_KEY: &str = "\"three2assetToneMapped\"";
pub const WEB_MATERIAL_RUNTIME_FILE: &str = "three2asset-materials.mjs";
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

const TONE_HELPER_TS: &str = r##"export function applyThree2AssetToneMapping(material: THREE.Material): void {
  if (material.userData.three2assetToneMapped === false) material.toneMapped = false;
}

"##;

fn gltf_has_material_extras(doc: &gltf::Gltf, key: &str) -> bool {
    doc.as_json()
        .materials
        .iter()
        .any(|mat| mat.extras.as_ref().is_some_and(|raw| raw.get().contains(key)))
}

pub fn gltf_has_view_rim(doc: &gltf::Gltf) -> bool {
    gltf_has_material_extras(doc, VIEW_RIM_EXTRAS_KEY)
}

pub fn gltf_has_tone_mapping_flag(doc: &gltf::Gltf) -> bool {
    gltf_has_material_extras(doc, TONE_MAPPED_EXTRAS_KEY)
}

pub fn write_web_material_runtime(glb_path: &Path) -> T2aResult<Option<PathBuf>> {
    let bytes = fs::read(glb_path)?;
    let doc = gltf::Gltf::from_slice_without_validation(&bytes)
        .map_err(|err| T2aError::Export(format!("failed to parse GLB for web material runtime: {err}")))?;
    let Some(dir) = glb_path.parent() else {
        return Ok(None);
    };
    let module_path = dir.join(WEB_MATERIAL_RUNTIME_FILE);
    if !gltf_has_view_rim(&doc) && !gltf_has_tone_mapping_flag(&doc) {
        if module_path.is_file() {
            fs::remove_file(&module_path)?;
        }
        return Ok(None);
    }
    fs::write(&module_path, view_rim_runtime_module_js())?;
    Ok(Some(module_path))
}

pub(crate) fn push_view_rim_helper(doc: &gltf::Gltf, tsx: &mut String) {
    if gltf_has_tone_mapping_flag(doc) {
        tsx.push_str(TONE_HELPER_TS);
    }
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
    for (present, helper) in [
        (gltf_has_tone_mapping_flag(doc), "applyThree2AssetToneMapping"),
        (gltf_has_view_rim(doc), "applyThree2AssetViewRim"),
    ] {
        if present {
            tsx.push_str(&format!(
                "  React.useMemo(() => Object.values(materials).forEach({helper}), [materials]);\n"
            ));
        }
    }
}
