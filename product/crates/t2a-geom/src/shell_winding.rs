use glam::{DVec3, Vec3 as GVec3};

use crate::mesh_math::{build_position_weld_ids, triangle_area_and_normal};

fn dsu_find(parent: &mut [u32], mut x: u32) -> u32 {
    let mut root = x;
    while parent[root as usize] != root {
        root = parent[root as usize];
    }
    while parent[x as usize] != root {
        let next = parent[x as usize];
        parent[x as usize] = root;
        x = next;
    }
    root
}

fn dsu_union(parent: &mut [u32], a: u32, b: u32) {
    let ra = dsu_find(parent, a);
    let rb = dsu_find(parent, b);
    if ra != rb {
        if ra < rb {
            parent[rb as usize] = ra;
        } else {
            parent[ra as usize] = rb;
        }
    }
}

fn is_island_strictly_watertight(tris: &[usize], weld: &[u32], indices: &[u32]) -> bool {
    let mut edges: Vec<(u64, bool)> = Vec::with_capacity(tris.len() * 3);
    for &t in tris {
        let tri = &indices[t * 3..t * 3 + 3];
        let w = [
            weld[tri[0] as usize],
            weld[tri[1] as usize],
            weld[tri[2] as usize],
        ];
        if w[0] == w[1] || w[1] == w[2] || w[2] == w[0] {
            continue;
        }
        for e in 0..3 {
            let (a, b) = (w[e], w[(e + 1) % 3]);
            let (lo, hi, fwd) = if a < b { (a, b, true) } else { (b, a, false) };
            edges.push(((u64::from(lo) << 32) | u64::from(hi), fwd));
        }
    }
    let total_edges = edges.len();
    if total_edges < 12 {
        return false;
    }
    edges.sort_unstable_by_key(|e| e.0);
    let mut matched = 0usize;
    let mut i = 0usize;
    while i < edges.len() {
        let key = edges[i].0;
        let (mut fwd_cnt, mut rev_cnt) = (0usize, 0usize);
        while i < edges.len() && edges[i].0 == key {
            if edges[i].1 { fwd_cnt += 1; } else { rev_cnt += 1; }
            i += 1;
        }
        matched += fwd_cnt.min(rev_cnt) * 2;
    }
    // WHY(invariant): `repair_closed_shell_winding` requires 100% opposite-paired half-edges per island so open lathes never flip closed siblings.
    matched == total_edges
}

pub fn repair_closed_shell_winding(
    positions: &[f32],
    indices: &mut [u32],
    normals: Option<&mut [f32]>,
) -> u32 {
    let fcount = indices.len() / 3;
    if fcount < 4 {
        return 0;
    }

    let (weld, weld_count) = build_position_weld_ids(positions);
    let mut parent: Vec<u32> = (0..weld_count as u32).collect();
    for t in 0..fcount {
        let base = t * 3;
        let w0 = weld[indices[base] as usize];
        let w1 = weld[indices[base + 1] as usize];
        let w2 = weld[indices[base + 2] as usize];
        dsu_union(&mut parent, w0, w1);
        dsu_union(&mut parent, w0, w2);
    }

    let mut root_to_island = vec![u32::MAX; weld_count];
    let mut island_tris: Vec<Vec<usize>> = Vec::new();
    for t in 0..fcount {
        let root = dsu_find(&mut parent, weld[indices[t * 3] as usize]) as usize;
        if root_to_island[root] == u32::MAX {
            root_to_island[root] = island_tris.len() as u32;
            island_tris.push(Vec::new());
        }
        island_tris[root_to_island[root] as usize].push(t);
    }

    let vcount = positions.len() / 3;
    let mut negate_vert = vec![false; vcount];
    let mut flipped_total = 0u32;

    for tris in &island_tris {
        if tris.len() < 4 || !is_island_strictly_watertight(tris, &weld, indices) {
            continue;
        }

        let mut centroid = DVec3::ZERO;
        let mut total_area = 0.0f64;
        for &t in tris {
            let tri = &indices[t * 3..t * 3 + 3];
            let p0 = GVec3::from_slice(&positions[tri[0] as usize * 3..tri[0] as usize * 3 + 3]);
            let p1 = GVec3::from_slice(&positions[tri[1] as usize * 3..tri[1] as usize * 3 + 3]);
            let p2 = GVec3::from_slice(&positions[tri[2] as usize * 3..tri[2] as usize * 3 + 3]);
            let (a, _) = triangle_area_and_normal(p0, p1, p2);
            let af = f64::from(a);
            centroid += DVec3::new(
                f64::from(p0.x + p1.x + p2.x),
                f64::from(p0.y + p1.y + p2.y),
                f64::from(p0.z + p1.z + p2.z),
            ) * (af / 3.0);
            total_area += af;
        }
        if total_area <= 1.0e-9 {
            continue;
        }
        centroid /= total_area;

        let mut signed_vol_6 = 0.0f64;
        for &t in tris {
            let tri = &indices[t * 3..t * 3 + 3];
            let (i0, i1, i2) = (
                tri[0] as usize * 3,
                tri[1] as usize * 3,
                tri[2] as usize * 3,
            );
            let p0 = DVec3::new(f64::from(positions[i0]), f64::from(positions[i0 + 1]), f64::from(positions[i0 + 2])) - centroid;
            let p1 = DVec3::new(f64::from(positions[i1]), f64::from(positions[i1 + 1]), f64::from(positions[i1 + 2])) - centroid;
            let p2 = DVec3::new(f64::from(positions[i2]), f64::from(positions[i2 + 1]), f64::from(positions[i2 + 2])) - centroid;
            signed_vol_6 += p0.dot(p1.cross(p2));
        }

        let vol_eps = 1.0e-5 * total_area.powf(1.5);
        if signed_vol_6 >= -vol_eps {
            continue;
        }

        for &t in tris {
            indices.swap(t * 3 + 1, t * 3 + 2);
        }
        flipped_total += tris.len() as u32;

        if let Some(norms) = normals.as_deref() {
            let mut dot_sum = 0.0f64;
            for &t in tris {
                let tri = &indices[t * 3..t * 3 + 3];
                let (i0, i1, i2) = (tri[0] as usize * 3, tri[1] as usize * 3, tri[2] as usize * 3);
                let (_, fn_out) = triangle_area_and_normal(
                    GVec3::from_slice(&positions[i0..i0 + 3]),
                    GVec3::from_slice(&positions[i1..i1 + 3]),
                    GVec3::from_slice(&positions[i2..i2 + 3]),
                );
                let vn = GVec3::from_slice(&norms[i0..i0 + 3])
                    + GVec3::from_slice(&norms[i1..i1 + 3])
                    + GVec3::from_slice(&norms[i2..i2 + 3]);
                dot_sum += f64::from(fn_out.dot(vn));
            }
            if dot_sum < 0.0 {
                for &t in tris {
                    let base = t * 3;
                    negate_vert[indices[base] as usize] = true;
                    negate_vert[indices[base + 1] as usize] = true;
                    negate_vert[indices[base + 2] as usize] = true;
                }
            }
        }
    }

    if let Some(norms) = normals {
        for (v, &neg) in negate_vert.iter().enumerate() {
            if neg {
                let base = v * 3;
                norms[base] = -norms[base];
                norms[base + 1] = -norms[base + 1];
                norms[base + 2] = -norms[base + 2];
            }
        }
    }
    flipped_total
}
