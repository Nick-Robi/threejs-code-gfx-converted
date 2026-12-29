use std::collections::HashMap;

use glam::{DMat3, DMat4, DVec3, Vec3 as GVec3};
use t2a_types::{Box3Bounds, ForwardAxis, Mat4, PivotNormalization, UpAxis, Vec3};

pub const MIN_TRIANGLE_AREA: f32 = 1.0e-12;

pub fn dmat4_from_mat4(m: &Mat4) -> DMat4 {
    let mut vals = [0.0f64; 16];
    for (i, &v) in m.iter().enumerate() {
        vals[i] = f64::from(v);
    }
    DMat4::from_cols_array(&vals)
}

pub fn mat4_from_dmat4(m: DMat4) -> Mat4 {
    let cols = m.to_cols_array();
    let mut out = [0.0f32; 16];
    for (i, &v) in cols.iter().enumerate() {
        out[i] = v as f32;
    }
    out
}

pub fn mat4_determinant(m: &Mat4) -> f64 {
    upper_left_3x3(m).determinant()
}

pub fn upper_left_3x3(m: &Mat4) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(f64::from(m[0]), f64::from(m[1]), f64::from(m[2])),
        DVec3::new(f64::from(m[4]), f64::from(m[5]), f64::from(m[6])),
        DVec3::new(f64::from(m[8]), f64::from(m[9]), f64::from(m[10])),
    )
}

pub fn normal_matrix_from_mat4(m: &Mat4) -> Option<DMat3> {
    let m3 = upper_left_3x3(m);
    let det = m3.determinant();
    if !det.is_finite() || det.abs() <= 1.0e-24 {
        return None;
    }
    // WHY(spec): Inverse-transpose preserves outward orientation on negative-scale glTF 2.0 meshes.
    let inv_t = m3.inverse().transpose();
    if inv_t.to_cols_array().iter().all(|v| v.is_finite()) {
        Some(inv_t)
    } else {
        None
    }
}

pub fn transform_point(m: &DMat4, p: [f32; 3]) -> [f32; 3] {
    let v = m.transform_point3(DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
    [v.x as f32, v.y as f32, v.z as f32]
}

pub fn transform_normal(normal_mat: &DMat3, n: [f32; 3]) -> Option<[f32; 3]> {
    let v = *normal_mat * DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2]));
    let len_sq = v.length_squared();
    if !len_sq.is_finite() || len_sq <= 1.0e-20 {
        return None;
    }
    let u = v / len_sq.sqrt();
    Some([u.x as f32, u.y as f32, u.z as f32])
}

pub fn triangle_area_and_normal(p0: GVec3, p1: GVec3, p2: GVec3) -> (f32, GVec3) {
    let cross = (p1 - p0).cross(p2 - p0);
    let len = cross.length();
    if !len.is_finite() || len <= MIN_TRIANGLE_AREA * 2.0 {
        return (0.0, GVec3::Y);
    }
    (0.5 * len, cross / len)
}

pub fn compute_tight_bounds(positions: &[f32]) -> Option<Box3Bounds> {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut found = false;
    for chunk in positions.as_chunks::<3>().0 {
        let (x, y, z) = (chunk[0], chunk[1], chunk[2]);
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            continue;
        }
        found = true;
        min[0] = min[0].min(x);
        min[1] = min[1].min(y);
        min[2] = min[2].min(z);
        max[0] = max[0].max(x);
        max[1] = max[1].max(y);
        max[2] = max[2].max(z);
    }
    if found {
        Some(Box3Bounds { min, max })
    } else {
        None
    }
}

pub fn merge_bounds(bounds: &[Box3Bounds]) -> Box3Bounds {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut found = false;
    for b in bounds {
        if !b.is_finite() {
            continue;
        }
        found = true;
        for axis in 0..3 {
            min[axis] = min[axis].min(b.min[axis]);
            max[axis] = max[axis].max(b.max[axis]);
        }
    }
    if found {
        Box3Bounds { min, max }
    } else {
        Box3Bounds {
            min: [0.0; 3],
            max: [0.0; 3],
        }
    }
}

pub fn normalize_bounds(bounds: &Box3Bounds, pivot: &PivotNormalization) -> Box3Bounds {
    let s = pivot.unit_scale;
    let t = pivot.translation_offset;
    let mut min = [0.0f32; 3];
    let mut max = [0.0f32; 3];
    for i in 0..3 {
        let a = bounds.min[i] * s + t[i];
        let b = bounds.max[i] * s + t[i];
        min[i] = a.min(b);
        max[i] = a.max(b);
    }
    Box3Bounds { min, max }
}

