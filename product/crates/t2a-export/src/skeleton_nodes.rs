use std::collections::{HashMap, HashSet};

use glam::{Mat4, Quat, Vec3};
use gltf_json as json;
use serde_json::json as json_val;
use serde_json::value::RawValue;
use t2a_types::{
    AnalyticalPrimitiveSpine, CurveSkeletonJoint, SkeletonIr, SkeletonNodeIr, T2aError, T2aResult,
    TransformTrs,
};

pub use crate::skeleton_math::{
    compute_parent_relative_trs, rigid_inverse_local, spine_sample_frame_quat, trs_to_mat4,
};
use crate::skeleton_math::{
    apply_trs, is_identity_trs, sanitize_quat, sanitize_trs, sanitize_vec3, EPS_IDENTITY,
};

#[derive(Debug, Clone, Copy)]
struct ResolvedWorldPose {
    position: Vec3,
    rotation: Quat,
    is_rigid_unit_scale: bool,
}

fn to_raw_extras(value: &serde_json::Value) -> T2aResult<json::Extras> {
    let raw = serde_json::to_string(value)?;
    RawValue::from_string(raw)
        .map(Some)
        .map_err(|err| T2aError::Export(format!("failed to serialize glTF extras: {err}")))
}

fn push_child(root: &mut json::Root, parent: json::Index<json::Node>, child: json::Index<json::Node>) {
    let children = root.nodes[parent.value()].children.get_or_insert_with(Vec::new);
    if !children.contains(&child) {
        children.push(child);
    }
}

fn has_ancestor_cycle(start_id: &str, parent_lookup: &HashMap<&str, Option<&str>>) -> bool {
    let mut visited = HashSet::new();
    let mut cur = Some(start_id);
    while let Some(id) = cur {
        if !visited.insert(id) {
            return true;
        }
        cur = parent_lookup.get(id).copied().flatten();
    }
    false
}

struct HierarchyBuild {
    node_indices: HashMap<String, json::Index<json::Node>>,
    world_poses: HashMap<String, ResolvedWorldPose>,
}

fn append_hierarchy_nodes(
    root: &mut json::Root,
    nodes: &[SkeletonNodeIr],
    skeleton_root: json::Index<json::Node>,
) -> T2aResult<HierarchyBuild> {
    let by_id: HashMap<&str, &SkeletonNodeIr> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let parent_lookup: HashMap<&str, Option<&str>> = nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent_id.as_deref()))
        .collect();
    let mut gltf_indices = HashMap::with_capacity(nodes.len());
    let mut world_poses = HashMap::with_capacity(nodes.len());
    let mut deferred_edges = Vec::with_capacity(nodes.len());

    for sk_node in nodes {
        let valid_parent = sk_node
            .parent_id
            .as_deref()
            .filter(|pid| *pid != sk_node.id && by_id.contains_key(*pid))
            .filter(|_| !has_ancestor_cycle(&sk_node.id, &parent_lookup));

        let (local_trs, resolved_world) = if let Some(pid) = valid_parent {
            let parent = by_id[pid];
            let local = compute_parent_relative_trs(
                &parent.world_transform,
                &sk_node.local_transform,
                &sk_node.world_transform,
            );
            (local, sanitize_trs(&sk_node.world_transform))
        } else {
            let root_trs = if is_identity_trs(&sk_node.world_transform)
                && !is_identity_trs(&sk_node.local_transform)
            {
                sanitize_trs(&sk_node.local_transform)
            } else {
                sanitize_trs(&sk_node.world_transform)
            };
            (root_trs, root_trs)
        };

        let mut g_node = json::Node {
            name: Some(if sk_node.name.is_empty() {
                sk_node.id.clone()
            } else {
                sk_node.name.clone()
            }),
            extras: to_raw_extras(&json_val!({
                "three2assetNode": {
                    "id": sk_node.id,
                    "nodeKind": sk_node.node_kind,
                    "pivotOrigin": sk_node.pivot_origin,
                    "meshIds": sk_node.mesh_ids,
                    "primitiveSpineId": sk_node.primitive_spine_id,
                    "negativeScale": sk_node.negative_scale,
                }
            }))?,
            ..Default::default()
        };
        apply_trs(&mut g_node, &local_trs);
        let idx = root.push(g_node);
        gltf_indices.insert(sk_node.id.clone(), idx);
        let is_rigid_unit_scale = resolved_world.scale.iter().all(|s| (*s - 1.0).abs() <= 1e-3);
        world_poses.insert(
            sk_node.id.clone(),
            ResolvedWorldPose {
                position: Vec3::from_array(resolved_world.position),
                rotation: sanitize_quat(resolved_world.rotation),
                is_rigid_unit_scale,
            },
        );
        deferred_edges.push((idx, valid_parent.map(str::to_string)));
    }

    for (child_idx, parent_id) in deferred_edges {
        let parent_idx = parent_id
            .as_deref()
            .and_then(|pid| gltf_indices.get(pid).copied())
            .unwrap_or(skeleton_root);
        push_child(root, parent_idx, child_idx);
    }
    Ok(HierarchyBuild {
        node_indices: gltf_indices,
        world_poses,
    })
}

