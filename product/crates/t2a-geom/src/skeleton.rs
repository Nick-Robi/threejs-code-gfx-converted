use std::collections::HashSet;

use glam::{DMat4, DVec3};
use t2a_types::{
    AnalyticalPrimitiveSpine, Box3Bounds, ConditionedSubmeshData, CurveSkeletonJoint, Mat4,
    PivotNormalization, SkeletonExtractionMethod, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind,
    SymmetryAxis, SymmetryKind, SymmetryPair, TransformTrs, Vec3, SCHEMA_VERSION,
};

use crate::laplacian::{
    detect_joint_symmetry_pairs, extract_laplacian_curve_skeleton, LaplacianSkeletonOptions,
};
use crate::mesh_math::{compute_tight_bounds, dmat4_from_mat4, mat4_from_dmat4};

fn remap_point(p: Vec3, old_pivot: &PivotNormalization, new_pivot: &PivotNormalization) -> Vec3 {
    let inv_old = if old_pivot.unit_scale.is_finite() && old_pivot.unit_scale.abs() > 1.0e-8 {
        1.0 / old_pivot.unit_scale
    } else {
        1.0
    };
    let s = new_pivot.unit_scale;
    [
        (p[0] - old_pivot.translation_offset[0]) * inv_old * s + new_pivot.translation_offset[0],
        (p[1] - old_pivot.translation_offset[1]) * inv_old * s + new_pivot.translation_offset[1],
        (p[2] - old_pivot.translation_offset[2]) * inv_old * s + new_pivot.translation_offset[2],
    ]
}

fn remap_bounds(
    bounds: &Box3Bounds,
    old_pivot: &PivotNormalization,
    new_pivot: &PivotNormalization,
) -> Box3Bounds {
    let a = remap_point(bounds.min, old_pivot, new_pivot);
    let b = remap_point(bounds.max, old_pivot, new_pivot);
    Box3Bounds {
        min: [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])],
        max: [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])],
    }
}

fn delta_pivot_mat4(old_pivot: &PivotNormalization, new_pivot: &PivotNormalization) -> DMat4 {
    let inv_old = if old_pivot.unit_scale.is_finite() && old_pivot.unit_scale.abs() > 1.0e-8 {
        1.0 / f64::from(old_pivot.unit_scale)
    } else {
        1.0
    };
    let s = f64::from(new_pivot.unit_scale) * inv_old;
    let ot = old_pivot.translation_offset;
    let nt = new_pivot.translation_offset;
    let tx = f64::from(nt[0]) - f64::from(ot[0]) * s;
    let ty = f64::from(nt[1]) - f64::from(ot[1]) * s;
    let tz = f64::from(nt[2]) - f64::from(ot[2]) * s;
    DMat4::from_translation(DVec3::new(tx, ty, tz)) * DMat4::from_scale(DVec3::splat(s))
}

fn synthesize_spine_joints(spine: &AnalyticalPrimitiveSpine) -> Vec<CurveSkeletonJoint> {
    let count = spine.samples.len().min(8);
    if count == 0 {
        return Vec::new();
    }
    let mut joints = Vec::with_capacity(count);
    let mut parent: Option<String> = None;
    for i in 0..count {
        let idx = if count == 1 {
            0
        } else {
            (i * (spine.samples.len() - 1)) / (count - 1)
        };
        let sample = &spine.samples[idx];
        let id = format!("{}_j{i:02}", spine.id);
        joints.push(CurveSkeletonJoint {
            id: id.clone(),
            name: format!("{}_spine_{i}", spine.source_node_id),
            parent_id: parent,
            position: sample.position,
            radius: sample.radius,
            source_mesh_ids: vec![spine.source_node_id.clone()],
            symmetry_pair_id: None,
        });
        parent = Some(id);
    }
    joints
}

