use glam::{Mat4, Quat, Vec3};
use t2a_export::{write_canonical_glb, CanonicalGlbInput};
use t2a_types::{
    Box3Bounds, ConditionedSubmeshData, ForwardAxis, PivotNormalization, SkeletonExtractionMethod,
    SkeletonIr, SkeletonNodeIr, SkeletonNodeKind, T2aResult, TransformTrs, UpAxis, SCHEMA_VERSION,
};

const CAPTURE: f32 = 0.76;
const REST: [Vec3; 3] = [Vec3::ZERO, Vec3::X, Vec3::new(0.0, 2.0, 0.0)];

fn pivot() -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::splat(0.5), Quat::IDENTITY, Vec3::new(-2., 1., 3.))
}

fn hip() -> Mat4 {
    Mat4::from_scale_rotation_translation(
        Vec3::new(1.4, 0.8, 1.2),
        Quat::from_rotation_y(-0.5),
        Vec3::new(4., -2., 0.5),
    )
}

fn knee(angle: f32) -> Mat4 {
    Mat4::from_translation(Vec3::Y) * Mat4::from_rotation_z(angle)
}

fn trs(m: Mat4) -> TransformTrs {
    let (scale, rotation, position) = m.to_scale_rotation_translation();
    TransformTrs {
        position: position.to_array(),
        rotation: rotation.to_array(),
        scale: scale.to_array(),
    }
}

fn node(id: &str, parent: Option<&str>, local: Mat4, world: Mat4) -> SkeletonNodeIr {
    SkeletonNodeIr {
        id: id.into(),
        name: id.into(),
        node_kind: SkeletonNodeKind::BoneHint,
        parent_id: parent.map(str::to_string),
        child_ids: if parent.is_none() {
            vec!["Knee".into()]
        } else {
            vec![]
        },
        local_transform: trs(local),
        world_transform: trs(world),
        world_matrix: world.to_cols_array(),
        local_bounds: None,
        world_bounds: None,
        pivot_origin: world.w_axis.truncate().to_array(),
        mesh_ids: vec![],
        primitive_spine_id: None,
        determinant: world.determinant(),
        negative_scale: false,
    }
}

fn skeleton() -> SkeletonIr {
    let root = pivot() * hip();
    SkeletonIr {
        schema_version: SCHEMA_VERSION.into(),
        root_node_id: "Hips".into(),
        extraction_method: SkeletonExtractionMethod::Analytical,
        pivot_normalization: PivotNormalization {
            original_min_y: -2.,
            translation_offset: [-2., 1., 3.],
            unit_scale: 0.5,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds {
                min: [-4., 0., -4.],
                max: [4., 5., 4.],
            },
        },
        nodes: vec![
            node("Hips", None, hip(), root),
            node("Knee", Some("Hips"), knee(CAPTURE), root * knee(CAPTURE)),
        ],
        primitive_spines: vec![],
        curve_skeleton_joints: vec![],
        symmetry_pairs: vec![],
    }
}

fn mesh(name: &str, offset: f32) -> ConditionedSubmeshData {
    let bind = hip() * Mat4::from_translation(Vec3::X * offset);
    let world = Mat4::from_translation(Vec3::Z * offset) * bind;
    let canonical = pivot() * world;
    let matrices = [hip(), hip() * knee(0.)]
        .map(|bone| (bone.inverse() * bind * canonical.inverse()).to_cols_array());
    ConditionedSubmeshData {
        id: name.into(),
        name: name.into(),
        source_node_id: name.into(),
        material_id: "cloth".into(),
        positions: REST
            .iter()
            .flat_map(|p| canonical.transform_point3(*p).to_array())
            .collect(),
        normals: hip()
            .transform_vector3(Vec3::Z)
            .normalize()
            .to_array()
            .repeat(3),
        bake_uvs: vec![0., 0., 1., 0., 0., 1.],
        source_uvs: Some(vec![0.1, 0.1, 0.9, 0.1, 0.1, 0.9]),
        tangents: Some([1., 0., 0., -1.].repeat(3)),
        colors: None,
        indices: vec![0, 1, 2],
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: Some(world.to_cols_array()),
        skin_joints: Some([0, 1, 0, 0].repeat(3)),
        skin_weights: Some(vec![1., 0., 0., 0., 0.25, 0.75, 0., 0., 0., 1., 0., 0.]),
        skin_bone_node_ids: vec!["Hips".into(), "Knee".into()],
        skin_inverse_bind_matrices: Some(matrices.to_vec()),
    }
}

