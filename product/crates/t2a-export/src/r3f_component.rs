use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use t2a_types::{T2aError, T2aResult};

use crate::r3f_view_rim::{push_view_rim_helper, push_view_rim_hook};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R3fComponentBundle {
    pub component_name: String,
    pub tsx_path: PathBuf,
    pub glb_rel_path: String,
}

pub fn sanitize_component_name(raw: &str) -> String {
    let mut out = String::new();
    let mut cap = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap {
                out.push(ch.to_ascii_uppercase());
                cap = false;
            } else {
                out.push(ch);
            }
        } else {
            cap = true;
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "Asset");
    }
    out
}

fn sanitize_three_node_name(raw: &str) -> String {
    // WHY(compat): `sanitize_three_node_name` mirrors Three.js PropertyBinding.sanitizeNodeName so useGLTF node keys match runtime.
    raw.chars()
        .filter(|c| !matches!(c, '[' | ']' | '.' | ':' | '/'))
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect()
}

fn build_loader_node_names(doc: &gltf::Gltf) -> HashMap<usize, String> {
    let mut used: HashMap<String, u32> = HashMap::new();
    let mut out = HashMap::new();
    for node in doc.nodes() {
        let raw = node
            .name()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                node.mesh().map(|m| {
                    m.name()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("mesh_{}", m.index()))
                })
            })
            .unwrap_or_default();
        let base = sanitize_three_node_name(&raw);
        if base.is_empty() {
            out.insert(node.index(), format!("Node_{}", node.index()));
            continue;
        }
        let assigned = match used.get(&base).copied() {
            None => {
                used.insert(base.clone(), 0);
                base
            }
            Some(mut count) => loop {
                count += 1;
                let cand = format!("{base}_{count}");
                if !used.contains_key(&cand) {
                    used.insert(base.clone(), count);
                    used.insert(cand.clone(), 0);
                    break cand;
                }
            },
        };
        out.insert(node.index(), assigned);
    }
    out
}

fn build_loader_material_names(doc: &gltf::Gltf) -> Vec<String> {
    let mut used: HashMap<String, u32> = HashMap::new();
    doc.as_json()
        .materials
        .iter()
        .enumerate()
        .map(|(idx, mat)| {
            let base = mat.name.as_deref().filter(|s| !s.is_empty())
                .map_or_else(|| format!("Material_{idx}"), str::to_string);
            let Some(mut count) = used.get(&base).copied() else {
                used.insert(base.clone(), 0);
                return base;
            };
            loop {
                count += 1;
                let cand = format!("{base}_{count}");
                if !used.contains_key(&cand) {
                    used.insert(base, count);
                    used.insert(cand.clone(), 0);
                    return cand;
                }
            }
        })
        .collect()
}

fn format_prop_key(name: &str) -> String {
    let valid = !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if valid {
        format!(".{name}")
    } else {
        format!("[{}]", serde_json::to_string(name).unwrap_or_else(|_| "\"\"".to_string()))
    }
}

fn format_ts_key(name: &str) -> String {
    let valid = !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if valid {
        name.to_string()
    } else {
        serde_json::to_string(name).unwrap_or_else(|_| "\"\"".to_string())
    }
}

fn fmt_f32(v: f32) -> String {
    if !v.is_finite() || v.abs() < 1e-12 {
        "0".to_string()
    } else {
        format!("{v}")
    }
}

fn fmt_vec3(v: [f32; 3]) -> String {
    format!("[{}, {}, {}]", fmt_f32(v[0]), fmt_f32(v[1]), fmt_f32(v[2]))
}

fn fmt_quat(q: [f32; 4]) -> String {
    format!(
        "[{}, {}, {}, {}]",
        fmt_f32(q[0]),
        fmt_f32(q[1]),
        fmt_f32(q[2]),
        fmt_f32(q[3])
    )
}

fn is_zero_vec3(v: [f32; 3]) -> bool {
    v.iter().all(|c| c.abs() <= 1e-5)
}

fn is_one_vec3(v: [f32; 3]) -> bool {
    v.iter().all(|c| (c - 1.0).abs() <= 1e-5)
}

fn is_id_quat(q: [f32; 4]) -> bool {
    q[0].abs() <= 1e-5 && q[1].abs() <= 1e-5 && q[2].abs() <= 1e-5 && (q[3].abs() - 1.0).abs() <= 1e-5
}

