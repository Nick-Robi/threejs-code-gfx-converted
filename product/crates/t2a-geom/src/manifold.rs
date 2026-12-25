use std::collections::BTreeMap;

use glam::Vec3 as GVec3;
use rayon::prelude::*;
use t2a_types::{T2aError, T2aResult};

use crate::conditioner::ConditionedPart;
use crate::marching_tets::extract_marching_tetrahedra;
use crate::mesh_math::{compute_tight_bounds, merge_bounds, triangle_area_and_normal};

pub use crate::marching_tets::is_watertight_manifold;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ManifoldOptions {
    pub max_resolution: u32,
    pub shell_thickness_voxels: f32,
}

impl Default for ManifoldOptions {
    fn default() -> Self {
        Self {
            max_resolution: 64,
            shell_thickness_voxels: 0.65,
        }
    }
}

#[derive(Clone, Copy)]
struct TriRef {
    p0: GVec3,
    p1: GVec3,
    p2: GVec3,
    bmin: GVec3,
    bmax: GVec3,
    part_idx: u32,
}

fn point_triangle_dist_sq(p: GVec3, a: GVec3, b: GVec3, c: GVec3) -> f32 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return p.distance_squared(a);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return p.distance_squared(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return p.distance_squared(a + ab * (d1 / (d1 - d3)));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return p.distance_squared(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return p.distance_squared(a + ac * (d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return p.distance_squared(b + (c - b) * w);
    }
    let denom = 1.0 / (va + vb + vc).max(1.0e-12);
    p.distance_squared(a + ab * (vb * denom) + ac * (vc * denom))
}

fn ray_x_triangle_hit(y: f32, z: f32, tri: &TriRef) -> Option<f32> {
    if y < tri.bmin.y || y > tri.bmax.y || z < tri.bmin.z || z > tri.bmax.z {
        return None;
    }
    let (e1y, e1z) = (tri.p1.y - tri.p0.y, tri.p1.z - tri.p0.z);
    let (e2y, e2z) = (tri.p2.y - tri.p0.y, tri.p2.z - tri.p0.z);
    let det = e1y * e2z - e1z * e2y;
    if det.abs() <= 1.0e-12 {
        return None;
    }
    let (dy, dz) = (y - tri.p0.y, z - tri.p0.z);
    let inv = 1.0 / det;
    let u = (dy * e2z - dz * e2y) * inv;
    let v = (e1y * dz - e1z * dy) * inv;
    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
        Some(tri.p0.x + u * (tri.p1.x - tri.p0.x) + v * (tri.p2.x - tri.p0.x))
    } else {
        None
    }
}

fn nearest_part_for_point(
    p: GVec3,
    origin: GVec3,
    voxel: f32,
    dims: [usize; 3],
    cell_tris: &[Vec<u32>],
    tris: &[TriRef],
    part_centers: &[GVec3],
) -> usize {
    let [nx, ny, nz] = dims;
    let c = ((p - origin) / voxel).round();
    let cx = (c.x as isize).clamp(0, nx as isize - 1) as usize;
    let cy = (c.y as isize).clamp(0, ny as isize - 1) as usize;
    let cz = (c.z as isize).clamp(0, nz as isize - 1) as usize;

    let mut best_sq = f32::INFINITY;
    let mut best_part = usize::MAX;
    for dz in -1isize..=1 {
        let z = (cz as isize + dz).clamp(0, nz as isize - 1) as usize;
        for dy in -1isize..=1 {
            let y = (cy as isize + dy).clamp(0, ny as isize - 1) as usize;
            for dx in -1isize..=1 {
                let x = (cx as isize + dx).clamp(0, nx as isize - 1) as usize;
                for &ti in &cell_tris[(z * ny + y) * nx + x] {
                    let t = &tris[ti as usize];
                    let d2 = point_triangle_dist_sq(p, t.p0, t.p1, t.p2);
                    if d2 < best_sq {
                        best_sq = d2;
                        best_part = t.part_idx as usize;
                    }
                }
            }
        }
    }
    if best_part != usize::MAX {
        return best_part;
    }
    part_centers
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| p.distance_squared(**a).total_cmp(&p.distance_squared(**b)))
        .map_or(0, |(idx, _)| idx)
}

