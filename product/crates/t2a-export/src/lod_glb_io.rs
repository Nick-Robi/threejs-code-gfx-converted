use std::borrow::Cow;
use std::collections::BTreeMap;

use glam::{DMat4, DQuat, DVec3};
use gltf::binary::{Glb, Header};
use serde_json::{json, Value};
use t2a_types::{T2aError, T2aResult};

pub(crate) struct LodDoc {
    pub(crate) root: Value,
    pub(crate) bin: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AttrData {
    pub(crate) name: String,
    pub(crate) comp_type: u64,
    pub(crate) kind: String,
    pub(crate) normalized: bool,
    pub(crate) elem_size: usize,
    pub(crate) data: Vec<u8>,
}

impl AttrData {
    pub(crate) fn count(&self) -> usize {
        self.data.len().checked_div(self.elem_size).unwrap_or(0)
    }

    pub(crate) fn same_layout(&self, other: &AttrData) -> bool {
        self.name == other.name
            && self.comp_type == other.comp_type
            && self.kind == other.kind
            && self.normalized == other.normalized
    }

    pub(crate) fn f32_rows<const N: usize>(&self) -> Option<Vec<[f32; N]>> {
        if self.comp_type != 5126 || self.elem_size != N * 4 {
            return None;
        }
        let rows = self
            .data
            .chunks_exact(N * 4)
            .map(|row| {
                let mut out = [0.0f32; N];
                for (slot, raw) in out.iter_mut().zip(row.as_chunks::<4>().0) {
                    *slot = f32::from_le_bytes(*raw);
                }
                out
            })
            .collect();
        Some(rows)
    }
}

fn component_size(comp_type: u64) -> Option<usize> {
    match comp_type {
        5120 | 5121 => Some(1),
        5122 | 5123 => Some(2),
        5125 | 5126 => Some(4),
        _ => None,
    }
}

fn kind_components(kind: &str) -> Option<usize> {
    match kind {
        "SCALAR" => Some(1),
        "VEC2" => Some(2),
        "VEC3" => Some(3),
        "VEC4" | "MAT2" => Some(4),
        "MAT3" => Some(9),
        "MAT4" => Some(16),
        _ => None,
    }
}

fn u64_field(val: &Value, key: &str) -> Option<u64> {
    val.get(key).and_then(Value::as_u64)
}

impl LodDoc {
    pub(crate) fn parse(bytes: &[u8]) -> T2aResult<Self> {
        let glb = Glb::from_slice(bytes)
            .map_err(|err| T2aError::Export(format!("invalid LOD source GLB container: {err}")))?;
        let root: Value = serde_json::from_slice(&glb.json)?;
        let compressed = ["extensionsUsed", "extensionsRequired"].iter().any(|key| {
            root.get(*key).and_then(Value::as_array).is_some_and(|exts| {
                exts.iter().filter_map(Value::as_str).any(|ext| {
                    ext.contains("meshopt_compression")
                        || ext == "KHR_draco_mesh_compression"
                        || ext == "KHR_mesh_quantization"
                })
            })
        });
        if compressed {
            return Err(T2aError::Export(
                "LOD source GLB must be the uncompressed canonical asset".to_string(),
            ));
        }
        Ok(Self { root, bin: glb.bin.map(Cow::into_owned).unwrap_or_default() })
    }

    pub(crate) fn encode(&mut self) -> T2aResult<Vec<u8>> {
        let pad = (4 - (self.bin.len() % 4)) % 4;
        self.bin.resize(self.bin.len() + pad, 0);
        if let Some(first) = self
            .root
            .get_mut("buffers")
            .and_then(Value::as_array_mut)
            .and_then(|bufs| bufs.first_mut())
        {
            first["byteLength"] = json!(self.bin.len());
        }
        Glb {
            header: Header { magic: *b"glTF", version: 2, length: 0 },
            json: Cow::Owned(serde_json::to_vec(&self.root)?),
            bin: Some(Cow::Borrowed(&self.bin)),
        }
        .to_vec()
        .map_err(|err| T2aError::Export(format!("LOD GLB rebuild failed: {err}")))
    }

