use bytemuck::cast_slice;
use glam::{Mat3, Mat4, Vec3};
use gltf_json as json;
use gltf_json::accessor::{ComponentType, GenericComponentType, Type as AccessorType};
use gltf_json::buffer::Target as BufferTarget;
use gltf_json::validation::{Checked, USize64};
use serde_json::{json as json_val, Value};
use t2a_types::{T2aError, T2aResult};

use crate::glb_materials::push_aligned_bytes;

struct RawAccessorSpec<'a> {
    label: &'a str,
    raw: &'a [u8],
    count: usize,
    comp_type: ComponentType,
    acc_type: AccessorType,
    target: Option<BufferTarget>,
    min: Option<Value>,
    max: Option<Value>,
}

fn push_raw_accessor(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    spec: RawAccessorSpec<'_>,
) -> json::Index<json::Accessor> {
    let (offset, len) = push_aligned_bytes(bin, spec.raw);
    let bv_idx = root.push(json::buffer::View {
        buffer: json::Index::new(0),
        byte_length: USize64::from(len),
        byte_offset: Some(USize64::from(offset)),
        byte_stride: None,
        name: Some(format!("BV_{}", spec.label)),
        target: spec.target.map(Checked::Valid),
        extensions: None,
        extras: None,
    });
    root.push(json::Accessor {
        buffer_view: Some(bv_idx),
        byte_offset: Some(USize64(0)),
        count: USize64::from(spec.count),
        component_type: Checked::Valid(GenericComponentType(spec.comp_type)),
        extensions: None,
        extras: None,
        type_: Checked::Valid(spec.acc_type),
        min: spec.min,
        max: spec.max,
        name: Some(spec.label.to_string()),
        normalized: false,
        sparse: None,
    })
}

pub(crate) fn push_f32_accessor(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    label: &str,
    data: &[f32],
    acc_type: AccessorType,
    count: usize,
    bounds: Option<([f32; 3], [f32; 3])>,
) -> T2aResult<json::Index<json::Accessor>> {
    if data.iter().any(|v| !v.is_finite()) {
        return Err(T2aError::Export(format!(
            "non-finite float in attribute '{label}'"
        )));
    }
    let (min, max) = match bounds {
        Some((lo, hi)) => (Some(json_val!(lo)), Some(json_val!(hi))),
        None => (None, None),
    };
    Ok(push_raw_accessor(
        root,
        bin,
        RawAccessorSpec {
            label,
            raw: cast_slice(data),
            count,
            comp_type: ComponentType::F32,
            acc_type,
            target: Some(BufferTarget::ArrayBuffer),
            min,
            max,
        },
    ))
}

pub(crate) fn push_index_accessor(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    label: &str,
    indices: &[u32],
    vertex_count: usize,
) -> T2aResult<json::Index<json::Accessor>> {
    if indices.is_empty() {
        return Err(T2aError::Export(format!(
            "index buffer '{label}' must not be empty"
        )));
    }
    let mut min_idx = u32::MAX;
    let mut max_idx = 0u32;
    for &idx in indices {
        if idx as usize >= vertex_count {
            return Err(T2aError::Export(format!(
                "index {idx} out of bounds for '{label}' (vertex_count={vertex_count})"
            )));
        }
        min_idx = min_idx.min(idx);
        max_idx = max_idx.max(idx);
    }
    let use_u16 = vertex_count <= 65_535 && max_idx < 65_535;
    let idx16: Vec<u16>;
    let (raw, comp_type): (&[u8], ComponentType) = if use_u16 {
        idx16 = indices.iter().map(|&i| i as u16).collect();
        (cast_slice(&idx16), ComponentType::U16)
    } else {
        (cast_slice(indices), ComponentType::U32)
    };
    Ok(push_raw_accessor(
        root,
        bin,
        RawAccessorSpec {
            label,
            raw,
            count: indices.len(),
            comp_type,
            acc_type: AccessorType::Scalar,
            target: Some(BufferTarget::ElementArrayBuffer),
            min: Some(json_val!([min_idx])),
            max: Some(json_val!([max_idx])),
        },
    ))
}