fn write(parts: &[ConditionedSubmeshData], rig: &SkeletonIr) -> T2aResult<Vec<u8>> {
    Ok(write_canonical_glb(&CanonicalGlbInput {
        asset_name: "Player",
        submeshes: parts,
        materials: &[],
        skeleton: rig,
        generator: None,
        include_source_uv: true,
    })?
    .bytes)
}

fn world(node: &gltf::Node<'_>, doc: &gltf::Gltf) -> Mat4 {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let parent = doc
        .nodes()
        .find(|n| n.children().any(|c| c.index() == node.index()));
    parent.map_or(local, |p| world(&p, doc) * local)
}

#[test]
fn decoded_shared_rig_restores_rest_and_replays_capture_and_rebend() {
    let meshes = [mesh("Body", 0.), mesh("Coat", 0.37)];
    let bytes = write(&meshes, &skeleton()).unwrap();
    let glb = gltf::Gltf::from_slice(&bytes).unwrap();
    let bin = glb.blob.as_deref().unwrap();
    let mut shared = None;
    assert_eq!(glb.nodes().filter(|n| n.mesh().is_some()).count(), 2);
    for (i, input) in meshes.iter().enumerate() {
        let node = glb
            .nodes()
            .find(|n| n.name() == Some(input.name.as_str()))
            .unwrap();
        let skin = node.skin().unwrap();
        let joints: Vec<_> = skin.joints().collect();
        assert_eq!(joints.len(), 2);
        let ids = [joints[0].index(), joints[1].index()];
        assert_eq!(*shared.get_or_insert(ids), ids);
        assert!(joints[0].children().any(|n| n.index() == ids[1]));
        assert_eq!(joints[1].name(), Some("Knee"));
        let binds: Vec<_> = skin
            .reader(|_| Some(bin))
            .read_inverse_bind_matrices()
            .unwrap()
            .map(|mat| Mat4::from_cols_array_2d(&mat))
            .collect();
        assert_eq!(binds.len(), 2);
        let primitive = node.mesh().unwrap().primitives().next().unwrap();
        let reader = primitive.reader(|_| Some(bin));
        let pos: Vec<_> = reader
            .read_positions()
            .unwrap()
            .map(Vec3::from_array)
            .collect();
        let indices: Vec<_> = reader.read_joints(0).unwrap().into_u16().collect();
        let weights: Vec<_> = reader.read_weights(0).unwrap().into_f32().collect();
        assert_eq!(pos.len(), REST.len());
        assert_eq!(indices.concat(), *input.skin_joints.as_ref().unwrap());
        assert_eq!(weights.concat(), *input.skin_weights.as_ref().unwrap());
        assert_eq!(
            reader
                .read_indices()
                .unwrap()
                .into_u32()
                .collect::<Vec<_>>(),
            input.indices
        );
        assert_eq!(
            reader
                .read_tex_coords(1)
                .unwrap()
                .into_f32()
                .flatten()
                .collect::<Vec<_>>(),
            *input.source_uvs.as_ref().unwrap()
        );
        let frame = world(&node, &glb);
        let tangents: Vec<_> = reader.read_tangents().unwrap().collect();
        let canonical = input.tangents.as_ref().unwrap().as_chunks::<4>().0;
        assert_eq!(tangents.len(), canonical.len());
        for (t, expected) in tangents.iter().zip(canonical) {
            let direction = frame.transform_vector3(Vec3::from_slice(t)).normalize();
            assert!(Vec3::from_slice(t).is_normalized());
            assert!(direction.abs_diff_eq(Vec3::from_slice(expected), 1e-5));
            assert_eq!(t[3], expected[3]);
        }
        let hip_world = world(&joints[0], &glb);
        let captured = world(&joints[1], &glb);
        for angle in [0., CAPTURE, -0.8, 0.] {
            let pose = if angle == CAPTURE {
                captured
            } else {
                hip_world * knee(angle)
            };
            let bones = [hip_world * binds[0], pose * binds[1]];
            for (v, p) in pos.iter().enumerate() {
                let mut actual = Vec3::ZERO;
                for (joint, weight) in indices[v].iter().zip(weights[v]) {
                    actual += bones[*joint as usize].transform_point3(*p) * weight;
                }
                let rest = REST[v] + Vec3::X * (i as f32 * 0.37);
                let bent = knee(angle).transform_point3(rest - Vec3::Y);
                let expected =
                    (pivot() * hip()).transform_point3(rest.lerp(bent, [0., 0.75, 1.][v]));
                assert!(
                    actual.abs_diff_eq(expected, 1e-5),
                    "skin {} angle {angle} vertex {v} drifted: {actual} vs {expected}",
                    input.name
                );
            }
        }
    }
}

