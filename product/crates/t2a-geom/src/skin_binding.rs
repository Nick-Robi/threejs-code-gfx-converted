use std::collections::{HashMap, HashSet};

use glam::{DMat4, DVec3};
use t2a_types::{
    ClayTopologyMode, Mat4, PivotNormalization, RawSceneExtract, RawScenePart, SkeletonNodeKind,
    T2aError, T2aResult,
};

use crate::conditioner::ConditionedPart;
use crate::decode::{decode_f32_b64, decode_u16_b64};
use crate::mesh_math::{
    dmat4_from_mat4, mat4_from_dmat4, remap_u16_attribute, remap_vec_attribute,
};

pub(crate) struct Skin {
    pub joints: Vec<u16>,
    pub weights: Vec<f32>,
    pub matrices: Vec<Mat4>,
}

fn valid_matrix(m: &Mat4) -> bool {
    m.iter().all(|v| v.is_finite())
        && [m[3], m[7], m[11], m[15]] == [0., 0., 0., 1.]
        && dmat4_from_mat4(m).determinant() != 0.
}

fn rebase(matrices: &mut [Mat4], change: DMat4) -> T2aResult<()> {
    let inverse = change.inverse();
    for matrix in matrices {
        // WHY(invariant): Each transform baked into `positions` must cancel on the right of the joint's inverse bind.
        *matrix = mat4_from_dmat4(dmat4_from_mat4(matrix) * inverse);
        if !valid_matrix(matrix) {
            return Err(T2aError::Geometry(
                "invalid transformed inverse bind".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn apply_skin_pivot(
    part: &mut ConditionedPart,
    pivot: &PivotNormalization,
) -> T2aResult<()> {
    if let Some(matrices) = &mut part.skin_inverse_bind_matrices {
        let offset = DVec3::from_array(pivot.translation_offset.map(f64::from));
        let scale = DVec3::splat(f64::from(pivot.unit_scale));
        rebase(
            matrices,
            DMat4::from_translation(offset) * DMat4::from_scale(scale),
        )?;
        if part.positions.iter().any(|v| !v.is_finite()) {
            return Err(T2aError::Geometry(
                "nonfinite skin position after pivot".into(),
            ));
        }
    }
    Ok(())
}

impl Skin {
    pub fn decode(
        part: &RawScenePart,
        positions: &[f32],
        indices: &[u32],
    ) -> T2aResult<Option<Self>> {
        let ids = &part.skin_bone_node_ids;
        let invalid =
            || T2aError::Geometry(format!("invalid or incomplete skin for '{}'", part.id));
        let streams = (
            &part.skin_joints_b64,
            &part.skin_weights_b64,
            &part.skin_inverse_bind_matrices,
        );
        let (Some(j), Some(w), Some(binds)) = streams else {
            return if matches!(streams, (None, None, None)) && ids.is_empty() {
                Ok(None)
            } else {
                Err(invalid())
            };
        };
        let count = positions.len() / 3;
        if count == 0
            || count != part.vertex_count as usize
            || positions.iter().any(|v| !v.is_finite())
            || indices.is_empty()
            || indices.len() != 3 * part.triangle_count as usize
            || indices.iter().any(|&v| v as usize >= count)
            || ids.is_empty()
            || ids.len() > 65536
            || ids.iter().any(|id| id.trim().is_empty())
            || ids.iter().collect::<HashSet<_>>().len() != ids.len()
            || binds.len() != ids.len()
            || !binds.iter().all(valid_matrix)
            || !valid_matrix(&part.world_matrix)
        {
            return Err(invalid());
        }
        let joints = decode_u16_b64(j, "skin_joints")?;
        let weights = decode_f32_b64(w, "skin_weights")?;
        if joints.len() != count * 4
            || weights.len() != joints.len()
            || joints.iter().any(|&v| v as usize >= ids.len())
        {
            return Err(invalid());
        }
        for (joint, weight) in joints.as_chunks::<4>().0.iter().zip(weights.as_chunks::<4>().0) {
            if weight.iter().any(|w| !(0.0..=1.0).contains(w))
                || (weight.iter().sum::<f32>() - 1.).abs() > 1e-5
            {
                return Err(invalid());
            }
            for i in 1..4 {
                if weight[i] > 0. && (0..i).any(|k| joint[k] == joint[i] && weight[k] > 0.) {
                    return Err(invalid());
                }
            }
        }
        let mut matrices = binds.clone();
        rebase(&mut matrices, dmat4_from_mat4(&part.world_matrix))?;
        Ok(Some(Self {
            joints,
            weights,
            matrices,
        }))
    }

    pub fn remap(&mut self, xref: &[u32]) {
        self.joints = remap_u16_attribute(&self.joints, 4, xref);
        self.weights = remap_vec_attribute(&self.weights, 4, xref);
    }
}

pub(crate) fn check_rig(raw: &RawSceneExtract, mode: ClayTopologyMode) -> T2aResult<()> {
    if raw
        .parts
        .iter()
        .all(|part| part.skin_bone_node_ids.is_empty())
    {
        return Ok(());
    }
    if mode != ClayTopologyMode::HardSurface {
        return Err(T2aError::Geometry(
            "remeshing would discard skin weights".into(),
        ));
    }
    let nodes: HashMap<_, _> = raw
        .skeleton
        .nodes
        .iter()
        .map(|node| (&node.id, node))
        .collect();
    if nodes.len() != raw.skeleton.nodes.len() {
        return Err(T2aError::Geometry("ambiguous skin node IDs".into()));
    }
    for id in raw.parts.iter().flat_map(|p| &p.skin_bone_node_ids) {
        if !nodes.get(id).is_some_and(|node| {
            node.node_kind == SkeletonNodeKind::BoneHint && valid_matrix(&node.world_matrix)
        }) {
            return Err(T2aError::Geometry(format!("unresolved skin bone '{id}'")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use glam::{Mat4, Quat, Vec3};
    use t2a_types::{
        ClayTopologyMode, ConversionOptions, RawSceneExtract, RawScenePart,
        SkeletonExtractionMethod, SkeletonIr, SkeletonNodeKind, SCHEMA_VERSION,
    };

    use crate::{
        build_manifold_watertight_parts, build_three_tier_skeleton, condition_raw_parts,
        condition_raw_scene, condition_single_part, encode_f32_b64, encode_u16_b64, encode_u32_b64,
        unwrap_and_pack_dual_uv, ConditionOptions, DualUvOptions, ManifoldOptions,
    };

    fn part() -> RawScenePart {
        let world = Mat4::from_scale_rotation_translation(
            Vec3::new(-1.5, 1., 0.5),
            Quat::from_rotation_y(0.3),
            Vec3::new(4., 2., 3.),
        );
        RawScenePart {
            vertex_class_b64: None,
            id: "Limb".into(),
            name: "Limb".into(),
            source_node_id: "body".into(),
            material_id: "skin".into(),
            world_matrix: world.to_cols_array(),
            baked_instance_color: false,
            material_vertex_colors: false,
            material_mutates_vertex_normals: false,
            displaced_vertex_count: 0,
            vertex_count: 4,
            triangle_count: 2,
            positions_b64: encode_f32_b64(&[0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1.]),
            normals_b64: None,
            bake_local_positions_b64: None,
            bake_local_normals_b64: None,
            uvs_b64: Some(encode_f32_b64(&[0., 0., 1., 0., 0., 1., 1., 1.])),
            colors_b64: None,
            indices_b64: encode_u32_b64(&[0, 1, 2, 0, 3, 1]),
            skin_joints_b64: Some(encode_u16_b64(&[0, 1, 0, 0].repeat(4))),
            skin_weights_b64: Some(encode_f32_b64(&[
                1., 0., 0., 0., 0.75, 0.25, 0., 0., 0.5, 0.5, 0., 0., 0., 1., 0., 0.,
            ])),
            skin_bone_node_ids: vec!["hip".into(), "leg".into()],
            skin_inverse_bind_matrices: Some(vec![
                Mat4::IDENTITY.to_cols_array(),
                Mat4::from_translation(-Vec3::Y).to_cols_array(),
            ]),
        }
    }

    #[test]
    fn rebases_with_world_and_pivot_and_remaps_seams() {
        let opts = ConditionOptions {
            unit_scale: 0.25,
            ..ConditionOptions::default()
        };
        let output = condition_raw_parts(&[part()], &opts).unwrap();
        assert!(output.parts[0].negative_scale_repaired);
        let uv = unwrap_and_pack_dual_uv(&output.parts, &DualUvOptions::default());
        let sub = &uv.submeshes[0];
        let matrices = sub.skin_inverse_bind_matrices.as_ref().unwrap();
        let weights = sub.skin_weights.as_ref().unwrap();
        let joints = sub.skin_joints.as_ref().unwrap();
        assert!(sub.positions.len() > 12);
        let source_uvs = sub.source_uvs.as_ref().unwrap().as_chunks::<2>().0;
        for (i, source_uv) in source_uvs.iter().enumerate() {
            let id = (source_uv[0] + source_uv[1] * 2.) as usize;
            let expected = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z][id];
            let p = Vec3::from_slice(&sub.positions[3 * i..]);
            let hip = Mat4::from_cols_array(&matrices[0]).transform_point3(p);
            let leg = Mat4::from_cols_array(&matrices[1]).transform_point3(p);
            assert!(
                hip.abs_diff_eq(expected, 1e-5),
                "incorrect rest position {hip}"
            );
            assert!(leg.abs_diff_eq(expected - Vec3::Y, 1e-5));
            assert_eq!(weights[4 * i + 1], [0., 0.25, 0.5, 1.][id]);
            assert_eq!(&joints[4 * i..4 * i + 4], &[0, 1, 0, 0]);
        }
    }

    #[test]
    fn malformed_transfers_do_not_disappear_during_compaction() {
        let reject = |damage: fn(&mut RawScenePart)| {
            let mut raw = part();
            damage(&mut raw);
            assert!(condition_single_part(&raw, &ConditionOptions::default()).is_err());
        };
        reject(|p| p.skin_joints_b64 = None);
        reject(|p| p.skin_weights_b64 = Some(String::new()));
        reject(|p| p.skin_bone_node_ids.clear());
        reject(|p| p.skin_bone_node_ids[0] = "leg".into());
        reject(|p| p.skin_inverse_bind_matrices = None);
        reject(|p| p.skin_inverse_bind_matrices.as_mut().unwrap()[0][0] = f32::NAN);
        reject(|p| p.world_matrix = [0.; 16]);
        reject(|p| p.skin_joints_b64 = Some(encode_u16_b64(&[0; 12])));
        reject(|p| p.skin_weights_b64 = Some(encode_f32_b64(&[0.; 20])));
        reject(|p| p.skin_joints_b64 = Some(encode_u16_b64(&[0, 1, 2, 0].repeat(4))));
        reject(|p| p.skin_weights_b64 = Some(encode_f32_b64(&[1., 0., f32::NAN, 0.].repeat(4))));
        reject(|p| p.skin_weights_b64 = Some(encode_f32_b64(&[0.3, 0.3, 0., 0.].repeat(4))));
        reject(|p| p.skin_weights_b64 = Some(encode_f32_b64(&[1.5, -0.5, 0., 0.].repeat(4))));
        reject(|p| p.positions_b64 = encode_f32_b64(&[f32::INFINITY; 12]));
        reject(|p| p.indices_b64.clear());
    }

    #[test]
    fn voxel_remesh_cannot_strip_the_rig() {
        let output = condition_raw_parts(&[part()], &ConditionOptions::default()).unwrap();
        let opts = ManifoldOptions {
            max_resolution: 12,
            ..ManifoldOptions::default()
        };
        assert!(build_manifold_watertight_parts(&output.parts, &opts).is_err());
    }

    #[test]
    fn raw_scene_checks_joint_targets_and_remesh_modes() {
        let pivot = condition_raw_parts(&[part()], &ConditionOptions::default())
            .unwrap()
            .pivot_normalization;
        let skeleton = SkeletonIr {
            schema_version: SCHEMA_VERSION.into(),
            root_node_id: String::new(),
            extraction_method: SkeletonExtractionMethod::Analytical,
            pivot_normalization: pivot.clone(),
            nodes: vec![],
            primitive_spines: vec![],
            curve_skeleton_joints: vec![],
            symmetry_pairs: vec![],
        };
        let mut scene = RawSceneExtract {
            parts: vec![part()],
            materials: vec![],
            instance_stats: Default::default(),
            displacement_stats: Default::default(),
            skeleton: build_three_tier_skeleton(&skeleton, &[], &pivot, 1),
        };
        let mut options = ConversionOptions::default();
        assert!(condition_raw_scene(&scene, &options).is_err());
        scene.skeleton.nodes[0].node_kind = SkeletonNodeKind::BoneHint;
        let mut child = scene.skeleton.nodes[0].clone();
        child.id = "leg".into();
        child.parent_id = Some(scene.skeleton.root_node_id.clone());
        scene.skeleton.nodes[0].child_ids.push(child.id.clone());
        scene.skeleton.nodes.push(child);
        scene.parts[0].skin_bone_node_ids[0] = scene.skeleton.root_node_id.clone();
        let result = condition_raw_scene(&scene, &options).unwrap();
        assert_eq!(
            result.submeshes[0].skin_bone_node_ids,
            scene.parts[0].skin_bone_node_ids
        );
        for mode in [ClayTopologyMode::Quad, ClayTopologyMode::Manifold] {
            options.clay_mode = mode;
            assert!(condition_raw_scene(&scene, &options).is_err());
        }
    }
}
