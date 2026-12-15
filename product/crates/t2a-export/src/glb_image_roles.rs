use std::collections::BTreeMap;

use serde_json::Value;

use crate::glb_image_opt::GlbImageBudget;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ImageRole {
    Extra = 0,
    Occlusion = 1,
    MetallicRoughness = 2,
    Emissive = 3,
    Normal = 4,
    BaseColor = 5,
}

pub(crate) struct ImageRoleMeta {
    pub(crate) role: ImageRole,
    pub(crate) max_area_share: f64,
    pub(crate) is_normal: bool,
    pub(crate) is_srgb: bool,
}

fn resolve_tex_image(textures: &[Value], tex_obj: Option<&Value>) -> Option<usize> {
    let tex_idx = tex_obj?.get("index")?.as_u64()? as usize;
    textures.get(tex_idx)?.get("source")?.as_u64().map(|s| s as usize)
}

fn bv_slice_for_accessor<'a>(
    root: &Value,
    old_bin: &'a [u8],
    acc_idx: usize,
) -> Option<(usize, usize, usize, usize, u64)> {
    let acc = root.get("accessors")?.as_array()?.get(acc_idx)?;
    if acc.get("sparse").is_some() {
        return None;
    }
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = root.get("bufferViews")?.as_array()?.get(bv_idx)?;
    if let Some(ext) = bv.get("extensions") {
        if ext.get("EXT_meshopt_compression").is_some()
            || ext.get("KHR_meshopt_compression").is_some()
        {
            return None;
        }
    }
    let bv_off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let bv_len = bv.get("byteLength").and_then(Value::as_u64)? as usize;
    if bv_off.checked_add(bv_len)? > old_bin.len() {
        return None;
    }
    let acc_off = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let count = acc.get("count")?.as_u64()? as usize;
    let comp_type = acc.get("componentType")?.as_u64()?;
    Some((bv_off, acc_off, stride, count, comp_type))
}

fn read_accessor_positions(root: &Value, old_bin: &[u8], acc_idx: usize) -> Option<Vec<[f32; 3]>> {
    let acc = root.get("accessors")?.as_array()?.get(acc_idx)?;
    if acc.get("type").and_then(Value::as_str) != Some("VEC3") {
        return None;
    }
    let (bv_off, acc_off, raw_stride, count, comp_type) =
        bv_slice_for_accessor(root, old_bin, acc_idx)?;
    if comp_type != 5126 {
        return None;
    }
    let stride = if raw_stride >= 12 { raw_stride } else { 12 };
    let base = bv_off.checked_add(acc_off)?;
    let last = base.checked_add(count.checked_sub(1)?.checked_mul(stride)?.checked_add(12)?)?;
    if last > old_bin.len() {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let p = base + i * stride;
        let x = f32::from_le_bytes(old_bin[p..p + 4].try_into().ok()?);
        let y = f32::from_le_bytes(old_bin[p + 4..p + 8].try_into().ok()?);
        let z = f32::from_le_bytes(old_bin[p + 8..p + 12].try_into().ok()?);
        out.push([x, y, z]);
    }
    Some(out)
}

fn read_accessor_indices(root: &Value, old_bin: &[u8], acc_idx: usize) -> Option<Vec<usize>> {
    let (bv_off, acc_off, raw_stride, count, comp_type) =
        bv_slice_for_accessor(root, old_bin, acc_idx)?;
    let elem_bytes = match comp_type {
        5121 => 1usize,
        5123 => 2usize,
        5125 => 4usize,
        _ => return None,
    };
    let stride = if raw_stride >= elem_bytes {
        raw_stride
    } else {
        elem_bytes
    };
    let base = bv_off.checked_add(acc_off)?;
    if count > 0 {
        let last = base.checked_add((count - 1).checked_mul(stride)?.checked_add(elem_bytes)?)?;
        if last > old_bin.len() {
            return None;
        }
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let p = base + i * stride;
        let idx = match comp_type {
            5121 => old_bin[p] as usize,
            5123 => u16::from_le_bytes(old_bin[p..p + 2].try_into().ok()?) as usize,
            5125 => u32::from_le_bytes(old_bin[p..p + 4].try_into().ok()?) as usize,
            _ => return None,
        };
        out.push(idx);
    }
    Some(out)
}

