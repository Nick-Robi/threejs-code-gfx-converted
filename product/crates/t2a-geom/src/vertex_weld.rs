use std::collections::HashMap;

use glam::Vec3 as GVec3;

use crate::mesh_math::{compute_tight_bounds, remap_u16_attribute, remap_vec_attribute};

pub struct VertexWeldBuffers<'a> {
    pub positions: &'a [f32],
    pub normals: &'a [f32],
    pub indices: &'a [u32],
    pub source_uvs: Option<&'a [f32]>,
    pub colors: Option<&'a [f32]>,
    pub bake_local_positions: Option<&'a [f32]>,
    pub bake_local_normals: Option<&'a [f32]>,
    pub skin_joints: Option<&'a [u16]>,
    pub skin_weights: Option<&'a [f32]>,
    pub vertex_classes: Option<&'a [u32]>,
}

pub struct WeldedVertexBuffers {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    pub source_uvs: Option<Vec<f32>>,
    pub colors: Option<Vec<f32>>,
    pub bake_local_positions: Option<Vec<f32>>,
    pub bake_local_normals: Option<Vec<f32>>,
    pub skin_joints: Option<Vec<u16>>,
    pub skin_weights: Option<Vec<f32>>,
    pub vertex_remap: Vec<u32>,
    pub collapsed_vertices: usize,
}

fn attribute_stride(buf: Option<&[f32]>, vcount: usize, default_stride: usize) -> usize {
    if vcount == 0 {
        return default_stride;
    }
    match buf {
        Some(slice) if slice.len() % vcount == 0 && slice.len() >= vcount => slice.len() / vcount,
        _ => default_stride,
    }
}

fn attribute_stride_u16(buf: Option<&[u16]>, vcount: usize, default_stride: usize) -> usize {
    if vcount == 0 {
        return default_stride;
    }
    match buf {
        Some(slice) if slice.len() % vcount == 0 && slice.len() >= vcount => slice.len() / vcount,
        _ => default_stride,
    }
}

fn normalize_or_zero_slice(buf: &[f32], idx: usize) -> GVec3 {
    let base = idx * 3;
    if base + 3 > buf.len() {
        return GVec3::ZERO;
    }
    GVec3::from_slice(&buf[base..base + 3]).normalize_or_zero()
}

fn floats_close(a: &[f32], b: &[f32], tol: f32) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(&va, &vb)| (va - vb).abs() <= tol)
}

struct WeldParams {
    pos_tol_sq: f32,
    local_pos_tol_sq: f32,
    color_stride: usize,
    uv_stride: usize,
    joint_stride: usize,
    weight_stride: usize,
}

fn vertices_match(bufs: &VertexWeldBuffers<'_>, a: usize, b: usize, p: &WeldParams) -> bool {
    if bufs.vertex_classes.is_some_and(|c| c[a] != c[b]) {
        return false;
    }
    let pa = &bufs.positions[a * 3..a * 3 + 3];
    let pb = &bufs.positions[b * 3..b * 3 + 3];
    let dx = pa[0] - pb[0];
    let dy = pa[1] - pb[1];
    let dz = pa[2] - pb[2];
    if dx * dx + dy * dy + dz * dz > p.pos_tol_sq {
        return false;
    }

    let na = normalize_or_zero_slice(bufs.normals, a);
    let nb = normalize_or_zero_slice(bufs.normals, b);
    if na.length_squared() > 0.5 && nb.length_squared() > 0.5 && na.dot(nb) < 0.9999 {
        return false;
    }

    if let Some(uvs) = bufs.source_uvs {
        let sa = a * p.uv_stride;
        let sb = b * p.uv_stride;
        if sa + p.uv_stride <= uvs.len()
            && sb + p.uv_stride <= uvs.len()
            && !floats_close(&uvs[sa..sa + p.uv_stride], &uvs[sb..sb + p.uv_stride], 1.0e-5)
        {
            return false;
        }
    }

    if let Some(colors) = bufs.colors {
        let sa = a * p.color_stride;
        let sb = b * p.color_stride;
        if sa + p.color_stride <= colors.len()
            && sb + p.color_stride <= colors.len()
            && !floats_close(
                &colors[sa..sa + p.color_stride],
                &colors[sb..sb + p.color_stride],
                2.0e-4,
            )
        {
            return false;
        }
    }

    if let Some(lpos) = bufs.bake_local_positions {
        let la = &lpos[a * 3..a * 3 + 3];
        let lb = &lpos[b * 3..b * 3 + 3];
        let ldx = la[0] - lb[0];
        let ldy = la[1] - lb[1];
        let ldz = la[2] - lb[2];
        if ldx * ldx + ldy * ldy + ldz * ldz > p.local_pos_tol_sq {
            return false;
        }
    }

    if let Some(lnorm) = bufs.bake_local_normals {
        let lna = normalize_or_zero_slice(lnorm, a);
        let lnb = normalize_or_zero_slice(lnorm, b);
        if lna.length_squared() > 0.5 && lnb.length_squared() > 0.5 && lna.dot(lnb) < 0.9999 {
            return false;
        }
    }

    if let Some(joints) = bufs.skin_joints {
        let sa = a * p.joint_stride;
        let sb = b * p.joint_stride;
        if sa + p.joint_stride <= joints.len()
            && sb + p.joint_stride <= joints.len()
            && joints[sa..sa + p.joint_stride] != joints[sb..sb + p.joint_stride]
        {
            return false;
        }
    }

    if let Some(weights) = bufs.skin_weights {
        let sa = a * p.weight_stride;
        let sb = b * p.weight_stride;
        if sa + p.weight_stride <= weights.len()
            && sb + p.weight_stride <= weights.len()
            && !floats_close(
                &weights[sa..sa + p.weight_stride],
                &weights[sb..sb + p.weight_stride],
                2.0e-4,
            )
        {
            return false;
        }
    }

    true
}

