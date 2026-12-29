use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;

use gltf::binary::{Glb, Header};
use serde_json::Value;
use t2a_types::{T2aError, T2aResult};

use crate::glb_image_roles::mesh_primitives;

const ALPHA_KEYS: [&str; 2] = ["alphaMode", "alphaCutoff"];

fn read_glb_json(path: &Path) -> T2aResult<Value> {
    let mut file = fs::File::open(path)?;
    let mut head = [0u8; 20];
    file.read_exact(&mut head)?;
    if &head[0..4] != b"glTF" || &head[16..20] != b"JSON" {
        return Err(T2aError::Export(format!(
            "'{}' is not a GLB with a leading JSON chunk",
            path.display()
        )));
    }
    let json_len = u32::from_le_bytes([head[12], head[13], head[14], head[15]]) as usize;
    let mut json = vec![0u8; json_len];
    file.read_exact(&mut json)?;
    Ok(serde_json::from_slice(&json)?)
}

fn material_slice(root: &Value) -> &[Value] {
    root.get("materials")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn referenced_materials(root: &Value) -> BTreeSet<usize> {
    mesh_primitives(root)
        .filter_map(|prim| prim.get("material").and_then(Value::as_u64))
        .map(|idx| idx as usize)
        .collect()
}

fn index_by_name(materials: &[Value]) -> BTreeMap<String, Vec<usize>> {
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, mat) in materials.iter().enumerate() {
        if let Some(name) = mat.get("name").and_then(Value::as_str) {
            out.entry(name.to_string()).or_default().push(idx);
        }
    }
    out
}

fn is_blended_or_masked(mat: &Value) -> bool {
    mat.get("alphaMode")
        .and_then(Value::as_str)
        .is_some_and(|mode| mode != "OPAQUE")
}

fn same_alpha_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() <= 1.0e-6,
        _ => a == b,
    }
}

fn unique_index(index: &BTreeMap<String, Vec<usize>>, name: &str) -> Option<usize> {
    index
        .get(name)
        .filter(|hits| hits.len() == 1)
        .map(|hits| hits[0])
}

pub(crate) fn restore_alpha_semantics(source: &Value, packed: &mut Value) -> T2aResult<usize> {
    let src_mats = material_slice(source);
    let used = referenced_materials(source);
    let wanted: Vec<usize> = (0..src_mats.len())
        .filter(|idx| used.contains(idx) && is_blended_or_masked(&src_mats[*idx]))
        .collect();
    if wanted.is_empty() {
        return Ok(0);
    }
    let src_names = index_by_name(src_mats);
    let packed_names = index_by_name(material_slice(packed));
    let packed_mats = packed
        .get_mut("materials")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| T2aError::Export("gltfpack output dropped every material".to_string()))?;
    let same_len = packed_mats.len() == src_mats.len();

    let mut restored = 0usize;
    for idx in wanted {
        let src = &src_mats[idx];
        let name = src.get("name").and_then(Value::as_str).unwrap_or("");
        let by_name = unique_index(&src_names, name).and_then(|_| unique_index(&packed_names, name));
        let target = by_name.or(if same_len { Some(idx) } else { None });
        let dst = target
            .and_then(|t| packed_mats.get_mut(t))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| {
                T2aError::Export(format!(
                    "gltfpack output has no unambiguous counterpart for alpha material #{idx} '{name}'"
                ))
            })?;
        let mut changed = false;
        for key in ALPHA_KEYS {
            match src.get(key) {
                Some(want) => {
                    if !dst.get(key).is_some_and(|have| same_alpha_value(have, want)) {
                        dst.insert(key.to_string(), want.clone());
                        changed = true;
                    }
                }
                None => changed |= dst.remove(key).is_some(),
            }
        }
        restored += usize::from(changed);
    }
    Ok(restored)
}

// WHY(compat): `gltfpack` 1.3 demotes BLEND/MASK to OPAQUE when baseColor alpha is solid, breaking depth-write and transmission sorting.
pub(crate) fn restore_material_alpha_semantics(source_glb: &Path, packed_glb: &Path) -> T2aResult<usize> {
    let source = read_glb_json(source_glb)?;
    if !material_slice(&source).iter().any(is_blended_or_masked) {
        return Ok(0);
    }
    let packed_bytes = fs::read(packed_glb)?;
    let glb = Glb::from_slice(&packed_bytes)
        .map_err(|err| T2aError::Export(format!("invalid gltfpack GLB container: {err}")))?;
    let mut packed: Value = serde_json::from_slice(&glb.json)?;
    let restored = restore_alpha_semantics(&source, &mut packed)?;
    if restored == 0 {
        return Ok(0);
    }
    let out = Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: Cow::Owned(serde_json::to_vec(&packed)?),
        bin: glb.bin,
    }
    .to_vec()
    .map_err(|err| T2aError::Export(format!("GLB rebuild failed: {err}")))?;
    fs::write(packed_glb, out)?;
    Ok(restored)
}
