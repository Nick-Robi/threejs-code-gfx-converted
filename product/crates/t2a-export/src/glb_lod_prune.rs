use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use gltf::binary::{Glb, Header};
use serde_json::{json, Value};
use t2a_types::{T2aError, T2aResult};

struct IndexBufferSpan {
    offset: usize,
    stride: usize,
    count: usize,
    comp_type: u64,
}

fn read_f32_vec3_positions(root: &Value, bin: &[u8], acc_idx: usize) -> Option<Vec<[f64; 3]>> {
    let acc = root.get("accessors")?.as_array()?.get(acc_idx)?;
    if acc.get("type")?.as_str()? != "VEC3"
        || acc.get("componentType")?.as_u64()? != 5126
        || acc.get("sparse").is_some()
    {
        return None;
    }
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = root.get("bufferViews")?.as_array()?.get(bv_idx)?;
    if bv.get("buffer").and_then(Value::as_u64).unwrap_or(0) != 0
        || bv.get("extensions").and_then(|e| e.get("EXT_meshopt_compression")).is_some()
    {
        return None;
    }
    let count = acc.get("count")?.as_u64()? as usize;
    let offset = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(Value::as_u64).unwrap_or(12) as usize;
    if stride < 12 || (count > 0 && offset.checked_add((count - 1) * stride + 12)? > bin.len()) {
        return None;
    }
    let mut positions = Vec::with_capacity(count);
    for i in 0..count {
        let p = offset + i * stride;
        let x = f32::from_le_bytes(bin[p..p + 4].try_into().ok()?) as f64;
        let y = f32::from_le_bytes(bin[p + 4..p + 8].try_into().ok()?) as f64;
        let z = f32::from_le_bytes(bin[p + 8..p + 12].try_into().ok()?) as f64;
        positions.push([x, y, z]);
    }
    Some(positions)
}

fn read_index_buffer_span(root: &Value, bin_len: usize, acc_idx: usize) -> Option<IndexBufferSpan> {
    let acc = root.get("accessors")?.as_array()?.get(acc_idx)?;
    if acc.get("type")?.as_str()? != "SCALAR" || acc.get("sparse").is_some() {
        return None;
    }
    let comp_type = acc.get("componentType")?.as_u64()?;
    let elem_size = match comp_type {
        5121 => 1usize,
        5123 => 2usize,
        5125 => 4usize,
        _ => return None,
    };
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = root.get("bufferViews")?.as_array()?.get(bv_idx)?;
    if bv.get("buffer").and_then(Value::as_u64).unwrap_or(0) != 0
        || bv.get("extensions").and_then(|e| e.get("EXT_meshopt_compression")).is_some()
    {
        return None;
    }
    let count = acc.get("count")?.as_u64()? as usize;
    if count < 3 || !count.is_multiple_of(3) {
        return None;
    }
    let offset = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(Value::as_u64).map(|s| s as usize).unwrap_or(elem_size);
    if stride < elem_size || offset.checked_add((count - 1) * stride + elem_size)? > bin_len {
        return None;
    }
    Some(IndexBufferSpan { offset, stride, count, comp_type })
}

fn read_scalar_index(bin: &[u8], pos: usize, comp_type: u64) -> Option<u32> {
    match comp_type {
        5121 => Some(bin[pos] as u32),
        5123 => Some(u16::from_le_bytes(bin[pos..pos + 2].try_into().ok()?) as u32),
        5125 => Some(u32::from_le_bytes(bin[pos..pos + 4].try_into().ok()?)),
        _ => None,
    }
}

fn write_scalar_index(bin: &mut [u8], pos: usize, comp_type: u64, val: u32) {
    match comp_type {
        5121 => bin[pos] = val as u8,
        5123 => bin[pos..pos + 2].copy_from_slice(&(val as u16).to_le_bytes()),
        5125 => bin[pos..pos + 4].copy_from_slice(&val.to_le_bytes()),
        _ => {}
    }
}