fn append_curve_joints(
    root: &mut json::Root,
    joints: &[CurveSkeletonJoint],
    skeleton_root: json::Index<json::Node>,
) -> T2aResult<()> {
    if joints.is_empty() {
        return Ok(());
    }
    let container = root.push(json::Node {
        name: Some("T2A_CurveSkeleton".to_string()),
        ..Default::default()
    });
    push_child(root, skeleton_root, container);

    let by_id: HashMap<&str, &CurveSkeletonJoint> =
        joints.iter().map(|j| (j.id.as_str(), j)).collect();
    let parent_lookup: HashMap<&str, Option<&str>> = joints
        .iter()
        .map(|j| (j.id.as_str(), j.parent_id.as_deref()))
        .collect();
    let mut gltf_indices = HashMap::with_capacity(joints.len());
    let mut deferred_edges = Vec::with_capacity(joints.len());

    for joint in joints {
        let valid_parent = joint
            .parent_id
            .as_deref()
            .filter(|pid| *pid != joint.id && by_id.contains_key(*pid))
            .filter(|_| !has_ancestor_cycle(&joint.id, &parent_lookup));

        let child_world = sanitize_vec3(joint.position, [0.0, 0.0, 0.0]);
        let local_pos = if let Some(pid) = valid_parent {
            child_world - sanitize_vec3(by_id[pid].position, [0.0, 0.0, 0.0])
        } else {
            child_world
        };
        let mut node = json::Node {
            name: Some(if joint.name.is_empty() {
                format!("Joint_{}", joint.id)
            } else {
                joint.name.clone()
            }),
            extras: to_raw_extras(&json_val!({
                "three2assetJoint": {
                    "id": joint.id,
                    "radius": joint.radius,
                    "sourceMeshIds": joint.source_mesh_ids,
                    "symmetryPairId": joint.symmetry_pair_id,
                }
            }))?,
            ..Default::default()
        };
        if local_pos.to_array().iter().any(|v| v.abs() > EPS_IDENTITY) {
            node.translation = Some(local_pos.to_array());
        }
        let idx = root.push(node);
        gltf_indices.insert(joint.id.clone(), idx);
        deferred_edges.push((idx, valid_parent.map(str::to_string)));
    }

    for (child_idx, parent_id) in deferred_edges {
        let parent_idx = parent_id
            .as_deref()
            .and_then(|pid| gltf_indices.get(pid).copied())
            .unwrap_or(container);
        push_child(root, parent_idx, child_idx);
    }
    Ok(())
}

fn append_spine_sockets(
    root: &mut json::Root,
    spines: &[AnalyticalPrimitiveSpine],
    skeleton_root: json::Index<json::Node>,
    node_indices: &HashMap<String, json::Index<json::Node>>,
    node_poses: &HashMap<String, ResolvedWorldPose>,
) -> T2aResult<()> {
    let mut fallback_container: Option<json::Index<json::Node>> = None;
    for spine in spines {
        if spine.samples.is_empty() {
            continue;
        }
        let attached_source = node_indices
            .get(&spine.source_node_id)
            .copied()
            .zip(node_poses.get(&spine.source_node_id).copied())
            .filter(|(_, pose)| pose.is_rigid_unit_scale);

        let (mut parent_idx, mut parent_pos, mut parent_rot) = match attached_source {
            Some((idx, pose)) => (idx, pose.position, pose.rotation),
            None => {
                let container = *fallback_container.get_or_insert_with(|| {
                    let c = root.push(json::Node {
                        name: Some("T2A_SpineSockets".to_string()),
                        ..Default::default()
                    });
                    push_child(root, skeleton_root, c);
                    c
                });
                (container, Vec3::ZERO, Quat::IDENTITY)
            }
        };

        for (sample_idx, sample) in spine.samples.iter().enumerate() {
            let world_pos = sanitize_vec3(sample.position, [0.0, 0.0, 0.0]);
            let world_rot = spine_sample_frame_quat(sample);
            let (local_pos, local_rot) =
                rigid_inverse_local(parent_pos, parent_rot, world_pos, world_rot);
            let trs = TransformTrs {
                position: local_pos.to_array(),
                rotation: local_rot.to_array(),
                scale: [1.0, 1.0, 1.0],
            };
            let mut socket_node = json::Node {
                name: Some(format!("Spine_{}_{sample_idx:02}", spine.id)),
                extras: to_raw_extras(&json_val!({
                    "three2assetSpineSocket": {
                        "spineId": spine.id,
                        "kind": spine.kind,
                        "sourceNodeId": spine.source_node_id,
                        "sampleIndex": sample_idx,
                        "t": sample.t,
                        "radius": sample.radius,
                    }
                }))?,
                ..Default::default()
            };
            apply_trs(&mut socket_node, &trs);
            let socket_idx = root.push(socket_node);
            push_child(root, parent_idx, socket_idx);
            parent_idx = socket_idx;
            parent_pos = world_pos;
            parent_rot = world_rot;
        }
    }
    Ok(())
}

