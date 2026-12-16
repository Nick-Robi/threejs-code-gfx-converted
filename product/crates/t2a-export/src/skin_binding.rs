use std::collections::{HashMap, HashSet};

use glam::{Mat3, Mat4, Quat, Vec3};
use gltf_json as json;
use t2a_types::{
    ConditionedSubmeshData, PivotNormalization, SkeletonNodeKind, T2aError, T2aResult, TransformTrs,
};

use crate::glb_accessors::push_mat4_accessor;
use crate::glb_writer::CanonicalGlbInput;
use crate::skeleton_math::{apply_trs, trs_to_mat4};
use crate::skeleton_nodes::SkeletonBuildOutput;

pub(crate) struct Skin<'a> {
    pub index: json::Index<json::Skin>,
    pub joints: &'a [u16],
    pub weights: &'a [f32],
    pub frame: Option<TransformTrs>,
}

fn valid_matrix(m: &[f32; 16]) -> bool {
    let det = Mat4::from_cols_array(m).determinant();
    m.iter().all(|v| v.is_finite())
        && det.is_finite()
        && det != 0.
        && [m[3], m[7], m[11], m[15]] == [0., 0., 0., 1.]
}

fn valid_trs(t: &TransformTrs) -> bool {
    t.position
        .iter()
        .chain(&t.scale)
        .chain(&t.rotation)
        .all(|v| v.is_finite())
        && !t.scale.contains(&0.)
        && t.rotation.iter().any(|v| *v != 0.)
}

fn preserve_joint_hierarchy(
    root: &mut json::Root,
    skel: &mut SkeletonBuildOutput,
    input: &CanonicalGlbInput<'_>,
) -> T2aResult<()> {
    let nodes: HashMap<_, _> = input
        .skeleton
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n))
        .collect();
    if nodes.len() != input.skeleton.nodes.len() {
        return Err(T2aError::Export("ambiguous skin node IDs".into()));
    }
    let mut checked = HashSet::new();
    for bone in input.submeshes.iter().flat_map(|s| &s.skin_bone_node_ids) {
        let mut id = bone.as_str();
        let mut path = HashSet::new();
        while !checked.contains(id) {
            let invalid = || T2aError::Export(format!("invalid skin bone or parent '{id}'"));
            let node = nodes.get(id).ok_or_else(invalid)?;
            let index = skel.node_indices.get(id).ok_or_else(invalid)?;
            if !path.insert(id)
                || !valid_matrix(&node.world_matrix)
                || !valid_trs(&node.local_transform)
                || !valid_trs(&node.world_transform)
            {
                return Err(invalid());
            }
            let world = Mat4::from_cols_array(&node.world_matrix);
            let (local, composed) = if let Some(pid) = node.parent_id.as_deref() {
                let parent = nodes.get(pid).ok_or_else(invalid)?;
                let parent_matrix = Mat4::from_cols_array(&parent.world_matrix);
                (
                    node.local_transform,
                    parent_matrix * trs_to_mat4(&node.local_transform),
                )
            } else {
                if id != input.skeleton.root_node_id {
                    return Err(invalid());
                }
                (node.world_transform, trs_to_mat4(&node.world_transform))
            };
            if !composed
                .to_cols_array()
                .iter()
                .zip(node.world_matrix)
                .all(|(a, b)| (a - b).abs() <= 1e-5 * b.abs().max(1.))
            {
                return Err(invalid());
            }
            // WHY(invariant): Decomposing sheared world matrices loses the authored `local_transform` below a nonuniform scale.
            let out = &mut root.nodes[index.value()];
            out.translation = None;
            out.rotation = None;
            out.scale = None;
            apply_trs(out, &local);
            skel.node_world_matrices.insert(id.to_string(), world);
            let Some(parent) = node.parent_id.as_deref() else {
                break;
            };
            id = parent;
        }
        checked.extend(path);
        if nodes[bone.as_str()].node_kind != SkeletonNodeKind::BoneHint {
            return Err(T2aError::Export(format!(
                "skin joint '{bone}' is not a bone"
            )));
        }
    }
    Ok(())
}

fn valid_influences(joints: &[u16], weights: &[f32], count: usize, bones: usize) -> bool {
    if joints.len() != 4 * count || weights.len() != joints.len() {
        return false;
    }
    joints
        .as_chunks::<4>()
        .0
        .iter()
        .zip(weights.as_chunks::<4>().0)
        .all(|(j, w)| {
            (w.iter().sum::<f32>() - 1.).abs() <= 1e-5
                && (0..4).all(|i| {
                    usize::from(j[i]) < bones
                        && (0.0..=1.0).contains(&w[i])
                        && (w[i] == 0. || !(0..i).any(|k| j[k] == j[i] && w[k] > 0.))
                })
        })
}

