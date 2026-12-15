use std::collections::VecDeque;

use glam::Vec3 as GVec3;

use crate::conditioner::ConditionedPart;
use crate::mesh_math::{
    orthonormal_basis_from_normal, triangle_area_and_normal, MIN_TRIANGLE_AREA,
};
use crate::uv_chart_adj::{absorb_tiny_charts, build_triangle_adjacency};
use crate::uv_cylindrical::{
    extract_cylindrical_components, try_fit_cylindrical_chart, CylindricalParams,
    CylindricalScanInput,
};
use crate::uv_obb::align_chart_basis_min_obb;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartClusterOptions {
    pub chart_angle_deg: f32,
    pub max_chart_deviation_deg: f32,
    pub max_chart_aspect: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum ChartProjection {
    Planar { u_axis: GVec3, v_axis: GVec3 },
    Cylindrical(CylindricalParams),
}

pub struct ProjectedChart {
    pub part_idx: usize,
    pub tris: Vec<u32>,
    pub projection: ChartProjection,
    pub min_u: f32,
    pub min_v: f32,
    pub metric_w: f32,
    pub metric_h: f32,
}

struct SplitContext<'a> {
    part_idx: usize,
    positions: &'a [f32],
    indices: &'a [u32],
    face_normals: &'a [GVec3],
    face_areas: &'a [f32],
    opts: ChartClusterOptions,
}