fn tri_area_3d(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f64 {
    let abx = f64::from(b[0] - a[0]);
    let aby = f64::from(b[1] - a[1]);
    let abz = f64::from(b[2] - a[2]);
    let acx = f64::from(c[0] - a[0]);
    let acy = f64::from(c[1] - a[1]);
    let acz = f64::from(c[2] - a[2]);
    let cx = aby * acz - abz * acy;
    let cy = abz * acx - abx * acz;
    let cz = abx * acy - aby * acx;
    0.5 * (cx * cx + cy * cy + cz * cz).sqrt()
}

fn compute_material_area_shares(root: &Value, old_bin: &[u8]) -> Vec<f64> {
    let mat_count = root
        .get("materials")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if mat_count == 0 {
        return Vec::new();
    }
    let mut areas = vec![0.0f64; mat_count];
    let mut total_area = 0.0f64;
    let meshes = root
        .get("meshes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    for mesh in meshes {
        let prims = mesh
            .get("primitives")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        for prim in prims {
            let Some(mat_idx) = prim
                .get("material")
                .and_then(Value::as_u64)
                .map(|m| m as usize)
                .filter(|&m| m < mat_count)
            else {
                continue;
            };
            let Some(pos_acc) = prim
                .get("attributes")
                .and_then(|a| a.get("POSITION"))
                .and_then(Value::as_u64)
                .map(|v| v as usize)
            else {
                continue;
            };
            let Some(positions) = read_accessor_positions(root, old_bin, pos_acc) else {
                continue;
            };
            let prim_area = if let Some(idx_acc) = prim
                .get("indices")
                .and_then(Value::as_u64)
                .map(|v| v as usize)
            {
                let Some(indices) = read_accessor_indices(root, old_bin, idx_acc) else {
                    continue;
                };
                let mut sum = 0.0f64;
                for tri in indices.chunks_exact(3) {
                    if let (Some(&a), Some(&b), Some(&c)) = (
                        positions.get(tri[0]),
                        positions.get(tri[1]),
                        positions.get(tri[2]),
                    ) {
                        sum += tri_area_3d(a, b, c);
                    }
                }
                sum
            } else {
                let mut sum = 0.0f64;
                for tri in positions.chunks_exact(3) {
                    sum += tri_area_3d(tri[0], tri[1], tri[2]);
                }
                sum
            };
            areas[mat_idx] += prim_area;
            total_area += prim_area;
        }
    }
    if total_area <= 1.0e-12 {
        return vec![1.0; mat_count];
    }
    areas.into_iter().map(|a| a / total_area).collect()
}

fn record_role(
    out: &mut BTreeMap<usize, ImageRoleMeta>,
    img_idx: usize,
    role: ImageRole,
    area_share: f64,
    is_normal: bool,
    is_srgb: bool,
) {
    out.entry(img_idx)
        .and_modify(|meta| {
            if role > meta.role {
                meta.role = role;
            }
            if area_share > meta.max_area_share {
                meta.max_area_share = area_share;
            }
            meta.is_normal |= is_normal;
            meta.is_srgb |= is_srgb;
        })
        .or_insert(ImageRoleMeta {
            role,
            max_area_share: area_share,
            is_normal,
            is_srgb,
        });
}

fn collect_extension_textures(
    textures: &[Value],
    val: &Value,
    area_share: f64,
    out: &mut BTreeMap<usize, ImageRoleMeta>,
) {
    if let Value::Object(map) = val {
        if let Some(img_idx) = resolve_tex_image(textures, Some(val)) {
            record_role(out, img_idx, ImageRole::Extra, area_share, false, false);
        }
        for (k, v) in map {
            if k == "clearcoatNormalTexture" {
                continue;
            }
            collect_extension_textures(textures, v, area_share, out);
        }
    }
}

pub(crate) fn collect_image_roles(root: &Value, old_bin: &[u8]) -> BTreeMap<usize, ImageRoleMeta> {
    let mut roles = BTreeMap::new();
    let textures = root
        .get("textures")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let materials = root
        .get("materials")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let shares = compute_material_area_shares(root, old_bin);

    for (mat_idx, mat) in materials.iter().enumerate() {
        let share = shares.get(mat_idx).copied().unwrap_or(1.0);
        if let Some(pbr) = mat.get("pbrMetallicRoughness") {
            if let Some(idx) = resolve_tex_image(textures, pbr.get("baseColorTexture")) {
                record_role(&mut roles, idx, ImageRole::BaseColor, share, false, true);
            }
            if let Some(idx) = resolve_tex_image(textures, pbr.get("metallicRoughnessTexture")) {
                record_role(&mut roles, idx, ImageRole::MetallicRoughness, share, false, false);
            }
        }
        if let Some(idx) = resolve_tex_image(textures, mat.get("normalTexture")) {
            record_role(&mut roles, idx, ImageRole::Normal, share, true, false);
        }
        if let Some(idx) = resolve_tex_image(textures, mat.get("emissiveTexture")) {
            record_role(&mut roles, idx, ImageRole::Emissive, share, false, true);
        }
        if let Some(idx) = resolve_tex_image(textures, mat.get("occlusionTexture")) {
            record_role(&mut roles, idx, ImageRole::Occlusion, share, false, false);
        }
        if let Some(ext) = mat.get("extensions") {
            if let Some(cc_norm) = ext
                .get("KHR_materials_clearcoat")
                .and_then(|c| c.get("clearcoatNormalTexture"))
            {
                if let Some(idx) = resolve_tex_image(textures, Some(cc_norm)) {
                    record_role(&mut roles, idx, ImageRole::Normal, share, true, false);
                }
            }
            collect_extension_textures(textures, ext, share, &mut roles);
        }
    }
    roles
}

pub(crate) fn resolve_target_dim(
    meta: Option<&ImageRoleMeta>,
    mat_count: usize,
    budget: &GlbImageBudget,
) -> u32 {
    let Some(meta) = meta else {
        return budget.base_color_max;
    };
    let base_cap = match meta.role {
        ImageRole::BaseColor => budget.base_color_max,
        ImageRole::Normal => budget.normal_max,
        ImageRole::MetallicRoughness | ImageRole::Occlusion => budget.orm_max,
        ImageRole::Emissive => budget.emissive_max,
        ImageRole::Extra => budget.extra_max,
    };
    if mat_count < 4 || budget.fold_near_constant_tol == 0 || base_cap == 0 {
        return base_cap;
    }
    let role_floor = match meta.role {
        ImageRole::BaseColor | ImageRole::Normal => budget.min_dim,
        ImageRole::MetallicRoughness | ImageRole::Occlusion | ImageRole::Emissive | ImageRole::Extra => {
            (budget.min_dim / 2).max(256)
        }
    };
    if meta.max_area_share < 0.03 {
        (base_cap / 4).max(role_floor).min(base_cap)
    } else if meta.max_area_share < 0.12 {
        (base_cap / 2).max(role_floor).min(base_cap)
    } else {
        base_cap
    }
}
