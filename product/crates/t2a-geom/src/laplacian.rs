use std::collections::HashMap;

use glam::DVec3;
use nalgebra::Vector3;
use t2a_types::{CurveSkeletonJoint, SymmetryPair};

use crate::laplacian_solver::{compute_cotangent_laplacian, solve_contraction_cg};
use crate::laplacian_tree::build_prim_mst;

pub use crate::laplacian_tree::detect_joint_symmetry_pairs;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaplacianSkeletonOptions {
    pub max_joints: usize,
    pub iterations: usize,
    pub cg_max_iters: usize,
    pub cg_tol: f64,
    pub wl_initial: f64,
    pub wh_initial: f64,
    pub sl_scale: f64,
    pub max_solver_vertices: usize,
}

impl Default for LaplacianSkeletonOptions {
    fn default() -> Self {
        Self {
            max_joints: 24,
            iterations: 3,
            cg_max_iters: 64,
            cg_tol: 1.0e-5,
            wl_initial: 1.5,
            wh_initial: 1.0,
            sl_scale: 1.8,
            max_solver_vertices: 2000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LaplacianSkeletonResult {
    pub joints: Vec<CurveSkeletonJoint>,
    pub symmetry_pairs: Vec<SymmetryPair>,
}

struct WeldedMesh {
    verts: Vec<DVec3>,
    tris: Vec<[usize; 3]>,
    min_p: DVec3,
    max_p: DVec3,
    center: DVec3,
    diag: f64,
}

fn sanitize_and_weld(positions: &[f32], indices: &[u32], max_verts: usize) -> Option<WeldedMesh> {
    let raw_v = positions.len() / 3;
    let mut valid_mask = vec![false; raw_v];
    let mut min_p = DVec3::splat(f64::INFINITY);
    let mut max_p = DVec3::splat(f64::NEG_INFINITY);
    let mut valid_count = 0usize;

    for v in 0..raw_v {
        let (x, y, z) = (positions[v * 3], positions[v * 3 + 1], positions[v * 3 + 2]);
        if x.is_finite() && y.is_finite() && z.is_finite() {
            let p = DVec3::new(f64::from(x), f64::from(y), f64::from(z));
            valid_mask[v] = true;
            min_p = min_p.min(p);
            max_p = max_p.max(p);
            valid_count += 1;
        }
    }
    if valid_count < 3 {
        return None;
    }

    let diag = (max_p - min_p).length().max(1.0e-6);
    let center = 0.5 * (min_p + max_p);
    let mut eps = diag * 1.0e-5;
    if valid_count > max_verts {
        let ratio = (valid_count as f64 / max_verts as f64).cbrt();
        eps = eps.max(diag * 0.015 * ratio.min(4.0));
    }

    let mut weld_map: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut raw_to_welded = vec![usize::MAX; raw_v];
    let mut sums: Vec<DVec3> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    for v in 0..raw_v {
        if !valid_mask[v] {
            continue;
        }
        let p = DVec3::new(
            f64::from(positions[v * 3]),
            f64::from(positions[v * 3 + 1]),
            f64::from(positions[v * 3 + 2]),
        );
        let key = (
            ((p.x - min_p.x) / eps).round() as i64,
            ((p.y - min_p.y) / eps).round() as i64,
            ((p.z - min_p.z) / eps).round() as i64,
        );
        let id = *weld_map.entry(key).or_insert_with(|| {
            let next = sums.len();
            sums.push(DVec3::ZERO);
            counts.push(0);
            next
        });
        sums[id] += p;
        counts[id] += 1;
        raw_to_welded[v] = id;
    }

    let verts: Vec<DVec3> = sums
        .into_iter()
        .zip(counts)
        .map(|(s, c)| ((s / f64::from(c.max(1))) - center) / diag)
        .collect();

    let mut tris = Vec::with_capacity(indices.len() / 3);
    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= raw_v || i1 >= raw_v || i2 >= raw_v {
            continue;
        }
        let (a, b, c) = (raw_to_welded[i0], raw_to_welded[i1], raw_to_welded[i2]);
        if a == usize::MAX || b == usize::MAX || c == usize::MAX || a == b || b == c || c == a {
            continue;
        }
        tris.push([a, b, c]);
    }
    if verts.len() < 3 || tris.is_empty() {
        return None;
    }
    Some(WeldedMesh { verts, tris, min_p, max_p, center, diag })
}

fn uf_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn split_connected_components(n: usize, tris: &[[usize; 3]]) -> Vec<(Vec<usize>, Vec<[usize; 3]>)> {
    let mut parent: Vec<usize> = (0..n).collect();
    for &[a, b, c] in tris {
        let (ra, rb) = (uf_find(&mut parent, a), uf_find(&mut parent, b));
        if ra != rb {
            parent[rb] = ra;
        }
        let (ra2, rc) = (uf_find(&mut parent, a), uf_find(&mut parent, c));
        if ra2 != rc {
            parent[rc] = ra2;
        }
    }
    let mut comp_verts: HashMap<usize, Vec<usize>> = HashMap::new();
    for v in 0..n {
        comp_verts.entry(uf_find(&mut parent, v)).or_default().push(v);
    }
    let mut root_to_cid: HashMap<usize, usize> = HashMap::new();
    let mut comps: Vec<(Vec<usize>, Vec<[usize; 3]>)> = Vec::with_capacity(comp_verts.len());
    let mut global_to_local = vec![0usize; n];
    for (root, vs) in comp_verts {
        let cid = comps.len();
        root_to_cid.insert(root, cid);
        for (li, &gv) in vs.iter().enumerate() {
            global_to_local[gv] = li;
        }
        comps.push((vs, Vec::new()));
    }
    for &[a, b, c] in tris {
        let cid = root_to_cid[&uf_find(&mut parent, a)];
        comps[cid].1.push([global_to_local[a], global_to_local[b], global_to_local[c]]);
    }
    comps
}

fn contract_component(
    orig_verts: &[DVec3],
    comp_verts: &[usize],
    comp_tris: &[[usize; 3]],
    opts: &LaplacianSkeletonOptions,
) -> (Vec<DVec3>, DVec3, DVec3) {
    let m = comp_verts.len();
    let mut curr: Vec<DVec3> = comp_verts.iter().map(|&gv| orig_verts[gv]).collect();
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &p in &curr {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    if m < 3 || comp_tris.is_empty() {
        return (curr, lo, hi);
    }

    let mut wh = vec![opts.wh_initial.max(0.5); m];
    let mut wl = opts.wl_initial.clamp(0.25, 4.0);
    let (_, init_areas) = compute_cotangent_laplacian(&curr, comp_tris);

    for _ in 0..opts.iterations.max(1) {
        let (l, curr_areas) = compute_cotangent_laplacian(&curr, comp_tris);
        let lt = l.transpose();
        let v_in: Vec<Vector3<f64>> = curr.iter().map(|v| Vector3::new(v.x, v.y, v.z)).collect();
        let v_next = solve_contraction_cg(&l, &lt, wl, &wh, &v_in, opts.cg_max_iters, opts.cg_tol);
        for i in 0..m {
            let vn = v_next[i];
            if vn.x.is_finite() && vn.y.is_finite() && vn.z.is_finite() {
                // WHY(invariant): Contraction is a convex neighbor average so `v_next` vertices must remain inside component AABB.
                curr[i] = DVec3::new(vn.x, vn.y, vn.z).clamp(lo, hi);
            }
            let ratio = (init_areas[i].max(1.0e-12) / curr_areas[i].max(1.0e-12)).sqrt();
            wh[i] = (opts.wh_initial * ratio).clamp(0.5, 16.0);
        }
        wl = (wl * opts.sl_scale).min(8.0);
    }
    (curr, lo, hi)
}

pub fn extract_laplacian_curve_skeleton(
    positions: &[f32],
    indices: &[u32],
    source_mesh_ids: &[String],
    id_prefix: &str,
    opts: &LaplacianSkeletonOptions,
) -> LaplacianSkeletonResult {
    let Some(WeldedMesh { verts: orig_verts, tris, min_p, max_p, center, diag }) =
        sanitize_and_weld(positions, indices, opts.max_solver_vertices.max(64))
    else {
        return LaplacianSkeletonResult { joints: Vec::new(), symmetry_pairs: Vec::new() };
    };

    let n = orig_verts.len();
    let mut curr = orig_verts.clone();
    for (comp_verts, comp_tris) in split_connected_components(n, &tris) {
        let (contracted, _, _) = contract_component(&orig_verts, &comp_verts, &comp_tris, opts);
        for (&gv, p) in comp_verts.iter().zip(contracted) {
            curr[gv] = p;
        }
    }

    let world_contracted: Vec<DVec3> = curr.iter().map(|&v| (v * diag + center).clamp(min_p, max_p)).collect();
    let world_orig: Vec<DVec3> = orig_verts.iter().map(|&v| v * diag + center).collect();

    let max_k = opts.max_joints.min(n).max(1);
    let min_y = world_contracted.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let root_target = DVec3::new(center.x, min_y, center.z);
    let mut seed_idx = 0usize;
    let mut best_seed_d = f64::INFINITY;
    for (i, &p) in world_contracted.iter().enumerate() {
        let d = p.distance_squared(root_target);
        if d < best_seed_d {
            best_seed_d = d;
            seed_idx = i;
        }
    }

    let mut samples = Vec::with_capacity(max_k);
    samples.push(seed_idx);
    let mut min_d2: Vec<f64> = world_contracted
        .iter()
        .map(|&p| p.distance_squared(world_contracted[seed_idx]))
        .collect();
    let mut assign = vec![0usize; n];
    let stop_d2 = (1.0e-3 * diag).powi(2);

    while samples.len() < max_k {
        let mut far_idx = 0usize;
        let mut far_d2 = -1.0f64;
        for (i, &d) in min_d2.iter().enumerate() {
            if d > far_d2 {
                far_d2 = d;
                far_idx = i;
            }
        }
        if far_d2 <= stop_d2 {
            break;
        }
        let j_slot = samples.len();
        samples.push(far_idx);
        let sp = world_contracted[far_idx];
        for i in 0..n {
            let d = world_contracted[i].distance_squared(sp);
            if d < min_d2[i] {
                min_d2[i] = d;
                assign[i] = j_slot;
            }
        }
    }

    let k = samples.len();
    let sample_pts: Vec<DVec3> = samples.iter().map(|&s| world_contracted[s]).collect();
    let mut rad_sum = vec![0.0f64; k];
    let mut rad_cnt = vec![0u32; k];
    for i in 0..n {
        let j = assign[i];
        rad_sum[j] += world_orig[i].distance(sample_pts[j]);
        rad_cnt[j] += 1;
    }

    let parent = build_prim_mst(&sample_pts);
    let mut joints: Vec<CurveSkeletonJoint> = (0..k)
        .map(|i| {
            let p = sample_pts[i].clamp(min_p, max_p);
            let radius = (rad_sum[i] / f64::from(rad_cnt[i].max(1))).clamp(1.0e-4 * diag, 0.5 * diag) as f32;
            CurveSkeletonJoint {
                id: format!("{id_prefix}_{i:02}"),
                name: format!("curve_joint_{i:02}"),
                parent_id: parent[i].map(|pi| format!("{id_prefix}_{pi:02}")),
                position: [p.x as f32, p.y as f32, p.z as f32],
                radius,
                source_mesh_ids: source_mesh_ids.to_vec(),
                symmetry_pair_id: None,
            }
        })
        .collect();

    let symmetry_pairs = detect_joint_symmetry_pairs(&mut joints, diag as f32);
    LaplacianSkeletonResult { joints, symmetry_pairs }
}