fn compact_manifold_subset(
    positions: &[f32],
    normals: &[f32],
    tri_indices: &[[u32; 3]],
    template: &ConditionedPart,
    fallback_bounds: t2a_types::Box3Bounds,
) -> ConditionedPart {
    let vcount = positions.len() / 3;
    let mut old_to_new = vec![u32::MAX; vcount];
    let mut sub_pos = Vec::new();
    let mut sub_norm = Vec::new();
    let mut sub_idx = Vec::with_capacity(tri_indices.len() * 3);
    for &[a, b, c] in tri_indices {
        for old_v in [a, b, c] {
            let vu = old_v as usize;
            let mapped = if old_to_new[vu] != u32::MAX {
                old_to_new[vu]
            } else {
                let id = (sub_pos.len() / 3) as u32;
                old_to_new[vu] = id;
                sub_pos.extend_from_slice(&positions[vu * 3..vu * 3 + 3]);
                sub_norm.extend_from_slice(&normals[vu * 3..vu * 3 + 3]);
                id
            };
            sub_idx.push(mapped);
        }
    }
    let out_bounds = compute_tight_bounds(&sub_pos).unwrap_or(fallback_bounds);
    ConditionedPart {
        source_vertices: Vec::new(),
        id: template.id.clone(),
        name: format!("{}_manifold", template.name),
        source_node_id: template.source_node_id.clone(),
        material_id: template.material_id.clone(),
        positions: sub_pos,
        normals: sub_norm,
        source_uvs: None,
        colors: None,
        indices: sub_idx,
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
        bounds: out_bounds,
        negative_scale_repaired: false,
        displaced_vertex_count: 0,
        flipped_triangles: 0,
        recomputed_normals: true,
        stripped_unused_vertex_colors: false,
    }
}

