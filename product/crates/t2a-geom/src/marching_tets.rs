use std::collections::HashMap;

use glam::Vec3 as GVec3;
use t2a_types::{Box3Bounds, ConditionedSubmeshData};

use crate::mesh_math::{compute_tight_bounds, merge_bounds};

pub fn is_watertight_manifold(submeshes: &[ConditionedSubmeshData]) -> bool {
    let bounds_list: Vec<Box3Bounds> = submeshes
        .iter()
        .filter_map(|s| compute_tight_bounds(&s.positions))
        .collect();
    if bounds_list.is_empty() {
        return false;
    }
    let bounds = merge_bounds(&bounds_list);
    let sz = bounds.size();
    let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt();
    let eps = (diag * 1.0e-5).max(1.0e-6);

    let total_v: usize = submeshes.iter().map(|s| s.positions.len() / 3).sum();
    let total_f: usize = submeshes.iter().map(|s| s.indices.len() / 3).sum();
    let mut weld_map: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(total_v);
    let mut links: Vec<(u32, u32, u32)> = Vec::with_capacity(total_f * 3);
    let mut tri_count = 0usize;

    for sub in submeshes {
        let mut vmap = Vec::with_capacity(sub.positions.len() / 3);
        for chunk in sub.positions.as_chunks::<3>().0 {
            let key = (
                (chunk[0] / eps).round() as i64,
                (chunk[1] / eps).round() as i64,
                (chunk[2] / eps).round() as i64,
            );
            let next = weld_map.len() as u32;
            let id = *weld_map.entry(key).or_insert(next);
            vmap.push(id);
        }
        for tri in sub.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= vmap.len() || i1 >= vmap.len() || i2 >= vmap.len() {
                return false;
            }
            let (a, b, c) = (vmap[i0], vmap[i1], vmap[i2]);
            if a == b || b == c || c == a {
                continue;
            }
            tri_count += 1;
            links.extend([(a, b, c), (b, c, a), (c, a, b)]);
        }
    }

    if tri_count < 4 {
        return false;
    }
    links.sort_unstable_by_key(|&(center, _, _)| center);
    let mut successor = vec![None; weld_map.len()];
    for fan in links.chunk_by(|a, b| a.0 == b.0) {
        for &(_, from, to) in fan {
            if successor[from as usize].replace(to).is_some() {
                return false;
            }
        }
        let start = fan[0].1;
        let mut current = start;
        for _ in fan {
            let Some(next) = successor[current as usize].take() else {
                return false;
            };
            current = next;
        }
        if current != start {
            return false;
        }
    }
    true
}

const KUHN_TETS: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 1, 7, 5],
    [0, 2, 7, 3],
    [0, 2, 6, 7],
    [0, 4, 5, 7],
    [0, 4, 7, 6],
];

pub fn extract_marching_tetrahedra(
    sdf: &[f32],
    dims: [usize; 3],
    origin: GVec3,
    voxel: f32,
) -> (Vec<f32>, Vec<u32>) {
    let [nx, ny, nz] = dims;
    let idx = |x: usize, y: usize, z: usize| -> usize { (z * ny + y) * nx + x };
    let grid_pos = |x: usize, y: usize, z: usize| -> GVec3 {
        origin + GVec3::new(x as f32 * voxel, y as f32 * voxel, z as f32 * voxel)
    };

    let mut positions: Vec<f32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut edge_vert: HashMap<(u32, u32), u32> = HashMap::new();

    let mut get_edge_vert = |va: usize, vb: usize, pa: GVec3, pb: GVec3, sa: f32, sb: f32| -> u32 {
        let key = if va < vb { (va as u32, vb as u32) } else { (vb as u32, va as u32) };
        *edge_vert.entry(key).or_insert_with(|| {
            let t = (sa / (sa - sb)).clamp(0.01, 0.99);
            let p = pa.lerp(pb, t);
            let id = (positions.len() / 3) as u32;
            positions.extend_from_slice(&p.to_array());
            id
        })
    };

    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let c_ids = [
                    idx(x, y, z),
                    idx(x + 1, y, z),
                    idx(x, y + 1, z),
                    idx(x + 1, y + 1, z),
                    idx(x, y, z + 1),
                    idx(x + 1, y, z + 1),
                    idx(x, y + 1, z + 1),
                    idx(x + 1, y + 1, z + 1),
                ];
                let neg_cnt = c_ids.iter().filter(|&&ci| sdf[ci] < 0.0).count();
                if neg_cnt == 0 || neg_cnt == 8 {
                    continue;
                }
                let c_pos = [
                    grid_pos(x, y, z),
                    grid_pos(x + 1, y, z),
                    grid_pos(x, y + 1, z),
                    grid_pos(x + 1, y + 1, z),
                    grid_pos(x, y, z + 1),
                    grid_pos(x + 1, y, z + 1),
                    grid_pos(x, y + 1, z + 1),
                    grid_pos(x + 1, y + 1, z + 1),
                ];

                for tet in KUHN_TETS {
                    let (mut inside, mut outside) = ([0usize; 4], [0usize; 4]);
                    let (mut ni, mut no) = (0usize, 0usize);
                    for (slot, &corner) in tet.iter().enumerate() {
                        if sdf[c_ids[corner]] < 0.0 {
                            inside[ni] = slot;
                            ni += 1;
                        } else {
                            outside[no] = slot;
                            no += 1;
                        }
                    }
                    if ni == 0 || ni == 4 {
                        continue;
                    }
                    let mut perm = [0usize; 4];
                    perm[..ni].copy_from_slice(&inside[..ni]);
                    perm[ni..4].copy_from_slice(&outside[..no]);
                    let mut inv = 0usize;
                    for a in 0..4 {
                        for b in a + 1..4 {
                            if perm[a] > perm[b] {
                                inv += 1;
                            }
                        }
                    }
                    let flip = inv % 2 == 1;
                    let c = |k: usize| tet[perm[k]];
                    let mut emit = |u: u32, v: u32, w: u32| {
                        if flip {
                            indices.extend_from_slice(&[u, w, v]);
                        } else {
                            indices.extend_from_slice(&[u, v, w]);
                        }
                    };
                    let mut ev = |a: usize, b: usize| {
                        let (ca, cb) = (c(a), c(b));
                        get_edge_vert(
                            c_ids[ca],
                            c_ids[cb],
                            c_pos[ca],
                            c_pos[cb],
                            sdf[c_ids[ca]],
                            sdf[c_ids[cb]],
                        )
                    };
                    if ni == 1 {
                        let (v01, v02, v03) = (ev(0, 1), ev(0, 2), ev(0, 3));
                        emit(v01, v02, v03);
                    } else if ni == 3 {
                        let (v03, v13, v23) = (ev(0, 3), ev(1, 3), ev(2, 3));
                        emit(v03, v13, v23);
                    } else {
                        let (v02, v03, v12, v13) = (ev(0, 2), ev(0, 3), ev(1, 2), ev(1, 3));
                        emit(v02, v03, v13);
                        emit(v02, v13, v12);
                    }
                }
            }
        }
    }

    (positions, indices)
}