pub fn compute_pivot_normalization(
    raw_bounds: &Box3Bounds,
    unit_scale: f32,
    normalize_pivot: bool,
) -> PivotNormalization {
    let scale = if unit_scale.is_finite() && unit_scale > 0.0 {
        unit_scale
    } else {
        1.0
    };
    let translation_offset = if normalize_pivot {
        [
            -((raw_bounds.min[0] + raw_bounds.max[0]) * 0.5) * scale,
            -raw_bounds.min[1] * scale,
            -((raw_bounds.min[2] + raw_bounds.max[2]) * 0.5) * scale,
        ]
    } else {
        [0.0, 0.0, 0.0]
    };
    let mut pivot = PivotNormalization {
        original_min_y: raw_bounds.min[1],
        translation_offset,
        unit_scale: scale,
        up_axis: UpAxis::PlusY,
        forward_axis: ForwardAxis::MinusZ,
        normalized_bounds: *raw_bounds,
    };
    pivot.normalized_bounds = normalize_bounds(raw_bounds, &pivot);
    pivot
}

pub fn apply_pivot_to_point(p: Vec3, pivot: &PivotNormalization) -> Vec3 {
    [
        p[0] * pivot.unit_scale + pivot.translation_offset[0],
        p[1] * pivot.unit_scale + pivot.translation_offset[1],
        p[2] * pivot.unit_scale + pivot.translation_offset[2],
    ]
}

pub fn apply_pivot_to_positions(positions: &mut [f32], pivot: &PivotNormalization) {
    let s = pivot.unit_scale;
    let [tx, ty, tz] = pivot.translation_offset;
    for chunk in positions.as_chunks_mut::<3>().0 {
        chunk[0] = chunk[0] * s + tx;
        chunk[1] = chunk[1] * s + ty;
        chunk[2] = chunk[2] * s + tz;
    }
}

pub struct CreaseNormalResult {
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    pub vertex_remap: Vec<u32>,
}

pub fn build_position_weld_ids(positions: &[f32]) -> (Vec<u32>, usize) {
    let vcount = positions.len() / 3;
    let (origin, eps) = match compute_tight_bounds(positions) {
        Some(b) => {
            let sz = b.size();
            let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt();
            (b.min, (diag * 1.0e-5).max(1.0e-5))
        }
        None => ([0.0; 3], 1.0e-5),
    };
    let inv_eps = 1.0 / f64::from(eps);
    let mut map: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(vcount);
    let mut ids = Vec::with_capacity(vcount);
    for chunk in positions.as_chunks::<3>().0 {
        let key = (
            ((f64::from(chunk[0] - origin[0])) * inv_eps + 0.1371).round() as i64,
            ((f64::from(chunk[1] - origin[1])) * inv_eps + 0.1371).round() as i64,
            ((f64::from(chunk[2] - origin[2])) * inv_eps + 0.1371).round() as i64,
        );
        let next = map.len() as u32;
        ids.push(*map.entry(key).or_insert(next));
    }
    (ids, map.len())
}