fn node_has_renderable(node: &gltf::Node<'_>, has_skinned: bool) -> bool {
    if node.mesh().is_some() {
        return true;
    }
    if has_skinned && node.name() == Some("T2A_SkeletonRoot") {
        return true;
    }
    node.children().any(|c| node_has_renderable(&c, has_skinned))
}

fn emit_node_jsx(
    node: gltf::Node<'_>,
    indent: usize,
    has_skinned: bool,
    loader_names: &HashMap<usize, String>,
    mat_names: &[String],
    out: &mut String,
) {
    if !node_has_renderable(&node, has_skinned) {
        return;
    }
    let pad = " ".repeat(indent);
    let raw_name = node.name().unwrap_or("Node");
    let loader_key = loader_names
        .get(&node.index())
        .map(String::as_str)
        .unwrap_or(raw_name);
    let (t, r, s) = node.transform().decomposed();
    let mut trs = String::new();
    if !is_zero_vec3(t) {
        trs.push_str(&format!(" position={{{}}}", fmt_vec3(t)));
    }
    if !is_id_quat(r) {
        trs.push_str(&format!(" quaternion={{{}}}", fmt_quat(r)));
    }
    if !is_one_vec3(s) {
        trs.push_str(&format!(" scale={{{}}}", fmt_vec3(s)));
    }

    if has_skinned && raw_name == "T2A_SkeletonRoot" {
        out.push_str(&format!(
            "{pad}<primitive object={{nodes{}}} />\n",
            format_prop_key(loader_key)
        ));
        return;
    }

    let renderable_children: Vec<_> = node
        .children()
        .filter(|c| node_has_renderable(c, has_skinned))
        .collect();

    if let Some(mesh) = node.mesh() {
        let mat_name = mesh
            .primitives()
            .next()
            .and_then(|p| p.material().index())
            .and_then(|i| mat_names.get(i))
            .map(String::as_str)
            .unwrap_or("Material");
        let n_acc = format_prop_key(loader_key);
        let m_acc = format_prop_key(mat_name);
        let name_lit = serde_json::to_string(loader_key).unwrap_or_else(|_| "\"\"".to_string());
        let tag = if node.skin().is_some() {
            format!(
                "<skinnedMesh name={name_lit} geometry={{nodes{n_acc}.geometry}} material={{materials{m_acc}}} skeleton={{nodes{n_acc}.skeleton}} castShadow receiveShadow"
            )
        } else {
            format!(
                "<mesh name={name_lit} geometry={{nodes{n_acc}.geometry}} material={{materials{m_acc}}} castShadow receiveShadow"
            )
        };
        if renderable_children.is_empty() {
            out.push_str(&format!("{pad}{tag}{trs} />\n"));
        } else {
            out.push_str(&format!("{pad}<group name={name_lit}{trs}>\n"));
            out.push_str(&format!("{pad}  {tag} />\n"));
            for ch in renderable_children {
                emit_node_jsx(ch, indent + 2, has_skinned, loader_names, mat_names, out);
            }
            out.push_str(&format!("{pad}</group>\n"));
        }
        return;
    }

    out.push_str(&format!(
        "{pad}<group name={}{trs}>\n",
        serde_json::to_string(loader_key).unwrap_or_else(|_| "\"\"".to_string()),
    ));
    for ch in renderable_children {
        emit_node_jsx(ch, indent + 2, has_skinned, loader_names, mat_names, out);
    }
    out.push_str(&format!("{pad}</group>\n"));
}