    pub(crate) fn array(&self, key: &str) -> &[Value] {
        self.root.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn read_accessor(&self, name: &str, acc_idx: usize) -> Option<AttrData> {
        let acc = self.array("accessors").get(acc_idx)?;
        if acc.get("sparse").is_some() {
            return None;
        }
        let comp_type = u64_field(acc, "componentType")?;
        let kind = acc.get("type")?.as_str()?.to_string();
        let elem_size = component_size(comp_type)? * kind_components(&kind)?;
        let count = u64_field(acc, "count")? as usize;
        let bv = self.array("bufferViews").get(u64_field(acc, "bufferView")? as usize)?;
        if u64_field(bv, "buffer").unwrap_or(0) != 0 || bv.get("extensions").is_some() {
            return None;
        }
        let offset = u64_field(bv, "byteOffset").unwrap_or(0) as usize
            + u64_field(acc, "byteOffset").unwrap_or(0) as usize;
        let stride = u64_field(bv, "byteStride").map_or(elem_size, |s| s as usize);
        if stride < elem_size {
            return None;
        }
        let mut data = Vec::with_capacity(count * elem_size);
        for row in 0..count {
            let start = offset.checked_add(row * stride)?;
            data.extend_from_slice(self.bin.get(start..start.checked_add(elem_size)?)?);
        }
        Some(AttrData {
            name: name.to_string(),
            comp_type,
            kind,
            normalized: acc.get("normalized").and_then(Value::as_bool).unwrap_or(false),
            elem_size,
            data,
        })
    }

    pub(crate) fn read_indices(&self, acc_idx: usize) -> Option<Vec<u32>> {
        let raw = self.read_accessor("indices", acc_idx)?;
        if raw.kind != "SCALAR" {
            return None;
        }
        let out = match raw.comp_type {
            5121 => raw.data.iter().map(|&b| b as u32).collect(),
            5123 => raw.data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c) as u32).collect(),
            5125 => raw.data.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect(),
            _ => return None,
        };
        Some(out)
    }

    pub(crate) fn push_accessor(&mut self, attr: &AttrData, target: u64, bounds: Option<(Value, Value)>) -> usize {
        let pad = (4 - (self.bin.len() % 4)) % 4;
        self.bin.resize(self.bin.len() + pad, 0);
        let offset = self.bin.len();
        self.bin.extend_from_slice(&attr.data);
        let bv_idx = push_entry(&mut self.root, "bufferViews", json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": attr.data.len(),
            "target": target,
        }));
        let mut acc = json!({
            "bufferView": bv_idx,
            "componentType": attr.comp_type,
            "count": attr.count(),
            "type": attr.kind,
        });
        if attr.normalized {
            acc["normalized"] = json!(true);
        }
        if let Some((min, max)) = bounds {
            acc["min"] = min;
            acc["max"] = max;
        }
        push_entry(&mut self.root, "accessors", acc)
    }

    pub(crate) fn node_world_matrices(&self) -> Vec<DMat4> {
        let nodes = self.array("nodes");
        let mut parent: Vec<Option<usize>> = vec![None; nodes.len()];
        for (idx, node) in nodes.iter().enumerate() {
            for child in node.get("children").and_then(Value::as_array).into_iter().flatten() {
                if let Some(slot) = child.as_u64().and_then(|c| parent.get_mut(c as usize)) {
                    *slot = Some(idx);
                }
            }
        }
        (0..nodes.len())
            .map(|idx| {
                let mut world = node_local_matrix(&nodes[idx]);
                let mut cursor = parent[idx];
                let mut hops = 0usize;
                while let Some(p) = cursor.filter(|_| hops <= nodes.len()) {
                    world = node_local_matrix(&nodes[p]) * world;
                    cursor = parent[p];
                    hops += 1;
                }
                world
            })
            .collect()
    }
}

fn push_entry(root: &mut Value, key: &str, entry: Value) -> usize {
    if !root.get(key).is_some_and(Value::is_array) {
        root[key] = json!([]);
    }
    let arr = root[key].as_array_mut().expect("array ensured above");
    arr.push(entry);
    arr.len() - 1
}

fn f64_list<const N: usize>(val: Option<&Value>) -> Option<[f64; N]> {
    let arr = val?.as_array()?;
    if arr.len() != N {
        return None;
    }
    let mut out = [0.0f64; N];
    for (slot, item) in out.iter_mut().zip(arr) {
        *slot = item.as_f64()?;
    }
    Some(out)
}