fn refine_and_project_chart(
    ctx: &SplitContext<'_>,
    tris: Vec<u32>,
    depth: u32,
    out: &mut Vec<ProjectedChart>,
) {
    if tris.is_empty() {
        return;
    }
    let mut n_sum = GVec3::ZERO;
    for &f in &tris {
        n_sum += ctx.face_normals[f as usize] * ctx.face_areas[f as usize].max(MIN_TRIANGLE_AREA);
    }
    let n_axis = if n_sum.length_squared() > 1.0e-12 {
        n_sum.normalize()
    } else {
        ctx.face_normals[tris[0] as usize]
    };
    let (u0, v0) = orthonormal_basis_from_normal(n_axis);
    let (u_axis, v_axis) = align_chart_basis_min_obb(ctx.positions, ctx.indices, &tris, u0, v0);

    let (mut min_u, mut max_u) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_v, mut max_v) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut sum_area_2d, mut sum_area_3d, mut grazing_area) = (0.0f64, 0.0f64, 0.0f64);
    let mut has_flipped = false;
    let mut tri_uvs: Vec<[f32; 6]> = Vec::with_capacity(tris.len());
    let mut tri_zs: Vec<f32> = Vec::with_capacity(tris.len());

    for &f in &tris {
        let base = f as usize * 3;
        let (mut us, mut vs) = ([0.0f32; 3], [0.0f32; 3]);
        let mut z_sum = 0.0f32;
        for c in 0..3 {
            let vi = ctx.indices[base + c] as usize * 3;
            let p = GVec3::from_slice(&ctx.positions[vi..vi + 3]);
            let (u, v, z) = (p.dot(u_axis), p.dot(v_axis), p.dot(n_axis));
            (us[c], vs[c]) = (u, v);
            z_sum += z;
            (min_u, max_u) = (min_u.min(u), max_u.max(u));
            (min_v, max_v) = (min_v.min(v), max_v.max(v));
            (min_z, max_z) = (min_z.min(z), max_z.max(z));
        }
        tri_uvs.push([us[0], vs[0], us[1], vs[1], us[2], vs[2]]);
        tri_zs.push(z_sum / 3.0);
        let area_2d = 0.5 * ((us[1] - us[0]) * (vs[2] - vs[0]) - (vs[1] - vs[0]) * (us[2] - us[0]));
        has_flipped |= area_2d <= MIN_TRIANGLE_AREA;
        sum_area_2d += f64::from(area_2d.abs());
        let a3 = f64::from(ctx.face_areas[f as usize].max(MIN_TRIANGLE_AREA));
        sum_area_3d += a3;
        if ctx.face_normals[f as usize].dot(n_axis) < 0.55 {
            grazing_area += a3;
        }
    }

    let (w, h) = ((max_u - min_u).max(1.0e-5), (max_v - min_v).max(1.0e-5));
    let z_span = (max_z - min_z).max(0.0);
    let overlap_stats = if tris.len() > 1 && depth < 20 {
        crate::uv_overlap::find_2d_overlap_stats(&tri_uvs)
    } else {
        None
    };
    let self_overlap =
        sum_area_2d > f64::from(w) * f64::from(h) * 1.005 || overlap_stats.is_some();
    let too_deep = tris.len() > 48 && z_span > 1.35 * w.max(h);
    let too_stretched = tris.len() > 32 && (w / h).max(h / w) > ctx.opts.max_chart_aspect;
    let too_grazing = tris.len() > 12 && grazing_area > sum_area_3d * 0.08;

    let must_unfold = tris.len() > 1 && ((has_flipped && depth < 20) || (self_overlap && depth < 20));
    let should_refine =
        depth < 7 && tris.len() > 2 && (too_deep || too_stretched || too_grazing);

    if must_unfold || should_refine {
        if depth <= 1 && tris.len() >= 12 && (has_flipped || self_overlap || too_deep || too_grazing) {
            if let Some((cyl, cu, cv, cw, ch)) = try_fit_cylindrical_chart(
                ctx.positions, ctx.indices, &tris, ctx.face_normals, ctx.face_areas,
            ) {
                out.push(ProjectedChart {
                    part_idx: ctx.part_idx, tris, projection: ChartProjection::Cylindrical(cyl),
                    min_u: cu, min_v: cv, metric_w: cw, metric_h: ch,
                });
                return;
            }
        }
        let (mut left, mut right) = (Vec::with_capacity(tris.len() / 2), Vec::new());
        if has_flipped || too_grazing {
            let dot_cut = if has_flipped { 0.0 } else { 0.55 };
            for &f in &tris {
                if ctx.face_normals[f as usize].dot(n_axis) > dot_cut { left.push(f); } else { right.push(f); }
            }
        }
        if left.is_empty() || right.is_empty() {
            if let Some((stats, ref in_overlap)) = overlap_stats {
                left.clear();
                right.clear();
                let mut ov_min_z = f32::INFINITY;
                let mut ov_max_z = f32::NEG_INFINITY;
                let mut ov_sum_z = 0.0f64;
                let mut ov_count = 0usize;
                for (idx, &hit) in in_overlap.iter().enumerate() {
                    if hit {
                        let z = tri_zs[idx];
                        ov_min_z = ov_min_z.min(z);
                        ov_max_z = ov_max_z.max(z);
                        ov_sum_z += f64::from(z);
                        ov_count += 1;
                    }
                }
                // WHY(invariant): Overhanging layers overlap in (u, v) while separating along `n_axis`; bisect depth before slicing UV extents.
                if ov_count > 0 && (ov_max_z - ov_min_z) > 0.02 * w.max(h) {
                    let pivot_z = (ov_sum_z / ov_count as f64) as f32;
                    for (idx, &f) in tris.iter().enumerate() {
                        if tri_zs[idx] <= pivot_z { left.push(f); } else { right.push(f); }
                    }
                }
                if left.is_empty() || right.is_empty() {
                    left.clear();
                    right.clear();
                    let (use_u, pivot) = if stats.span_u >= stats.span_v {
                        (true, stats.mean_u)
                    } else {
                        (false, stats.mean_v)
                    };
                    for (idx, &f) in tris.iter().enumerate() {
                        let t = tri_uvs[idx];
                        let coord = if use_u {
                            (t[0] + t[2] + t[4]) / 3.0
                        } else {
                            (t[1] + t[3] + t[5]) / 3.0
                        };
                        if coord <= pivot { left.push(f); } else { right.push(f); }
                    }
                }
            }
        }
        if left.is_empty() || right.is_empty() {
            left.clear();
            right.clear();
            let (axis, pivot) = if w >= h { (u_axis, 0.5 * (min_u + max_u)) } else { (v_axis, 0.5 * (min_v + max_v)) };
            for &f in &tris {
                let base = f as usize * 3;
                let mut sum = 0.0f32;
                for c in 0..3 {
                    let vi = ctx.indices[base + c] as usize * 3;
                    sum += GVec3::from_slice(&ctx.positions[vi..vi + 3]).dot(axis);
                }
                if sum / 3.0 <= pivot { left.push(f); } else { right.push(f); }
            }
        }
        if left.is_empty() || right.is_empty() {
            let mid = tris.len() / 2;
            (left, right) = (tris[..mid].to_vec(), tris[mid..].to_vec());
        }
        refine_and_project_chart(ctx, left, depth + 1, out);
        refine_and_project_chart(ctx, right, depth + 1, out);
        return;
    }

    out.push(ProjectedChart {
        part_idx: ctx.part_idx, tris, projection: ChartProjection::Planar { u_axis, v_axis },
        min_u, min_v, metric_w: w, metric_h: h,
    });
}

