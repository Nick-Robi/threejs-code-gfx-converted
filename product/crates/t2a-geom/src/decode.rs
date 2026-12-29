use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use bytemuck::cast_slice;
use t2a_types::{
    ConditionedSubmeshData, RawScenePart, SerializedBakeSubmesh, T2aError, T2aResult,
};

pub fn decode_f32_b64(encoded: &str, label: &str) -> T2aResult<Vec<f32>> {
    if encoded.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|err| T2aError::Geometry(format!("failed decoding {label} base64: {err}")))?;
    if bytes.len() % 4 != 0 {
        return Err(T2aError::Geometry(format!(
            "{label} byte length {} is not a multiple of 4",
            bytes.len()
        )));
    }
    let mut out = vec![0.0f32; bytes.len() / 4];
    if cfg!(target_endian = "little") {
        let dst: &mut [u8] = bytemuck::cast_slice_mut(&mut out);
        dst.copy_from_slice(&bytes);
    } else {
        for (dst, chunk) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *dst = f32::from_le_bytes(*chunk);
        }
    }
    Ok(out)
}

pub fn decode_opt_f32_b64(encoded: Option<&str>, label: &str) -> T2aResult<Option<Vec<f32>>> {
    match encoded {
        Some(raw) if !raw.is_empty() => Ok(Some(decode_f32_b64(raw, label)?)),
        _ => Ok(None),
    }
}

pub fn decode_u32_b64(encoded: &str, label: &str) -> T2aResult<Vec<u32>> {
    if encoded.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|err| T2aError::Geometry(format!("failed decoding {label} base64: {err}")))?;
    if bytes.len() % 4 != 0 {
        return Err(T2aError::Geometry(format!(
            "{label} byte length {} is not a multiple of 4",
            bytes.len()
        )));
    }
    let mut out = vec![0u32; bytes.len() / 4];
    if cfg!(target_endian = "little") {
        let dst: &mut [u8] = bytemuck::cast_slice_mut(&mut out);
        dst.copy_from_slice(&bytes);
    } else {
        for (dst, chunk) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *dst = u32::from_le_bytes(*chunk);
        }
    }
    Ok(out)
}

pub fn decode_u16_b64(encoded: &str, label: &str) -> T2aResult<Vec<u16>> {
    if encoded.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|err| T2aError::Geometry(format!("failed decoding {label} base64: {err}")))?;
    if !bytes.len().is_multiple_of(2) {
        return Err(T2aError::Geometry(format!(
            "{label} byte length {} is not a multiple of 2",
            bytes.len()
        )));
    }
    let mut out = vec![0u16; bytes.len() / 2];
    if cfg!(target_endian = "little") {
        let dst: &mut [u8] = bytemuck::cast_slice_mut(&mut out);
        dst.copy_from_slice(&bytes);
    } else {
        for (dst, chunk) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
            *dst = u16::from_le_bytes(*chunk);
        }
    }
    Ok(out)
}

pub fn decode_opt_u16_b64(encoded: Option<&str>, label: &str) -> T2aResult<Option<Vec<u16>>> {
    match encoded {
        Some(raw) if !raw.is_empty() => Ok(Some(decode_u16_b64(raw, label)?)),
        _ => Ok(None),
    }
}

pub fn encode_u16_b64(values: &[u16]) -> String {
    if cfg!(target_endian = "little") {
        return STANDARD.encode(cast_slice::<u16, u8>(values));
    }
    let mut bytes = Vec::with_capacity(values.len() * 2);
    for &v in values {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    STANDARD.encode(&bytes)
}

pub fn encode_f32_b64(values: &[f32]) -> String {
    if cfg!(target_endian = "little") {
        return STANDARD.encode(cast_slice::<f32, u8>(values));
    }
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for &v in values {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    STANDARD.encode(&bytes)
}

pub fn encode_u32_b64(values: &[u32]) -> String {
    if cfg!(target_endian = "little") {
        return STANDARD.encode(cast_slice::<u32, u8>(values));
    }
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for &v in values {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    STANDARD.encode(&bytes)
}

pub(crate) fn decode_vertex_classes(part: &RawScenePart, vcount: usize) -> T2aResult<Option<Vec<u32>>> {
    let Some(raw) = part.vertex_class_b64.as_deref() else {
        return Ok(None);
    };
    let classes = decode_u32_b64(raw, "vertex_class")?;
    if classes.len() != vcount {
        return Err(T2aError::Geometry(format!(
            "part '{}' has {} vertex classes for {vcount} vertices",
            part.id,
            classes.len()
        )));
    }
    Ok(Some(classes))
}

pub fn serialize_bake_submesh(
    sub: &ConditionedSubmeshData,
    source_vertices: &[u32],
) -> SerializedBakeSubmesh {
    SerializedBakeSubmesh {
        source_vertices_b64: (!source_vertices.is_empty()).then(|| encode_u32_b64(source_vertices)),
        id: sub.id.clone(),
        name: sub.name.clone(),
        source_node_id: sub.source_node_id.clone(),
        material_id: sub.material_id.clone(),
        positions_b64: encode_f32_b64(&sub.positions),
        normals_b64: encode_f32_b64(&sub.normals),
        bake_local_positions_b64: sub.bake_local_positions.as_deref().map(encode_f32_b64),
        bake_local_normals_b64: sub.bake_local_normals.as_deref().map(encode_f32_b64),
        bake_uvs_b64: encode_f32_b64(&sub.bake_uvs),
        source_uvs_b64: sub.source_uvs.as_deref().map(encode_f32_b64),
        tangents_b64: sub.tangents.as_deref().map(encode_f32_b64),
        colors_b64: sub.colors.as_deref().map(encode_f32_b64),
        indices_b64: encode_u32_b64(&sub.indices),
        orig_world_matrix: sub.orig_world_matrix,
    }
}