pub fn compute_crease_normals(
    positions: &[f32],
    indices: &[u32],
    crease_angle_deg: f32,
) -> CreaseNormalResult {
    let vcount = positions.len() / 3;
    let fcount = indices.len() / 3;
    if vcount == 0 || fcount == 0 {
        return CreaseNormalResult {
            normals: vec![0.0; vcount * 3],
            indices: indices.to_vec(),
            vertex_remap: (0..vcount as u32).collect(),
        };
    }

    // WHY(invariant): Non-indexed meshes duplicate corner positions so crease smoothing requires `build_position_weld_ids` spatial welding.
    let (weld_ids, wcount) = build_position_weld_ids(positions);
    let mut face_normals = vec![GVec3::Y; fcount];
    let mut face_areas = vec![0.0f32; fcount];
    let mut weld_deg = vec![0u32; wcount];

    for f in 0..fcount {
        let i0 = indices[f * 3] as usize;
        let i1 = indices[f * 3 + 1] as usize;
        let i2 = indices[f * 3 + 2] as usize;
        let p0 = GVec3::from_slice(&positions[i0 * 3..i0 * 3 + 3]);
        let p1 = GVec3::from_slice(&positions[i1 * 3..i1 * 3 + 3]);
        let p2 = GVec3::from_slice(&positions[i2 * 3..i2 * 3 + 3]);
        let (area, normal) = triangle_area_and_normal(p0, p1, p2);
        face_areas[f] = area;
        face_normals[f] = normal;
        weld_deg[weld_ids[i0] as usize] += 1;
        weld_deg[weld_ids[i1] as usize] += 1;
        weld_deg[weld_ids[i2] as usize] += 1;
    }

    let mut offsets = vec![0u32; wcount + 1];
    for w in 0..wcount {
        offsets[w + 1] = offsets[w] + weld_deg[w];
    }
    let mut cursor = offsets[..wcount].to_vec();
    let mut weld_faces = vec![0u32; offsets[wcount] as usize];
    for f in 0..fcount {
        for c in 0..3 {
            let w = weld_ids[indices[f * 3 + c] as usize] as usize;
            let pos = cursor[w] as usize;
            weld_faces[pos] = f as u32;
            cursor[w] += 1;
        }
    }

    let cos_thresh = crease_angle_deg.clamp(0.0, 180.0).to_radians().cos();
    let mut weld_smooth_normal: Vec<Option<GVec3>> = vec![None; wcount];
    for w in 0..wcount {
        let faces = &weld_faces[offsets[w] as usize..offsets[w + 1] as usize];
        if faces.is_empty() {
            weld_smooth_normal[w] = Some(GVec3::Y);
            continue;
        }
        let first_n = face_normals[faces[0] as usize];
        let mut avg = GVec3::ZERO;
        for &f_idx in faces {
            avg += face_normals[f_idx as usize] * face_areas[f_idx as usize].max(MIN_TRIANGLE_AREA);
        }
        let n = avg.normalize_or_zero();
        let tight_cone = faces.len() > 48 && faces.iter().all(|&f| {
            face_normals[f as usize].dot(n) >= ((1.0 + cos_thresh) * 0.5).sqrt()
        });
        let all_smooth = tight_cone || faces.iter().enumerate().all(|(i, &f)| {
            faces[..i].iter().all(|&g| {
                face_normals[f as usize].dot(face_normals[g as usize]) >= cos_thresh
            })
        });
        if all_smooth {
            weld_smooth_normal[w] = Some(if n.length_squared() > 1.0e-12 { n } else { first_n });
        }
    }

    let mut out_normals = Vec::with_capacity(vcount * 3);
    let mut vertex_remap = Vec::with_capacity(vcount);
    let mut out_indices = vec![0u32; indices.len()];
    let mut smooth_vert_id = vec![u32::MAX; vcount];
    let mut split_map: HashMap<(u32, i32, i32, i32), u32> = HashMap::new();

    for f in 0..fcount {
        let fn_f = face_normals[f];
        for c in 0..3 {
            let slot = f * 3 + c;
            let v = indices[slot] as usize;
            let w = weld_ids[v] as usize;
            if let Some(unit) = weld_smooth_normal[w] {
                if smooth_vert_id[v] == u32::MAX {
                    smooth_vert_id[v] = vertex_remap.len() as u32;
                    vertex_remap.push(v as u32);
                    out_normals.extend_from_slice(&unit.to_array());
                }
                out_indices[slot] = smooth_vert_id[v];
                continue;
            }
            let faces = &weld_faces[offsets[w] as usize..offsets[w + 1] as usize];
            let accum = if faces.len() > 48 {
                fn_f
            } else {
                let mut sum = GVec3::ZERO;
                for &g_idx in faces {
                    let gn = face_normals[g_idx as usize];
                    if fn_f.dot(gn) >= cos_thresh {
                        sum += gn * face_areas[g_idx as usize].max(MIN_TRIANGLE_AREA);
                    }
                }
                sum.normalize_or_zero()
            };
            let unit = if accum.length_squared() > 1.0e-12 { accum } else { fn_f };
            let key = (
                v as u32,
                (unit.x * 10_000.0).round() as i32,
                (unit.y * 10_000.0).round() as i32,
                (unit.z * 10_000.0).round() as i32,
            );
            let new_idx = *split_map.entry(key).or_insert_with(|| {
                let id = vertex_remap.len() as u32;
                vertex_remap.push(v as u32);
                out_normals.extend_from_slice(&unit.to_array());
                id
            });
            out_indices[slot] = new_idx;
        }
    }

    CreaseNormalResult {
        normals: out_normals,
        indices: out_indices,
        vertex_remap,
    }
}

pub fn compose_remap(source: &[u32], remap: &[u32]) -> Vec<u32> {
    remap.iter().map(|&v| source[v as usize]).collect()
}

pub fn remap_u16_attribute(data: &[u16], stride: usize, remap: &[u32]) -> Vec<u16> {
    let mut out = Vec::with_capacity(remap.len() * stride);
    for &old_v in remap {
        let base = old_v as usize * stride;
        if base + stride <= data.len() {
            out.extend_from_slice(&data[base..base + stride]);
        } else {
            out.extend(std::iter::repeat_n(0u16, stride));
        }
    }
    out
}

pub fn remap_vec_attribute(data: &[f32], stride: usize, remap: &[u32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(remap.len() * stride);
    for &old_v in remap {
        let base = old_v as usize * stride;
        if base + stride <= data.len() {
            out.extend_from_slice(&data[base..base + stride]);
        } else {
            out.extend(std::iter::repeat_n(0.0, stride));
        }
    }
    out
}

pub fn orthonormal_basis_from_normal(n: GVec3) -> (GVec3, GVec3) {
    let unit = if n.length_squared() > 1.0e-12 {
        n.normalize()
    } else {
        GVec3::Y
    };
    let ref_axis = if unit.y.abs() < 0.9 {
        GVec3::Y
    } else {
        GVec3::X
    };
    let u = ref_axis.cross(unit).normalize();
    let v = unit.cross(u).normalize();
    (u, v)
}