fn skin_frame(world: &[f32; 16], pivot: &PivotNormalization) -> T2aResult<Option<TransformTrs>> {
    let world = Mat4::from_cols_array(world);
    let mut axes = [world.x_axis, world.y_axis, world.z_axis].map(|v| v.truncate().as_dvec3());
    // WHY(spec): glTF nodes cannot encode shear. Right Jacobi rotations preserve W W^T and hence the skinned normal transform.
    for _ in 0..12 {
        let mut changed = false;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let (a, b) = (axes[i], axes[j]);
            let dot = a.dot(b);
            if dot.abs() <= 1e-7 * a.length() * b.length() {
                continue;
            }
            let tau = (b.length_squared() - a.length_squared()) / (2. * dot);
            let t = tau.signum() / (tau.abs() + tau.hypot(1.));
            let c = 1. / t.hypot(1.);
            axes[i] = (a - b * t) * c;
            axes[j] = (b + a * t) * c;
            changed = true;
        }
        if !changed {
            break;
        }
    }
    let scale = Vec3::from_array(axes.map(|a| a.length() as f32)) * pivot.unit_scale;
    let position =
        world.w_axis.truncate() * pivot.unit_scale + Vec3::from_array(pivot.translation_offset);
    let [mut x, y, z] = axes.map(|a| a.normalize().as_vec3());
    if world.determinant() < 0. {
        x = -x;
    }
    let basis = Mat3::from_cols(x, y, z);
    if !position.is_finite()
        || !scale.is_finite()
        || scale.min_element() <= 0.
        || !(basis.transpose() * basis).abs_diff_eq(Mat3::IDENTITY, 1e-6)
    {
        return Err(T2aError::Export("invalid skin coordinate frame".into()));
    }
    if scale.max_element() - scale.min_element() <= 1e-6 * scale.max_element() {
        return Ok(None);
    }
    Ok(Some(TransformTrs {
        scale: scale.to_array(),
        rotation: Quat::from_mat3(&basis).normalize().to_array(),
        position: position.to_array(),
    }))
}

fn build_skin<'a>(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    sub: &'a ConditionedSubmeshData,
    skel: &SkeletonBuildOutput,
    pivot: &PivotNormalization,
) -> T2aResult<Option<Skin<'a>>> {
    let ids = &sub.skin_bone_node_ids;
    let invalid = || T2aError::Export(format!("invalid or incomplete skin for '{}'", sub.id));
    let (Some(joints), Some(weights)) = (&sub.skin_joints, &sub.skin_weights) else {
        if sub.skin_joints.is_none()
            && sub.skin_weights.is_none()
            && ids.is_empty()
            && sub.skin_inverse_bind_matrices.is_none()
        {
            return Ok(None);
        }
        return Err(invalid());
    };
    if ids.is_empty()
        || ids.len() > 65536
        || ids.iter().any(|id| id.trim().is_empty())
        || ids.iter().collect::<HashSet<_>>().len() != ids.len()
        || !valid_influences(joints, weights, sub.positions.len() / 3, ids.len())
        || sub
            .orig_world_matrix
            .as_ref()
            .is_some_and(|m| !valid_matrix(m))
    {
        return Err(invalid());
    }
    let nodes = ids
        .iter()
        .map(|id| skel.node_indices.get(id).copied().ok_or_else(invalid))
        .collect::<T2aResult<Vec<_>>>()?;
    let legacy;
    let matrices = match &sub.skin_inverse_bind_matrices {
        Some(authored) => authored,
        // WHY(compat): Hand-built rest-only `ConditionedSubmeshData` predates captured world and inverse bind matrices.
        None if sub.orig_world_matrix.is_none() => {
            legacy = ids
                .iter()
                .map(|id| skel.node_world_matrices[id].inverse().to_cols_array())
                .collect();
            &legacy
        }
        None => return Err(invalid()),
    };
    if matrices.len() != ids.len() || !matrices.iter().all(valid_matrix) {
        return Err(invalid());
    }
    let frame = match &sub.orig_world_matrix {
        Some(world) => skin_frame(world, pivot)?,
        None => None,
    };
    let local_binds;
    let matrices = if let Some(trs) = &frame {
        let transform = trs_to_mat4(trs);
        local_binds = matrices
            .iter()
            .map(|m| (Mat4::from_cols_array(m) * transform).to_cols_array())
            .collect::<Vec<_>>();
        if !local_binds.iter().all(valid_matrix) || !transform.inverse().is_finite() {
            return Err(invalid());
        }
        &local_binds
    } else {
        matrices
    };
    let accessor = push_mat4_accessor(root, bin, &format!("{}_IBM", sub.id), matrices)?;
    let index = root.push(json::Skin {
        extensions: None,
        extras: None,
        inverse_bind_matrices: Some(accessor),
        joints: nodes,
        name: Some(format!("Skin_{}", sub.id)),
        skeleton: Some(skel.skeleton_root),
    });
    Ok(Some(Skin {
        index,
        frame,
        joints,
        weights,
    }))
}

pub(crate) fn build_skins<'a>(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    input: &CanonicalGlbInput<'a>,
    skel: &mut SkeletonBuildOutput,
) -> T2aResult<Vec<Option<Skin<'a>>>> {
    if input
        .submeshes
        .iter()
        .any(|s| !s.skin_bone_node_ids.is_empty())
    {
        preserve_joint_hierarchy(root, skel, input)?;
    }
    input
        .submeshes
        .iter()
        .map(|s| build_skin(root, bin, s, skel, &input.skeleton.pivot_normalization))
        .collect()
}