fn node_local_matrix(node: &Value) -> DMat4 {
    if let Some(m) = f64_list::<16>(node.get("matrix")) {
        return DMat4::from_cols_array(&m);
    }
    let t = f64_list::<3>(node.get("translation")).unwrap_or([0.0; 3]);
    let r = f64_list::<4>(node.get("rotation")).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = f64_list::<3>(node.get("scale")).unwrap_or([1.0; 3]);
    DMat4::from_scale_rotation_translation(
        DVec3::from_array(s),
        DQuat::from_xyzw(r[0], r[1], r[2], r[3]),
        DVec3::from_array(t),
    )
}

fn remap_index(val: &mut Value, map: &BTreeMap<usize, usize>) {
    if let Some(new_idx) = val.as_u64().and_then(|old| map.get(&(old as usize))) {
        *val = json!(new_idx);
    }
}

fn visit_accessor_refs(root: &mut Value, visit: &mut dyn FnMut(&mut Value)) {
    for mesh in root.get_mut("meshes").and_then(Value::as_array_mut).into_iter().flatten() {
        for prim in mesh.get_mut("primitives").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(indices) = prim.get_mut("indices") {
                visit(indices);
            }
            for acc in prim.get_mut("attributes").and_then(Value::as_object_mut).into_iter().flatten() {
                visit(acc.1);
            }
            for target in prim.get_mut("targets").and_then(Value::as_array_mut).into_iter().flatten() {
                for acc in target.as_object_mut().into_iter().flatten() {
                    visit(acc.1);
                }
            }
        }
    }
    for skin in root.get_mut("skins").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(ibm) = skin.get_mut("inverseBindMatrices") {
            visit(ibm);
        }
    }
    for anim in root.get_mut("animations").and_then(Value::as_array_mut).into_iter().flatten() {
        for sampler in anim.get_mut("samplers").and_then(Value::as_array_mut).into_iter().flatten() {
            for key in ["input", "output"] {
                if let Some(acc) = sampler.get_mut(key) {
                    visit(acc);
                }
            }
        }
    }
    for node in root.get_mut("nodes").and_then(Value::as_array_mut).into_iter().flatten() {
        let inst = node
            .get_mut("extensions")
            .and_then(|e| e.get_mut("EXT_mesh_gpu_instancing"))
            .and_then(|e| e.get_mut("attributes"))
            .and_then(Value::as_object_mut);
        for acc in inst.into_iter().flatten() {
            visit(acc.1);
        }
    }
}

pub(crate) fn compact_unreferenced_buffers(doc: &mut LodDoc) {
    let mut used_acc: BTreeMap<usize, usize> = BTreeMap::new();
    visit_accessor_refs(&mut doc.root, &mut |val| {
        if let Some(old) = val.as_u64() {
            used_acc.insert(old as usize, 0);
        }
    });
    for (new_idx, slot) in used_acc.values_mut().enumerate() {
        *slot = new_idx;
    }
    visit_accessor_refs(&mut doc.root, &mut |val| remap_index(val, &used_acc));
    if let Some(accessors) = doc.root.get_mut("accessors").and_then(Value::as_array_mut) {
        let kept: Vec<Value> = used_acc.keys().filter_map(|&old| accessors.get(old).cloned()).collect();
        *accessors = kept;
    }

    let mut used_bv: BTreeMap<usize, usize> = BTreeMap::new();
    for key in ["accessors", "images"] {
        for entry in doc.array(key) {
            if let Some(bv) = u64_field(entry, "bufferView") {
                used_bv.insert(bv as usize, 0);
            }
        }
    }
    let mut new_bin = Vec::with_capacity(doc.bin.len());
    let mut new_views = Vec::with_capacity(used_bv.len());
    for (new_idx, (&old, slot)) in used_bv.iter_mut().enumerate() {
        *slot = new_idx;
        let Some(mut view) = doc.array("bufferViews").get(old).cloned() else {
            continue;
        };
        let start = (u64_field(&view, "byteOffset").unwrap_or(0) as usize).min(doc.bin.len());
        let end = (start + u64_field(&view, "byteLength").unwrap_or(0) as usize).min(doc.bin.len());
        let pad = (4 - (new_bin.len() % 4)) % 4;
        new_bin.resize(new_bin.len() + pad, 0);
        view["byteOffset"] = json!(new_bin.len());
        new_bin.extend_from_slice(&doc.bin[start..end]);
        new_views.push(view);
    }
    for key in ["accessors", "images"] {
        for entry in doc.root.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(bv) = entry.get_mut("bufferView") {
                remap_index(bv, &used_bv);
            }
        }
    }
    doc.root["bufferViews"] = Value::Array(new_views);
    doc.bin = new_bin;
}