#[test]
fn malformed_skin_never_becomes_rigid_or_uses_a_posed_inverse() {
    let reject = |damage: fn(&mut ConditionedSubmeshData)| {
        let mut body = mesh("Body", 0.);
        damage(&mut body);
        assert!(write(&[body], &skeleton()).is_err());
    };
    reject(|m| m.skin_joints = None);
    reject(|m| m.skin_weights = None);
    reject(|m| m.skin_bone_node_ids.clear());
    reject(|m| m.skin_bone_node_ids[1] = "missing".into());
    reject(|m| m.skin_bone_node_ids[0] = "Knee".into());
    reject(|m| m.skin_joints.as_mut().unwrap().truncate(8));
    reject(|m| m.skin_weights.as_mut().unwrap().push(0.));
    reject(|m| m.skin_joints.as_mut().unwrap()[3] = 2);
    reject(|m| m.skin_weights.as_mut().unwrap()[0] = 0.);
    reject(|m| m.skin_weights.as_mut().unwrap()[0] = 0.75);
    reject(|m| m.skin_weights.as_mut().unwrap()[1] = -0.1);
    reject(|m| m.skin_weights.as_mut().unwrap()[2] = f32::NAN);
    reject(|m| m.skin_inverse_bind_matrices = None);
    reject(|m| m.skin_inverse_bind_matrices.as_mut().unwrap().clear());
    reject(|m| m.skin_inverse_bind_matrices.as_mut().unwrap()[1] = [0.; 16]);
    reject(|m| m.skin_inverse_bind_matrices.as_mut().unwrap()[1][3] = f32::INFINITY);
}

#[test]
fn broken_joint_hierarchy_is_rejected() {
    let parts = [mesh("Body", 0.)];
    let reject = |damage: fn(&mut SkeletonIr)| {
        let mut rig = skeleton();
        damage(&mut rig);
        assert!(write(&parts, &rig).is_err());
    };
    reject(|rig| rig.nodes.truncate(1));
    reject(|rig| rig.nodes[1].parent_id = Some("missing".into()));
    reject(|rig| rig.nodes[0].parent_id = Some("Knee".into()));
    reject(|rig| rig.nodes[1].world_matrix[12] = f32::NAN);
    reject(|rig| rig.nodes[1].local_transform.rotation[3] = f32::INFINITY);
    reject(|rig| rig.nodes[1].node_kind = SkeletonNodeKind::Mesh);
}