fn detect_node_symmetry_pairs(nodes: &[SkeletonNodeIr], bbox_diag: f32) -> Vec<SymmetryPair> {
    let eps_axis = (bbox_diag * 0.025).max(1.0e-3);
    let tol = (bbox_diag * 0.12).max(2.0e-2);
    let mut left_idx = Vec::new();
    let mut right_idx = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.parent_id.is_none() {
            continue;
        }
        if n.pivot_origin[0] < -eps_axis {
            left_idx.push(i);
        } else if n.pivot_origin[0] > eps_axis {
            right_idx.push(i);
        }
    }

    let mut candidates: Vec<(f32, usize, usize)> = Vec::new();
    for &li in &left_idx {
        let lp = nodes[li].pivot_origin;
        for &ri in &right_idx {
            let rp = nodes[ri].pivot_origin;
            let dx = -lp[0] - rp[0];
            let dy = lp[1] - rp[1];
            let dz = lp[2] - rp[2];
            let d = (dx * dx + dy * dy + dz * dz).sqrt();
            if d <= tol {
                candidates.push((d, li, ri));
            }
        }
    }
    candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    let mut used = vec![false; nodes.len()];
    let mut pairs = Vec::new();
    for (dist, li, ri) in candidates {
        if used[li] || used[ri] {
            continue;
        }
        used[li] = true;
        used[ri] = true;
        pairs.push(SymmetryPair {
            left_id: nodes[li].id.clone(),
            right_id: nodes[ri].id.clone(),
            axis: SymmetryAxis::X,
            plane_offset: 0.0,
            confidence: (1.0 - dist / tol).clamp(0.0, 1.0),
            kind: SymmetryKind::Node,
        });
    }
    pairs
}

