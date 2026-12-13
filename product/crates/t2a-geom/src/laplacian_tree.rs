use glam::DVec3;
use t2a_types::{CurveSkeletonJoint, SymmetryAxis, SymmetryKind, SymmetryPair};

pub(crate) fn build_prim_mst(points: &[DVec3]) -> Vec<Option<usize>> {
    let k = points.len();
    let mut in_tree = vec![false; k];
    let mut parent = vec![None::<usize>; k];
    let mut key_dist = vec![f64::INFINITY; k];
    if k > 0 {
        key_dist[0] = 0.0;
    }
    for _ in 0..k {
        let mut u = usize::MAX;
        let mut best = f64::INFINITY;
        for i in 0..k {
            if !in_tree[i] && key_dist[i] < best {
                best = key_dist[i];
                u = i;
            }
        }
        if u == usize::MAX {
            break;
        }
        in_tree[u] = true;
        for v in 0..k {
            if !in_tree[v] {
                let d = points[u].distance_squared(points[v]);
                if d < key_dist[v] {
                    key_dist[v] = d;
                    parent[v] = Some(u);
                }
            }
        }
    }
    parent
}

pub fn detect_joint_symmetry_pairs(
    joints: &mut [CurveSkeletonJoint],
    bbox_diag: f32,
) -> Vec<SymmetryPair> {
    let eps_axis = (bbox_diag * 0.025).max(1.0e-3);
    let tol = (bbox_diag * 0.14).max(2.0e-2);
    let (mut left_idx, mut right_idx) = (Vec::new(), Vec::new());
    for (i, j) in joints.iter().enumerate() {
        if j.position[0] < -eps_axis {
            left_idx.push(i);
        } else if j.position[0] > eps_axis {
            right_idx.push(i);
        }
    }
    let mut candidates: Vec<(f32, usize, usize)> = Vec::new();
    for &li in &left_idx {
        let lp = joints[li].position;
        for &ri in &right_idx {
            let rp = joints[ri].position;
            let (dx, dy, dz) = (-lp[0] - rp[0], lp[1] - rp[1], lp[2] - rp[2]);
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist <= tol {
                candidates.push((dist, li, ri));
            }
        }
    }
    candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    let mut used = vec![false; joints.len()];
    let mut pairs = Vec::new();
    for (dist, li, ri) in candidates {
        if used[li] || used[ri] {
            continue;
        }
        used[li] = true;
        used[ri] = true;
        let (lid, rid) = (joints[li].id.clone(), joints[ri].id.clone());
        joints[li].symmetry_pair_id = Some(rid.clone());
        joints[ri].symmetry_pair_id = Some(lid.clone());
        if !joints[li].name.ends_with("_L") {
            joints[li].name.push_str("_L");
        }
        if !joints[ri].name.ends_with("_R") {
            joints[ri].name.push_str("_R");
        }
        pairs.push(SymmetryPair {
            left_id: lid,
            right_id: rid,
            axis: SymmetryAxis::X,
            plane_offset: 0.0,
            confidence: (1.0 - dist / tol).clamp(0.0, 1.0),
            kind: SymmetryKind::Joint,
        });
    }
    pairs
}