pub fn cluster_part_charts(
    part_idx: usize,
    part: &ConditionedPart,
    opts: ChartClusterOptions,
) -> Vec<ProjectedChart> {
    let fcount = part.indices.len() / 3;
    if fcount == 0 {
        return Vec::new();
    }

    let mut face_normals = vec![GVec3::Y; fcount];
    let mut face_areas = vec![0.0f32; fcount];
    for f in 0..fcount {
        let i0 = part.indices[f * 3] as usize * 3;
        let i1 = part.indices[f * 3 + 1] as usize * 3;
        let i2 = part.indices[f * 3 + 2] as usize * 3;
        let (area, normal) = triangle_area_and_normal(
            GVec3::from_slice(&part.positions[i0..i0 + 3]),
            GVec3::from_slice(&part.positions[i1..i1 + 3]),
            GVec3::from_slice(&part.positions[i2..i2 + 3]),
        );
        face_areas[f] = area;
        face_normals[f] = normal;
    }

    let adj = build_triangle_adjacency(&part.positions, &part.indices);
    let cos_step = opts.chart_angle_deg.clamp(1.0, 179.0).to_radians().cos();
    let cos_dev = opts.max_chart_deviation_deg.clamp(5.0, 85.0).to_radians().cos();

    let mut seed_order: Vec<usize> = (0..fcount).collect();
    seed_order.sort_unstable_by(|&a, &b| face_areas[b].total_cmp(&face_areas[a]));

    let mut visited = vec![false; fcount];
    let mut queue = VecDeque::new();
    let mut raw_charts: Vec<Vec<u32>> = Vec::new();
    let scan_in = CylindricalScanInput {
        positions: &part.positions, indices: &part.indices, seed_order: &seed_order,
        adj_offsets: &adj.offsets, adj_neighbors: &adj.neighbors,
        face_normals: &face_normals, face_areas: &face_areas, cos_step,
    };
    let cylindrical_charts: Vec<ProjectedChart> =
        extract_cylindrical_components(&scan_in, &mut visited)
            .into_iter()
            .map(|(tris, cyl, min_u, min_v, metric_w, metric_h)| ProjectedChart {
                part_idx, tris, projection: ChartProjection::Cylindrical(cyl), min_u, min_v, metric_w, metric_h,
            })
            .collect();

    for seed in seed_order {
        if visited[seed] {
            continue;
        }
        visited[seed] = true;
        queue.push_back(seed as u32);
        let mut tris = Vec::new();
        let mut n_sum = face_normals[seed] * face_areas[seed].max(MIN_TRIANGLE_AREA);
        let mut mean_n = face_normals[seed];

        while let Some(curr) = queue.pop_front() {
            tris.push(curr);
            let cn = face_normals[curr as usize];
            let start = adj.offsets[curr as usize] as usize;
            let end = adj.offsets[curr as usize + 1] as usize;
            for &nbr in &adj.neighbors[start..end] {
                let nu = nbr as usize;
                if visited[nu] {
                    continue;
                }
                let nn = face_normals[nu];
                if cn.dot(nn) >= cos_step && nn.dot(mean_n) >= cos_dev {
                    visited[nu] = true;
                    n_sum += nn * face_areas[nu].max(MIN_TRIANGLE_AREA);
                    let len_sq = n_sum.length_squared();
                    if len_sq > 1.0e-12 {
                        mean_n = n_sum / len_sq.sqrt();
                    }
                    queue.push_back(nbr);
                }
            }
        }
        raw_charts.push(tris);
    }

    absorb_tiny_charts(&mut raw_charts, &face_normals, &face_areas, &adj);

    let ctx = SplitContext {
        part_idx,
        positions: &part.positions,
        indices: &part.indices,
        face_normals: &face_normals,
        face_areas: &face_areas,
        opts,
    };
    let mut projected = Vec::with_capacity(cylindrical_charts.len() + raw_charts.len());
    projected.extend(cylindrical_charts);
    for tris in raw_charts {
        refine_and_project_chart(&ctx, tris, 0, &mut projected);
    }
    projected
}