pub fn render_r3f_component_tsx(
    glb_bytes: &[u8],
    asset_name: &str,
    glb_rel_path: &str,
) -> T2aResult<(String, String)> {
    // WHY(compat): Meshopt-packed R3F GLBs declare meshopt extensions unknown to strict gltf validation, requiring `from_slice_without_validation`.
    let doc = gltf::Gltf::from_slice_without_validation(glb_bytes)
        .map_err(|err| T2aError::Export(format!("failed to parse GLB for R3F component: {err}")))?;
    let comp = sanitize_component_name(asset_name);
    let loader_names = build_loader_node_names(&doc);
    let mat_names = build_loader_material_names(&doc);

    let mut node_types: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut mat_types: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut has_skinned = false;

    for node in doc.nodes() {
        let Some(loader_key) = loader_names.get(&node.index()) else {
            continue;
        };
        let ty = if node.skin().is_some() {
            has_skinned = true;
            "THREE.SkinnedMesh"
        } else if node.mesh().is_some() {
            "THREE.Mesh"
        } else if node.name() == Some("T2A_SkeletonRoot") {
            "THREE.Object3D"
        } else {
            continue;
        };
        node_types.insert(loader_key.clone(), ty);
    }

    for (idx, mat) in doc.as_json().materials.iter().enumerate() {
        let name = mat_names[idx].as_str();
        let ext_val = mat
            .extensions
            .as_ref()
            .and_then(|e| serde_json::to_value(e).ok());
        let has_ext = |key: &str| {
            ext_val
                .as_ref()
                .and_then(|v| v.get(key))
                .is_some_and(|v| !v.is_null())
        };
        let ty = if has_ext("KHR_materials_unlit") {
            "THREE.MeshBasicMaterial"
        } else if has_ext("KHR_materials_transmission")
            || has_ext("KHR_materials_volume")
            || has_ext("KHR_materials_ior")
            || has_ext("KHR_materials_specular")
            || has_ext("KHR_materials_clearcoat")
            || has_ext("KHR_materials_sheen")
            || has_ext("KHR_materials_iridescence")
            || has_ext("KHR_materials_anisotropy")
        {
            "THREE.MeshPhysicalMaterial"
        } else {
            "THREE.MeshStandardMaterial"
        };
        mat_types.insert(name.to_string(), ty);
    }
    if doc.meshes().any(|m| m.primitives().next().is_some_and(|p| p.material().index().is_none())) {
        mat_types.entry("Material".to_string()).or_insert("THREE.MeshStandardMaterial");
    }

    let mut tsx = String::new();
    tsx.push_str("import React from \"react\";\n");
    tsx.push_str("import * as THREE from \"three\";\n");
    tsx.push_str("import type { ThreeElements } from \"@react-three/fiber\";\n");
    tsx.push_str("import { useGLTF } from \"@react-three/drei\";\n");
    tsx.push_str("import type { GLTF } from \"three-stdlib\";\n\n");
    tsx.push_str(&format!("type {comp}GLTFResult = GLTF & {{\n  nodes: {{\n"));
    for (name, ty) in &node_types {
        tsx.push_str(&format!("    {}: {ty};\n", format_ts_key(name)));
    }
    tsx.push_str("  };\n  materials: {\n");
    for (name, ty) in &mat_types {
        tsx.push_str(&format!("    {}: {ty};\n", format_ts_key(name)));
    }
    let url_lit = serde_json::to_string(glb_rel_path)?;
    tsx.push_str("  };\n};\n\n");
    push_view_rim_helper(&doc, &mut tsx);
    tsx.push_str(&format!(
        "export const DEFAULT_MODEL_URL = {url_lit};\n\n"
    ));
    tsx.push_str(&format!(
        "export type {comp}Props = ThreeElements[\"group\"] & {{ modelUrl?: string }};\n\n"
    ));
    tsx.push_str(&format!(
        "export function {comp}({{ modelUrl = DEFAULT_MODEL_URL, ...props }}: {comp}Props) {{\n"
    ));
    tsx.push_str(&format!(
        "  const {{ nodes, materials }} = useGLTF(modelUrl) as unknown as {comp}GLTFResult;\n"
    ));
    push_view_rim_hook(&doc, &mut tsx);
    tsx.push_str("  return (\n    <group {...props} dispose={null}>\n");

    if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
        for root_node in scene.nodes() {
            emit_node_jsx(root_node, 6, has_skinned, &loader_names, &mat_names, &mut tsx);
        }
    }

    tsx.push_str("    </group>\n  );\n}\n\n");
    tsx.push_str("useGLTF.preload(DEFAULT_MODEL_URL);\n\n");
    tsx.push_str(&format!("export default {comp};\n"));
    Ok((comp, tsx))
}

pub fn write_r3f_component_bundle(
    glb_bytes: &[u8],
    asset_name: &str,
    out_dir: &Path,
    glb_rel_path: &str,
) -> T2aResult<R3fComponentBundle> {
    fs::create_dir_all(out_dir)?;
    let (component_name, tsx) = render_r3f_component_tsx(glb_bytes, asset_name, glb_rel_path)?;
    let tsx_path = out_dir.join(format!("{component_name}.tsx"));
    fs::write(&tsx_path, tsx)?;
    Ok(R3fComponentBundle {
        component_name,
        tsx_path,
        glb_rel_path: glb_rel_path.to_string(),
    })
}
