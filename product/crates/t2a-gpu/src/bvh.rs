use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use rayon::prelude::*;
use t2a_types::{Box3Bounds, ConditionedSubmeshData};

pub use crate::uv_raster::{rasterize_uv_geometry, UvGeometryBuffers};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct BvhNode {
    pub aabb_min: [f32; 3],
    pub left_or_first: u32,
    pub aabb_max: [f32; 3],
    pub tri_count: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct BvhTri {
    pub v0: [f32; 3],
    pub _pad0: f32,
    pub e1: [f32; 3],
    pub _pad1: f32,
    pub e2: [f32; 3],
    pub _pad2: f32,
}

#[derive(Debug, Clone)]
pub struct LinearBvh {
    pub nodes: Vec<BvhNode>,
    pub tris: Vec<BvhTri>,
    pub scene_bounds: Box3Bounds,
}

#[derive(Clone, Copy)]
struct BuildPrim {
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    min: Vec3,
    max: Vec3,
    centroid: Vec3,
    morton: u32,
    orig_index: u32,
}

fn expand_bits_10(mut v: u32) -> u32 {
    v &= 0x0000_03ff;
    v = (v | (v << 16)) & 0x0300_00ff;
    v = (v | (v << 8)) & 0x0300_f00f;
    v = (v | (v << 4)) & 0x030c_30c3;
    v = (v | (v << 2)) & 0x0924_9249;
    v
}

fn morton_3d(x: f32, y: f32, z: f32) -> u32 {
    let xi = (x.clamp(0.0, 1.0) * 1023.0).round() as u32;
    let yi = (y.clamp(0.0, 1.0) * 1023.0).round() as u32;
    let zi = (z.clamp(0.0, 1.0) * 1023.0).round() as u32;
    expand_bits_10(xi) | (expand_bits_10(yi) << 1) | (expand_bits_10(zi) << 2)
}

fn build_root(prims: &[BuildPrim], nodes: &mut Vec<BvhNode>) {
    nodes.push(BvhNode::zeroed());
    build_into_slot(prims, 0, prims.len(), 0, 0, nodes);
}

fn build_into_slot(
    prims: &[BuildPrim],
    start: usize,
    end: usize,
    depth: u32,
    slot: usize,
    nodes: &mut Vec<BvhNode>,
) {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for p in &prims[start..end] {
        bmin = bmin.min(p.min);
        bmax = bmax.max(p.max);
    }

    let count = end - start;
    if count <= 4 || depth >= 56 {
        nodes[slot] = BvhNode {
            aabb_min: bmin.to_array(),
            left_or_first: start as u32,
            aabb_max: bmax.to_array(),
            tri_count: count as u32,
        };
        return;
    }

    let first_code = prims[start].morton;
    let last_code = prims[end - 1].morton;
    let split = if first_code == last_code {
        start + count / 2
    } else {
        let diff_bit = 31 - (first_code ^ last_code).leading_zeros();
        let mask = 1u32 << diff_bit;
        let mut lo = start;
        let mut hi = end - 1;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if (prims[mid].morton & mask) == 0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let candidate = lo + 1;
        if candidate <= start || candidate >= end {
            start + count / 2
        } else {
            candidate
        }
    };

    let left_idx = nodes.len();
    nodes.push(BvhNode::zeroed());
    let right_idx = nodes.len();
    nodes.push(BvhNode::zeroed());
    nodes[slot] = BvhNode {
        aabb_min: bmin.to_array(),
        left_or_first: left_idx as u32,
        aabb_max: bmax.to_array(),
        tri_count: 0,
    };

    build_into_slot(prims, start, split, depth + 1, left_idx, nodes);
    build_into_slot(prims, split, end, depth + 1, right_idx, nodes);
}

pub fn build_lbvh_from_triangles(triangles: &[([f32; 3], [f32; 3], [f32; 3])]) -> LinearBvh {
    let mut prims = Vec::with_capacity(triangles.len());
    let mut scene_min = Vec3::splat(f32::INFINITY);
    let mut scene_max = Vec3::splat(f32::NEG_INFINITY);
    let mut cent_min = Vec3::splat(f32::INFINITY);
    let mut cent_max = Vec3::splat(f32::NEG_INFINITY);

    for (idx, &(a, b, c)) in triangles.iter().enumerate() {
        let (v0, v1, v2) = (Vec3::from(a), Vec3::from(b), Vec3::from(c));
        if !(v0.is_finite() && v1.is_finite() && v2.is_finite()) {
            continue;
        }
        if (v1 - v0).cross(v2 - v0).length_squared() <= 1e-18 {
            continue;
        }
        let min = v0.min(v1).min(v2);
        let max = v0.max(v1).max(v2);
        let centroid = (v0 + v1 + v2) * (1.0 / 3.0);
        scene_min = scene_min.min(min);
        scene_max = scene_max.max(max);
        cent_min = cent_min.min(centroid);
        cent_max = cent_max.max(centroid);
        prims.push(BuildPrim {
            v0,
            v1,
            v2,
            min,
            max,
            centroid,
            morton: 0,
            orig_index: idx as u32,
        });
    }

    if prims.is_empty() {
        return LinearBvh {
            nodes: Vec::new(),
            tris: Vec::new(),
            scene_bounds: Box3Bounds {
                min: [0.0; 3],
                max: [0.0; 3],
            },
        };
    }

    let inv_ext = Vec3::ONE / (cent_max - cent_min).max(Vec3::splat(1e-6));
    for p in &mut prims {
        let rel = (p.centroid - cent_min) * inv_ext;
        p.morton = morton_3d(rel.x, rel.y, rel.z);
    }

    if prims.len() >= 4096 {
        prims.par_sort_unstable_by_key(|p| (p.morton, p.orig_index));
    } else {
        prims.sort_unstable_by_key(|p| (p.morton, p.orig_index));
    }

    let mut nodes = Vec::with_capacity(prims.len() * 2);
    build_root(&prims, &mut nodes);
    let tris = prims
        .iter()
        .map(|p| BvhTri {
            v0: p.v0.to_array(),
            _pad0: 0.0,
            e1: (p.v1 - p.v0).to_array(),
            _pad1: 0.0,
            e2: (p.v2 - p.v0).to_array(),
            _pad2: 0.0,
        })
        .collect();

    LinearBvh {
        nodes,
        tris,
        scene_bounds: Box3Bounds {
            min: scene_min.to_array(),
            max: scene_max.to_array(),
        },
    }
}

pub fn build_lbvh_from_submeshes(submeshes: &[ConditionedSubmeshData]) -> LinearBvh {
    let mut tris = Vec::new();
    for sub in submeshes {
        let vert_count = sub.positions.len() / 3;
        for &[a, b, c] in sub.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (a as usize, b as usize, c as usize);
            if i0 >= vert_count || i1 >= vert_count || i2 >= vert_count {
                continue;
            }
            let p0 = [sub.positions[i0 * 3], sub.positions[i0 * 3 + 1], sub.positions[i0 * 3 + 2]];
            let p1 = [sub.positions[i1 * 3], sub.positions[i1 * 3 + 1], sub.positions[i1 * 3 + 2]];
            let p2 = [sub.positions[i2 * 3], sub.positions[i2 * 3 + 1], sub.positions[i2 * 3 + 2]];
            tris.push((p0, p1, p2));
        }
    }
    build_lbvh_from_triangles(&tris)
}