fn cell_coords(p: &[f32], origin: [f32; 3], inv_cell: f64) -> ([i64; 3], [i64; 3]) {
    let fx = f64::from(p[0] - origin[0]) * inv_cell;
    let fy = f64::from(p[1] - origin[1]) * inv_cell;
    let fz = f64::from(p[2] - origin[2]) * inv_cell;
    let ix = fx.floor() as i64;
    let iy = fy.floor() as i64;
    let iz = fz.floor() as i64;
    let dx = if fx - (ix as f64) < 0.25 { -1 } else if fx - (ix as f64) > 0.75 { 1 } else { 0 };
    let dy = if fy - (iy as f64) < 0.25 { -1 } else if fy - (iy as f64) > 0.75 { 1 } else { 0 };
    let dz = if fz - (iz as f64) < 0.25 { -1 } else if fz - (iz as f64) > 0.75 { 1 } else { 0 };
    ([ix, iy, iz], [dx, dy, dz])
}

pub fn weld_identical_part_vertices(bufs: &VertexWeldBuffers<'_>) -> WeldedVertexBuffers {
    let vcount = bufs.positions.len() / 3;
    let uv_stride = attribute_stride(bufs.source_uvs, vcount, 2);
    let color_stride = attribute_stride(bufs.colors, vcount, 4);
    let joint_stride = attribute_stride_u16(bufs.skin_joints, vcount, 4);
    let weight_stride = attribute_stride(bufs.skin_weights, vcount, 4);

    if vcount == 0 || bufs.indices.is_empty() {
        return WeldedVertexBuffers {
            positions: bufs.positions.to_vec(),
            normals: bufs.normals.to_vec(),
            indices: bufs.indices.to_vec(),
            source_uvs: bufs.source_uvs.map(|s| s.to_vec()),
            colors: bufs.colors.map(|s| s.to_vec()),
            bake_local_positions: bufs.bake_local_positions.map(|s| s.to_vec()),
            bake_local_normals: bufs.bake_local_normals.map(|s| s.to_vec()),
            skin_joints: bufs.skin_joints.map(|s| s.to_vec()),
            skin_weights: bufs.skin_weights.map(|s| s.to_vec()),
            vertex_remap: (0..vcount as u32).collect(),
            collapsed_vertices: 0,
        };
    }

    let (origin, pos_tol) = match compute_tight_bounds(bufs.positions) {
        Some(b) => {
            let sz = b.size();
            let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt();
            (b.min, (diag * 1.0e-5).max(1.0e-6))
        }
        None => ([0.0; 3], 1.0e-6),
    };
    let local_pos_tol = bufs
        .bake_local_positions
        .and_then(compute_tight_bounds)
        .map(|b| {
            let sz = b.size();
            let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt();
            (diag * 1.0e-5).max(1.0e-6)
        })
        .unwrap_or(pos_tol);

    let weld_params = WeldParams {
        pos_tol_sq: pos_tol * pos_tol,
        local_pos_tol_sq: local_pos_tol * local_pos_tol,
        color_stride,
        uv_stride,
        joint_stride,
        weight_stride,
    };
    // WHY(invariant): `inv_cell` buckets at 4x `pos_tol` with edge-quarter neighbor probes prevent grid-straddle misses during welding.
    let inv_cell = 1.0 / f64::from(pos_tol * 4.0);
    type WeldBuckets = HashMap<(i64, i64, i64), Vec<(u32, usize)>>;
    let mut buckets: WeldBuckets = HashMap::with_capacity(vcount);
    let mut old_to_new: Vec<u32> = vec![u32::MAX; vcount];
    let mut remap: Vec<u32> = Vec::with_capacity(vcount);
    let mut out_indices: Vec<u32> = Vec::with_capacity(bufs.indices.len());

    let map_vertex = |old_v: u32,
                      old_to_new: &mut [u32],
                      remap: &mut Vec<u32>,
                      buckets: &mut WeldBuckets|
     -> u32 {
        let vi = old_v as usize;
        if vi >= vcount {
            return 0;
        }
        if old_to_new[vi] != u32::MAX {
            return old_to_new[vi];
        }
        let p = &bufs.positions[vi * 3..vi * 3 + 3];
        let (base, nudge) = cell_coords(p, origin, inv_cell);
        let mut found: Option<u32> = None;

        'search: for dx in [0, nudge[0]] {
            if dx != 0 && nudge[0] == 0 {
                continue;
            }
            for dy in [0, nudge[1]] {
                if dy != 0 && nudge[1] == 0 {
                    continue;
                }
                for dz in [0, nudge[2]] {
                    if dz != 0 && nudge[2] == 0 {
                        continue;
                    }
                    let key = (base[0] + dx, base[1] + dy, base[2] + dz);
                    if let Some(entries) = buckets.get(&key) {
                        for &(new_id, rep_old) in entries {
                            if vertices_match(bufs, vi, rep_old, &weld_params) {
                                found = Some(new_id);
                                break 'search;
                            }
                        }
                    }
                    if nudge[2] == 0 {
                        break;
                    }
                }
                if nudge[1] == 0 {
                    break;
                }
            }
            if nudge[0] == 0 {
                break;
            }
        }

        let new_id = if let Some(existing) = found {
            existing
        } else {
            let id = remap.len() as u32;
            remap.push(old_v);
            let bucket = buckets.entry((base[0], base[1], base[2])).or_default();
            if bucket.len() < 64 {
                bucket.push((id, vi));
            }
            id
        };
        old_to_new[vi] = new_id;
        new_id
    };

    for tri in bufs.indices.as_chunks::<3>().0 {
        let n0 = map_vertex(tri[0], &mut old_to_new, &mut remap, &mut buckets);
        let n1 = map_vertex(tri[1], &mut old_to_new, &mut remap, &mut buckets);
        let n2 = map_vertex(tri[2], &mut old_to_new, &mut remap, &mut buckets);
        if n0 != n1 && n1 != n2 && n2 != n0 {
            out_indices.push(n0);
            out_indices.push(n1);
            out_indices.push(n2);
        }
    }

    let out_vcount = remap.len();
    WeldedVertexBuffers {
        positions: remap_vec_attribute(bufs.positions, 3, &remap),
        normals: remap_vec_attribute(bufs.normals, 3, &remap),
        indices: out_indices,
        source_uvs: bufs
            .source_uvs
            .map(|s| remap_vec_attribute(s, uv_stride, &remap)),
        colors: bufs
            .colors
            .map(|s| remap_vec_attribute(s, color_stride, &remap)),
        bake_local_positions: bufs
            .bake_local_positions
            .map(|s| remap_vec_attribute(s, 3, &remap)),
        bake_local_normals: bufs
            .bake_local_normals
            .map(|s| remap_vec_attribute(s, 3, &remap)),
        skin_joints: bufs
            .skin_joints
            .map(|s| remap_u16_attribute(s, joint_stride, &remap)),
        skin_weights: bufs
            .skin_weights
            .map(|s| remap_vec_attribute(s, weight_stride, &remap)),
        vertex_remap: remap,
        collapsed_vertices: vcount.saturating_sub(out_vcount),
    }
}