pub(crate) fn compute_position_bounds(positions: &[f32]) -> T2aResult<([f32; 3], [f32; 3])> {
    if positions.is_empty() || !positions.len().is_multiple_of(3) {
        return Err(T2aError::Export(
            "submesh positions must be non-empty VEC3".to_string(),
        ));
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for chunk in positions.as_chunks::<3>().0 {
        for axis in 0..3 {
            let v = chunk[axis];
            if !v.is_finite() {
                return Err(T2aError::Export(
                    "submesh position contains non-finite value".to_string(),
                ));
            }
            lo[axis] = lo[axis].min(v);
            hi[axis] = hi[axis].max(v);
        }
    }
    Ok((lo, hi))
}

pub(crate) fn push_u16_vec4_accessor(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    label: &str,
    data: &[u16],
    count: usize,
) -> T2aResult<json::Index<json::Accessor>> {
    if data.len() != count * 4 {
        return Err(T2aError::Export(format!(
            "u16 VEC4 attribute '{label}' len {} != {}",
            data.len(),
            count * 4
        )));
    }
    Ok(push_raw_accessor(
        root,
        bin,
        RawAccessorSpec {
            label,
            raw: cast_slice(data),
            count,
            comp_type: ComponentType::U16,
            acc_type: AccessorType::Vec4,
            target: Some(BufferTarget::ArrayBuffer),
            min: None,
            max: None,
        },
    ))
}

pub(crate) fn push_mat4_accessor(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    label: &str,
    matrices: &[[f32; 16]],
) -> T2aResult<json::Index<json::Accessor>> {
    let mut flat = Vec::with_capacity(matrices.len() * 16);
    for m in matrices {
        if m.iter().any(|v| !v.is_finite()) {
            return Err(T2aError::Export(format!(
                "non-finite float in MAT4 accessor '{label}'"
            )));
        }
        flat.extend_from_slice(m);
    }
    // WHY(spec): glTF 2.0 §3.7.3.1 forbids bufferView.target on skin inverseBindMatrices accessors.
    Ok(push_raw_accessor(
        root,
        bin,
        RawAccessorSpec {
            label,
            raw: cast_slice(&flat),
            count: matrices.len(),
            comp_type: ComponentType::F32,
            acc_type: AccessorType::Mat4,
            target: None,
            min: None,
            max: None,
        },
    ))
}

pub(crate) fn claim_unique_node_name(
    used: &mut std::collections::BTreeSet<String>,
    base: &str,
) -> String {
    // WHY(compat): Keep `claim_unique_node_name` glTF node names unique so Three.js GLTFLoader does not rename mesh nodes.
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let mut suffix = 1u32;
    loop {
        let cand = if suffix == 1 {
            format!("{base}_mesh")
        } else {
            format!("{base}_mesh_{suffix}")
        };
        if used.insert(cand.clone()) {
            return cand;
        }
        suffix += 1;
    }
}

pub(crate) fn transform_rigid_positions(positions: &[f32], inv_m: Mat4) -> Vec<f32> {
    let mut out = Vec::with_capacity(positions.len());
    for chunk in positions.as_chunks::<3>().0 {
        out.extend_from_slice(&inv_m.transform_point3(Vec3::from_array(*chunk)).to_array());
    }
    out
}

pub(crate) fn transform_rigid_normals(normals: &[f32], inv_m: Mat4) -> Vec<f32> {
    let normal_mat = Mat3::from_mat4(inv_m.inverse()).transpose();
    let mut out = Vec::with_capacity(normals.len());
    for chunk in normals.as_chunks::<3>().0 {
        let v = normal_mat * Vec3::from_array(*chunk);
        let n = if v.length_squared() > 1e-12 { v.normalize() } else { Vec3::Y };
        out.extend_from_slice(&n.to_array());
    }
    out
}

pub(crate) fn transform_rigid_tangents(tangents: &[f32], inv_m: Mat4) -> Vec<f32> {
    let mut out = Vec::with_capacity(tangents.len());
    for chunk in tangents.as_chunks::<4>().0 {
        let v = inv_m.transform_vector3(Vec3::new(chunk[0], chunk[1], chunk[2]));
        let t = if v.length_squared() > 1e-12 { v.normalize() } else { Vec3::X };
        out.extend_from_slice(&[t.x, t.y, t.z, chunk[3]]);
    }
    out
}