pub struct SkeletonBuildOutput {
    pub skeleton_root: json::Index<json::Node>,
    pub node_indices: HashMap<String, json::Index<json::Node>>,
    pub mesh_id_to_node_id: HashMap<String, String>,
    pub node_world_matrices: HashMap<String, Mat4>,
    pub node_rigid_unit: HashMap<String, bool>,
}

fn node_local_mat4(node: &json::Node) -> (Mat4, bool) {
    let t = Vec3::from_array(node.translation.unwrap_or([0.0, 0.0, 0.0]));
    let r_arr = node
        .rotation
        .map(|q| q.0)
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let r = sanitize_quat(r_arr);
    let s_arr = node.scale.unwrap_or([1.0, 1.0, 1.0]);
    let unit_scale = s_arr.iter().all(|v| (*v - 1.0).abs() <= 1e-4);
    let m = Mat4::from_scale_rotation_translation(Vec3::from_array(s_arr), r, t);
    (m, unit_scale)
}

fn compute_composed_world_matrices(
    root: &json::Root,
    skeleton_root: json::Index<json::Node>,
    node_indices: &HashMap<String, json::Index<json::Node>>,
) -> (HashMap<String, Mat4>, HashMap<String, bool>) {
    let idx_to_id: HashMap<usize, &str> = node_indices
        .iter()
        .map(|(id, idx)| (idx.value(), id.as_str()))
        .collect();
    let mut world_mats = HashMap::with_capacity(node_indices.len());
    let mut rigid_flags = HashMap::with_capacity(node_indices.len());
    let mut stack = vec![(skeleton_root, Mat4::IDENTITY, true)];
    while let Some((cur, parent_m, parent_rigid)) = stack.pop() {
        let node = &root.nodes[cur.value()];
        let (local_m, local_unit) = node_local_mat4(node);
        let world_m = parent_m * local_m;
        let is_rigid = parent_rigid && local_unit && world_m.determinant() > 1e-6;
        if let Some(&id) = idx_to_id.get(&cur.value()) {
            world_mats.insert(id.to_string(), world_m);
            rigid_flags.insert(id.to_string(), is_rigid);
        }
        if let Some(children) = &node.children {
            for &ch in children {
                stack.push((ch, world_m, is_rigid));
            }
        }
    }
    (world_mats, rigid_flags)
}

pub fn append_skeleton_nodes_detailed(
    root: &mut json::Root,
    skeleton: &SkeletonIr,
    asset_root: json::Index<json::Node>,
) -> T2aResult<SkeletonBuildOutput> {
    let skeleton_root = root.push(json::Node {
        name: Some("T2A_SkeletonRoot".to_string()),
        extras: to_raw_extras(&json_val!({
            "three2assetSkeleton": {
                "schemaVersion": skeleton.schema_version,
                "rootNodeId": skeleton.root_node_id,
                "extractionMethod": skeleton.extraction_method,
                "pivotNormalization": skeleton.pivot_normalization,
                "symmetryPairs": skeleton.symmetry_pairs,
                "nodeCount": skeleton.nodes.len(),
                "spineCount": skeleton.primitive_spines.len(),
                "curveJointCount": skeleton.curve_skeleton_joints.len(),
            }
        }))?,
        ..Default::default()
    });
    push_child(root, asset_root, skeleton_root);

    let hierarchy = append_hierarchy_nodes(root, &skeleton.nodes, skeleton_root)?;
    append_curve_joints(root, &skeleton.curve_skeleton_joints, skeleton_root)?;
    append_spine_sockets(
        root,
        &skeleton.primitive_spines,
        skeleton_root,
        &hierarchy.node_indices,
        &hierarchy.world_poses,
    )?;

    let mut mesh_id_to_node_id = HashMap::new();
    for sk_node in &skeleton.nodes {
        for mid in &sk_node.mesh_ids {
            mesh_id_to_node_id
                .entry(mid.clone())
                .or_insert_with(|| sk_node.id.clone());
        }
    }
    let (node_world_matrices, node_rigid_unit) =
        compute_composed_world_matrices(root, skeleton_root, &hierarchy.node_indices);

    Ok(SkeletonBuildOutput {
        skeleton_root,
        node_indices: hierarchy.node_indices,
        mesh_id_to_node_id,
        node_world_matrices,
        node_rigid_unit,
    })
}

pub fn append_skeleton_nodes(
    root: &mut json::Root,
    skeleton: &SkeletonIr,
    asset_root: json::Index<json::Node>,
) -> T2aResult<json::Index<json::Node>> {
    append_skeleton_nodes_detailed(root, skeleton, asset_root).map(|out| out.skeleton_root)
}