pub fn build_manifold_watertight_parts(
    parts: &[ConditionedPart],
    opts: &ManifoldOptions,
) -> T2aResult<Vec<ConditionedPart>> {
    if parts.is_empty() {
        return Err(T2aError::Geometry("manifold mode requires at least one part".to_string()));
    }
    let bounds = merge_bounds(&parts.iter().map(|p| p.bounds).collect::<Vec<_>>());
    let sz = bounds.size();
    let max_ext = sz[0].max(sz[1]).max(sz[2]).max(1.0e-3);
    let voxel = max_ext / opts.max_resolution.clamp(12, 96) as f32;
    let pad = 2.0 * voxel;
    let origin = GVec3::new(bounds.min[0] - pad, bounds.min[1] - pad, bounds.min[2] - pad);
    let nx = ((sz[0] + 2.0 * pad) / voxel).ceil() as usize + 1;
    let ny = ((sz[1] + 2.0 * pad) / voxel).ceil() as usize + 1;
    let nz = ((sz[2] + 2.0 * pad) / voxel).ceil() as usize + 1;

    let mut tris = Vec::new();
    for (pidx, part) in parts.iter().enumerate() {
        for tri in part.indices.as_chunks::<3>().0 {
            let p0 = GVec3::from_slice(&part.positions[tri[0] as usize * 3..tri[0] as usize * 3 + 3]);
            let p1 = GVec3::from_slice(&part.positions[tri[1] as usize * 3..tri[1] as usize * 3 + 3]);
            let p2 = GVec3::from_slice(&part.positions[tri[2] as usize * 3..tri[2] as usize * 3 + 3]);
            tris.push(TriRef {
                p0,
                p1,
                p2,
                bmin: p0.min(p1).min(p2),
                bmax: p0.max(p1).max(p2),
                part_idx: pidx as u32,
            });
        }
    }

    let cell_count = nx * ny * nz;
    let mut cell_tris: Vec<Vec<u32>> = vec![Vec::new(); cell_count];
    for (ti, t) in tris.iter().enumerate() {
        let min_c = ((t.bmin - origin) / voxel).floor();
        let max_c = ((t.bmax - origin) / voxel).ceil();
        let x0 = (min_c.x as isize - 1).clamp(0, nx as isize - 1) as usize;
        let y0 = (min_c.y as isize - 1).clamp(0, ny as isize - 1) as usize;
        let z0 = (min_c.z as isize - 1).clamp(0, nz as isize - 1) as usize;
        let x1 = (max_c.x as isize + 1).clamp(0, nx as isize - 1) as usize;
        let y1 = (max_c.y as isize + 1).clamp(0, ny as isize - 1) as usize;
        let z1 = (max_c.z as isize + 1).clamp(0, nz as isize - 1) as usize;
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    cell_tris[(z * ny + y) * nx + x].push(ti as u32);
                }
            }
        }
    }

    let num_parts = parts.len();
    let max_d = 2.0 * voxel;
    let slices: Vec<(Vec<f32>, Vec<f32>, bool)> = (0..nz)
        .into_par_iter()
        .map(|z| {
            let mut s_sdf = vec![max_d; nx * ny];
            let mut s_dist = vec![max_d; nx * ny];
            let mut any_in = false;
            if z == 0 || z == nz - 1 {
                return (s_sdf, s_dist, false);
            }
            let pz = origin.z + z as f32 * voxel;
            let ray_z = pz + 2.71e-5 * voxel;
            for y in 1..ny - 1 {
                let py = origin.y + y as f32 * voxel;
                let ray_y = py + 1.37e-5 * voxel;
                let mut hits: Vec<(f32, u32)> = Vec::new();
                for t in &tris {
                    if let Some(hx) = ray_x_triangle_hit(ray_y, ray_z, t) {
                        hits.push((hx, t.part_idx));
                    }
                }
                hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                let mut parity = vec![false; num_parts];
                let mut h_idx = 0usize;
                for x in 1..nx - 1 {
                    let px = origin.x + x as f32 * voxel;
                    while h_idx < hits.len() && hits[h_idx].0 <= px {
                        parity[hits[h_idx].1 as usize] = !parity[hits[h_idx].1 as usize];
                        h_idx += 1;
                    }
                    let inside = parity.iter().any(|&b| b);
                    let cell_i = (z * ny + y) * nx + x;
                    let p = GVec3::new(px, py, pz);
                    let mut best_sq = max_d * max_d;
                    for &ti in &cell_tris[cell_i] {
                        let t = &tris[ti as usize];
                        best_sq = best_sq.min(point_triangle_dist_sq(p, t.p0, t.p1, t.p2));
                    }
                    let d = best_sq.sqrt();
                    let local_i = y * nx + x;
                    s_dist[local_i] = d;
                    if inside {
                        any_in = true;
                        s_sdf[local_i] = -(d.max(1.0e-6));
                    } else {
                        s_sdf[local_i] = d.max(1.0e-6);
                    }
                }
            }
            (s_sdf, s_dist, any_in)
        })
        .collect();

    let has_interior = slices.iter().any(|(_, _, inside)| *inside);
    let mut sdf = Vec::with_capacity(cell_count);
    let shell_r = opts.shell_thickness_voxels.max(0.4) * voxel;
    for (z, (s_sdf, s_dist, _)) in slices.into_iter().enumerate() {
        if has_interior {
            sdf.extend_from_slice(&s_sdf);
        } else {
            for y in 0..ny {
                for x in 0..nx {
                    let border = x == 0 || x == nx - 1 || y == 0 || y == ny - 1 || z == 0 || z == nz - 1;
                    let v = if border { max_d } else { s_dist[y * nx + x] - shell_r };
                    sdf.push(if v.abs() < 1.0e-6 { 1.0e-6 } else { v });
                }
            }
        }
    }

    let (positions, indices) = extract_marching_tetrahedra(&sdf, [nx, ny, nz], origin, voxel);
    if positions.is_empty() || indices.is_empty() {
        return Err(T2aError::Geometry("manifold voxelization produced empty surface".to_string()));
    }

    let vcount = positions.len() / 3;
    let mut normals_acc = vec![GVec3::ZERO; vcount];
    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let (area, n) = triangle_area_and_normal(
            GVec3::from_slice(&positions[i0 * 3..i0 * 3 + 3]),
            GVec3::from_slice(&positions[i1 * 3..i1 * 3 + 3]),
            GVec3::from_slice(&positions[i2 * 3..i2 * 3 + 3]),
        );
        let w = n * area.max(1.0e-12);
        normals_acc[i0] += w;
        normals_acc[i1] += w;
        normals_acc[i2] += w;
    }
    let mut normals = Vec::with_capacity(vcount * 3);
    for acc in normals_acc {
        let unit = if acc.length_squared() > 1.0e-12 { acc.normalize() } else { GVec3::Y };
        normals.extend_from_slice(&unit.to_array());
    }

    let distinct_mats: BTreeMap<&str, usize> = parts
        .iter()
        .enumerate()
        .map(|(idx, p)| (p.material_id.as_str(), idx))
        .collect();
    if distinct_mats.len() <= 1 {
        let tris_all: Vec<[u32; 3]> = indices.as_chunks::<3>().0.to_vec();
        return Ok(vec![compact_manifold_subset(
            &positions,
            &normals,
            &tris_all,
            &parts[0],
            bounds,
        )]);
    }

    let part_centers: Vec<GVec3> = parts.iter().map(|p| GVec3::from_array(p.bounds.center())).collect();
    let tri_chunks = indices.as_chunks::<3>().0;
    let tri_owners: Vec<usize> = tri_chunks
        .par_iter()
        .map(|&[i0, i1, i2]| {
            let c = (GVec3::from_slice(&positions[i0 as usize * 3..i0 as usize * 3 + 3])
                + GVec3::from_slice(&positions[i1 as usize * 3..i1 as usize * 3 + 3])
                + GVec3::from_slice(&positions[i2 as usize * 3..i2 as usize * 3 + 3]))
                / 3.0;
            nearest_part_for_point(c, origin, voxel, [nx, ny, nz], &cell_tris, &tris, &part_centers)
        })
        .collect();

    let mut by_mat: BTreeMap<String, (usize, Vec<[u32; 3]>)> = BTreeMap::new();
    for (&tri, owner) in tri_chunks.iter().zip(tri_owners) {
        let mat_id = parts[owner].material_id.clone();
        let entry = by_mat.entry(mat_id).or_insert_with(|| (owner, Vec::new()));
        entry.1.push(tri);
    }

    let out_parts: Vec<ConditionedPart> = by_mat
        .into_values()
        .filter(|(_, tlist)| !tlist.is_empty())
        .map(|(owner, tlist)| compact_manifold_subset(&positions, &normals, &tlist, &parts[owner], bounds))
        .collect();
    Ok(out_parts)
}