pub(crate) fn triangle_is_non_degenerate(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> bool {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let bc = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
    let len_sq = |v: [f64; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let min_edge_sq = len_sq(ab).min(len_sq(ac)).min(len_sq(bc));
    let cross = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let cross_sq = len_sq(cross);
    cross_sq.is_finite()
        && min_edge_sq.is_finite()
        && cross_sq > 4.0e-18
        && min_edge_sq > 1.0e-14
}

pub fn prune_degenerate_lod_triangles(glb_path: &Path) -> T2aResult<usize> {
    let bytes = fs::read(glb_path)?;
    let glb = Glb::from_slice(&bytes)
        .map_err(|err| T2aError::Export(format!("invalid LOD GLB container: {err}")))?;
    let mut root: Value = serde_json::from_slice(&glb.json)?;
    let Some(raw_bin) = glb.bin else {
        return Ok(0);
    };
    let mut bin = raw_bin.into_owned();

    let mut idx_ref_counts: BTreeMap<usize, usize> = BTreeMap::new();
    let mut prim_specs: Vec<(usize, usize)> = Vec::new();
    if let Some(meshes) = root.get("meshes").and_then(Value::as_array) {
        for mesh in meshes {
            let Some(prims) = mesh.get("primitives").and_then(Value::as_array) else {
                continue;
            };
            for prim in prims {
                let Some(idx_acc) = prim.get("indices").and_then(Value::as_u64).map(|v| v as usize) else {
                    continue;
                };
                *idx_ref_counts.entry(idx_acc).or_default() += 1;
                if prim.get("mode").and_then(Value::as_u64).unwrap_or(4) == 4 {
                    if let Some(pos_acc) = prim
                        .get("attributes")
                        .and_then(|a| a.get("POSITION"))
                        .and_then(Value::as_u64)
                        .map(|v| v as usize)
                    {
                        prim_specs.push((idx_acc, pos_acc));
                    }
                }
            }
        }
    }

    let mut pos_cache: HashMap<usize, Option<Vec<[f64; 3]>>> = HashMap::new();
    let mut total_pruned = 0usize;
    for (idx_acc, pos_acc) in prim_specs {
        if idx_ref_counts.get(&idx_acc).copied().unwrap_or(0) != 1 {
            continue;
        }
        let Some(span) = read_index_buffer_span(&root, bin.len(), idx_acc) else {
            continue;
        };
        let positions = pos_cache
            .entry(pos_acc)
            .or_insert_with(|| read_f32_vec3_positions(&root, &bin, pos_acc));
        let Some(positions) = positions.as_deref() else {
            continue;
        };
        let mut kept: Vec<u32> = Vec::with_capacity(span.count);
        let mut dropped = 0usize;
        for tri in (0..span.count).step_by(3) {
            let Some(i0) = read_scalar_index(&bin, span.offset + tri * span.stride, span.comp_type) else {
                dropped = 0;
                break;
            };
            let Some(i1) = read_scalar_index(&bin, span.offset + (tri + 1) * span.stride, span.comp_type) else {
                dropped = 0;
                break;
            };
            let Some(i2) = read_scalar_index(&bin, span.offset + (tri + 2) * span.stride, span.comp_type) else {
                dropped = 0;
                break;
            };
            let (u0, u1, u2) = (i0 as usize, i1 as usize, i2 as usize);
            let keep = u0 != u1
                && u1 != u2
                && u2 != u0
                && u0 < positions.len()
                && u1 < positions.len()
                && u2 < positions.len()
                && triangle_is_non_degenerate(positions[u0], positions[u1], positions[u2]);
            if keep {
                kept.push(i0);
                kept.push(i1);
                kept.push(i2);
            } else {
                dropped += 1;
            }
        }
        if dropped == 0 || kept.is_empty() {
            continue;
        }
        for (k, &idx_val) in kept.iter().enumerate() {
            write_scalar_index(&mut bin, span.offset + k * span.stride, span.comp_type, idx_val);
        }
        let min_idx = *kept.iter().min().unwrap_or(&0);
        let max_idx = *kept.iter().max().unwrap_or(&0);
        if let Some(acc) = root
            .get_mut("accessors")
            .and_then(Value::as_array_mut)
            .and_then(|arr| arr.get_mut(idx_acc))
        {
            acc["count"] = json!(kept.len());
            if acc.get("min").is_some() {
                acc["min"] = json!([min_idx]);
            }
            if acc.get("max").is_some() {
                acc["max"] = json!([max_idx]);
            }
        }
        total_pruned += dropped;
    }

    if total_pruned == 0 {
        return Ok(0);
    }
    let json_bytes = serde_json::to_vec(&root)?;
    let out_glb = Glb {
        header: Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: Cow::Owned(json_bytes),
        bin: Some(Cow::Owned(bin)),
    };
    let out_bytes = out_glb
        .to_vec()
        .map_err(|err| T2aError::Export(format!("LOD GLB rebuild failed: {err}")))?;
    fs::write(glb_path, &out_bytes)?;
    Ok(total_pruned)
}