fn identity_mat4() -> Mat4 {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn synthesize_default_nodes(
    submeshes: &[ConditionedSubmeshData],
    pivot: &PivotNormalization,
) -> (String, Vec<SkeletonNodeIr>) {
    let root_id = "node_000".to_string();
    let child_ids: Vec<String> = (0..submeshes.len())
        .map(|i| format!("node_{:03}", i + 1))
        .collect();
    let mut nodes = Vec::with_capacity(submeshes.len() + 1);
    nodes.push(SkeletonNodeIr {
        id: root_id.clone(),
        name: "AssetRoot".to_string(),
        parent_id: None,
        child_ids: child_ids.clone(),
        node_kind: SkeletonNodeKind::Group,
        local_transform: TransformTrs::default(),
        world_transform: TransformTrs::default(),
        world_matrix: identity_mat4(),
        local_bounds: Some(pivot.normalized_bounds),
        world_bounds: Some(pivot.normalized_bounds),
        pivot_origin: [0.0, 0.0, 0.0],
        mesh_ids: Vec::new(),
        primitive_spine_id: None,
        determinant: 1.0,
        negative_scale: false,
    });
    for (i, sub) in submeshes.iter().enumerate() {
        let bounds = compute_tight_bounds(&sub.positions);
        let origin = bounds.map_or([0.0, 0.0, 0.0], |b| b.center());
        nodes.push(SkeletonNodeIr {
            id: child_ids[i].clone(),
            name: sub.name.clone(),
            parent_id: Some(root_id.clone()),
            child_ids: Vec::new(),
            node_kind: SkeletonNodeKind::Mesh,
            local_transform: TransformTrs::default(),
            world_transform: TransformTrs::default(),
            world_matrix: identity_mat4(),
            local_bounds: bounds,
            world_bounds: bounds,
            pivot_origin: origin,
            mesh_ids: vec![sub.source_node_id.clone()],
            primitive_spine_id: None,
            determinant: 1.0,
            negative_scale: false,
        });
    }
    (root_id, nodes)
}

fn clamp_point_to_bounds(p: Vec3, b: &Box3Bounds) -> Vec3 {
    [
        p[0].clamp(b.min[0], b.max[0]),
        p[1].clamp(b.min[1], b.max[1]),
        p[2].clamp(b.min[2], b.max[2]),
    ]
}

pub fn build_three_tier_skeleton(
    raw: &SkeletonIr,
    submeshes: &[ConditionedSubmeshData],
    pivot: &PivotNormalization,
    max_joints: usize,
) -> SkeletonIr {
    let old_pivot = &raw.pivot_normalization;
    let delta_mat = delta_pivot_mat4(old_pivot, pivot);
    let scale_ratio = if old_pivot.unit_scale.is_finite() && old_pivot.unit_scale.abs() > 1.0e-8 {
        pivot.unit_scale / old_pivot.unit_scale
    } else {
        pivot.unit_scale
    };

    let (root_node_id, nodes) = if raw.nodes.is_empty() {
        synthesize_default_nodes(submeshes, pivot)
    } else {
        let root_id = if raw.root_node_id.is_empty() {
            raw.nodes[0].id.clone()
        } else {
            raw.root_node_id.clone()
        };
        let aligned: Vec<SkeletonNodeIr> = raw
            .nodes
            .iter()
            .map(|n| {
                let mut node = n.clone();
                let world_m = delta_mat * dmat4_from_mat4(&node.world_matrix);
                node.world_matrix = mat4_from_dmat4(world_m);
                node.world_transform.position =
                    remap_point(node.world_transform.position, old_pivot, pivot);
                node.world_transform.scale = [
                    node.world_transform.scale[0] * scale_ratio,
                    node.world_transform.scale[1] * scale_ratio,
                    node.world_transform.scale[2] * scale_ratio,
                ];
                node.pivot_origin = remap_point(node.pivot_origin, old_pivot, pivot);
                node.world_bounds = node
                    .world_bounds
                    .as_ref()
                    .map(|b| remap_bounds(b, old_pivot, pivot));
                node
            })
            .collect();
        (root_id, aligned)
    };

    let world_bounds = &pivot.normalized_bounds;
    // WHY(invariant): Clamp pre-displacement analytical spine samples and joints inside post-displacement `normalized_bounds`.
    let mut primitive_spines: Vec<AnalyticalPrimitiveSpine> = raw
        .primitive_spines
        .iter()
        .filter(|s| s.samples.len() >= 2)
        .map(|s| {
            let mut spine = s.clone();
            spine.length *= scale_ratio;
            for r in &mut spine.profile_radii {
                *r *= scale_ratio;
            }
            for pt in &mut spine.samples {
                pt.position =
                    clamp_point_to_bounds(remap_point(pt.position, old_pivot, pivot), world_bounds);
                pt.radius *= scale_ratio;
            }
            spine
        })
        .collect();

    let mut tier2_joints: Vec<CurveSkeletonJoint> = raw
        .curve_skeleton_joints
        .iter()
        .map(|j| {
            let mut joint = j.clone();
            joint.position =
                clamp_point_to_bounds(remap_point(joint.position, old_pivot, pivot), world_bounds);
            joint.radius *= scale_ratio;
            joint.symmetry_pair_id = None;
            joint
        })
        .collect();
    if tier2_joints.is_empty() {
        for spine in &primitive_spines {
            tier2_joints.extend(synthesize_spine_joints(spine));
        }
    }

    let mut covered_nodes: HashSet<String> = HashSet::new();
    for spine in &primitive_spines {
        covered_nodes.insert(spine.source_node_id.clone());
    }
    for node in &nodes {
        if node.primitive_spine_id.is_some() {
            covered_nodes.insert(node.id.clone());
            for mid in &node.mesh_ids {
                covered_nodes.insert(mid.clone());
            }
        }
    }

    let mut merged_pos: Vec<f32> = Vec::new();
    let mut merged_idx: Vec<u32> = Vec::new();
    let mut uncovered_mesh_ids: Vec<String> = Vec::new();
    for sub in submeshes {
        if !covered_nodes.contains(&sub.source_node_id) {
            let base = (merged_pos.len() / 3) as u32;
            merged_pos.extend_from_slice(&sub.positions);
            merged_idx.extend(sub.indices.iter().map(|&idx| idx + base));
            uncovered_mesh_ids.push(sub.source_node_id.clone());
        }
    }

    let tier3_opts = LaplacianSkeletonOptions {
        max_joints: max_joints.clamp(1, 64),
        ..LaplacianSkeletonOptions::default()
    };
    let tier3 = if !merged_pos.is_empty() && !merged_idx.is_empty() {
        extract_laplacian_curve_skeleton(
            &merged_pos,
            &merged_idx,
            &uncovered_mesh_ids,
            "lap_j",
            &tier3_opts,
        )
    } else {
        crate::laplacian::LaplacianSkeletonResult {
            joints: Vec::new(),
            symmetry_pairs: Vec::new(),
        }
    };

    let has_analytical = !primitive_spines.is_empty() || !tier2_joints.is_empty();
    let has_laplacian = !tier3.joints.is_empty();
    let extraction_method = match (has_analytical, has_laplacian) {
        (true, true) => SkeletonExtractionMethod::Hybrid,
        (true, false) => SkeletonExtractionMethod::Analytical,
        (false, _) => SkeletonExtractionMethod::LaplacianContraction,
    };

    let mut curve_skeleton_joints = tier2_joints;
    curve_skeleton_joints.extend(tier3.joints);
    for j in &mut curve_skeleton_joints {
        j.symmetry_pair_id = None;
    }

    let sz = pivot.normalized_bounds.size();
    let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt().max(1.0e-3);
    let mut symmetry_pairs = detect_node_symmetry_pairs(&nodes, diag);
    symmetry_pairs.extend(detect_joint_symmetry_pairs(&mut curve_skeleton_joints, diag));
    primitive_spines.sort_by(|a, b| a.id.cmp(&b.id));

    SkeletonIr {
        schema_version: SCHEMA_VERSION.to_string(),
        root_node_id,
        extraction_method,
        pivot_normalization: pivot.clone(),
        nodes,
        primitive_spines,
        curve_skeleton_joints,
        symmetry_pairs,
    }
}
