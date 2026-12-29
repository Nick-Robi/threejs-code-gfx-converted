pub mod common;

use glam::{Affine3A, Mat4, Quat, Vec3};
use gltf::Gltf;
use t2a_export::{write_canonical_glb, CanonicalGlbInput};
use t2a_types::{ConditionedSubmeshData, SkeletonIr, SkeletonNodeKind, T2aResult, TransformTrs};

const CAPTURE: f32 = 0.73;
const OFFSET: Vec3 = Vec3::new(-1.1, 0.25, -1.2);
const UNIT: f32 = 0.5;
const EPS: f32 = 1e-5;
const WEIGHTS: [f32; 4] = [0., 0.375, 1., 0.75];

fn pivot() -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::splat(UNIT), Quat::IDENTITY, OFFSET)
}

fn hip() -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_y(0.31), Vec3::new(2.7, -1., 3.4))
}

fn elbow(angle: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_z(angle), Vec3::Y)
}

fn rig() -> SkeletonIr {
    let mut rig = common::make_test_skeleton();
    rig.primitive_spines.clear();
    rig.curve_skeleton_joints.clear();
    rig.pivot_normalization.unit_scale = UNIT;
    rig.pivot_normalization.translation_offset = OFFSET.to_array();
    let root = pivot() * hip();
    let transform = |m: Mat4| {
        let (s, q, t) = m.to_scale_rotation_translation();
        TransformTrs {
            scale: s.to_array(),
            rotation: q.to_array(),
            position: t.to_array(),
        }
    };
    for (node, (name, local, world)) in rig.nodes.iter_mut().zip([
        ("Hips", hip(), root),
        ("Elbow", elbow(CAPTURE), root * elbow(CAPTURE)),
    ]) {
        node.name = name.into();
        node.node_kind = SkeletonNodeKind::BoneHint;
        node.mesh_ids.clear();
        node.primitive_spine_id = None;
        node.local_transform = transform(local);
        node.world_transform = transform(world);
        node.world_matrix = world.to_cols_array();
        node.determinant = world.determinant();
        node.pivot_origin = node.world_transform.position;
    }
    rig
}

fn source_world(scale: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        scale,
        Quat::from_rotation_y(0.43) * Quat::from_rotation_x(-0.29),
        Vec3::new(2.3, 0.1, 3.6),
    )
}

fn source_mesh() -> ConditionedSubmeshData {
    let mut mesh = common::make_watertight_cube_submesh("Sleeve", "fabric", true);
    let turn = Quat::from_rotation_z(-0.39) * Quat::from_rotation_y(0.27);
    let rotate = |v: &mut [f32]| {
        let rotated = turn * Vec3::from_slice(v);
        v[..3].copy_from_slice(&rotated.to_array());
    };
    for v in mesh
        .positions
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .chain(mesh.normals.as_chunks_mut::<3>().0)
    {
        rotate(v);
    }
    for tangent in mesh.tangents.as_mut().unwrap().as_chunks_mut::<4>().0 {
        rotate(tangent);
    }
    mesh
}

fn condition(source: &ConditionedSubmeshData, world: Mat4, bind: Mat4) -> ConditionedSubmeshData {
    let mut part = source.clone();
    let canonical = pivot() * world;
    let mirrored = world.determinant() < 0.;
    let count = part.positions.len() / 3;
    for v in 0..count {
        let p = &mut part.positions[3 * v..][..3];
        p.copy_from_slice(&canonical.transform_point3(Vec3::from_slice(p)).to_array());
        let n = &mut part.normals[3 * v..][..3];
        let normal = world
            .inverse()
            .transpose()
            .transform_vector3(Vec3::from_slice(n));
        n.copy_from_slice(&normal.normalize().to_array());
        let t = &mut part.tangents.as_mut().unwrap()[4 * v..][..4];
        let tangent = world.transform_vector3(Vec3::from_slice(t));
        t[..3].copy_from_slice(&tangent.normalize().to_array());
        if mirrored {
            t[3] = -t[3];
        }
    }
    if mirrored {
        for face in part.indices.as_chunks_mut::<3>().0 {
            face.swap(1, 2);
        }
    }
    part.orig_world_matrix = Some(world.to_cols_array());
    part.skin_bone_node_ids = vec!["node_parent".into(), "node_child".into()];
    part.skin_joints = Some([0, 1, 0, 0].repeat(count));
    part.skin_weights = Some(
        (0..count)
            .flat_map(|v| {
                let w = WEIGHTS[v % 4];
                [1. - w, w, 0., 0.]
            })
            .collect(),
    );
    let inverse = |m| Mat4::from(Affine3A::from_mat4(m).inverse());
    part.skin_inverse_bind_matrices = Some(
        [hip(), hip() * elbow(0.)]
            .map(|joint| (inverse(joint) * bind * inverse(canonical)).to_cols_array())
            .to_vec(),
    );
    part
}

fn encode(mesh: &ConditionedSubmeshData) -> T2aResult<Vec<u8>> {
    let glb = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "Arm",
        submeshes: std::slice::from_ref(mesh),
        materials: &[common::make_unbaked_unlit_material("fabric", "Cloth")],
        skeleton: &rig(),
        generator: None,
        include_source_uv: true,
    })?;
    Ok(glb.bytes)
}

fn near(actual: Vec3, expected: Vec3, attribute: &str, v: usize, angle: f32) {
    assert!(
        actual.abs_diff_eq(expected, EPS),
        "{attribute} vertex {v} angle {angle}: got {actual}, expected {expected}"
    );
}

fn compare(world: Mat4, bind: Mat4) -> Mat4 {
    let source = source_mesh();
    let mesh = condition(&source, world, bind);
    let file = Gltf::from_slice(&encode(&mesh).unwrap()).unwrap();
    let frames = common::compose_gltf_world_matrices(&file);
    let data = file.blob.as_deref().unwrap();
    let node = file.nodes().find(|n| n.skin().is_some()).unwrap();
    let frame = frames[&mesh.name];
    assert!(matches!(
        node.transform(),
        gltf::scene::Transform::Decomposed { .. }
    ));
    assert!(frame.determinant() > 0.);
    let skin = node.skin().unwrap();
    let bones: Vec<_> = skin.joints().collect();
    assert_eq!(bones.len(), 2);
    assert_eq!(bones[0].name(), Some("Hips"));
    assert_eq!(bones[1].name(), Some("Elbow"));
    assert!(bones[0].children().any(|c| c.index() == bones[1].index()));
    let binds: Vec<_> = skin
        .reader(|_| Some(data))
        .read_inverse_bind_matrices()
        .unwrap()
        .map(|m| Mat4::from_cols_array_2d(&m))
        .collect();
    assert_eq!(binds.len(), 2);
    let prim = node.mesh().unwrap().primitives().next().unwrap();
    let read = prim.reader(|_| Some(data));
    let pos: Vec<_> = read
        .read_positions()
        .unwrap()
        .map(Vec3::from_array)
        .collect();
    let normals: Vec<_> = read.read_normals().unwrap().map(Vec3::from_array).collect();
    let tangents: Vec<_> = read.read_tangents().unwrap().collect();
    let joints: Vec<_> = read.read_joints(0).unwrap().into_u16().collect();
    let weights: Vec<_> = read.read_weights(0).unwrap().into_f32().collect();
    assert_eq!(joints.concat(), *mesh.skin_joints.as_ref().unwrap());
    assert_eq!(weights.concat(), *mesh.skin_weights.as_ref().unwrap());
    assert_eq!(
        read.read_colors(0)
            .unwrap()
            .into_rgba_f32()
            .flatten()
            .collect::<Vec<_>>(),
        *source.colors.as_ref().unwrap()
    );
    for (set, expected) in [
        (0, &source.bake_uvs),
        (1, source.source_uvs.as_ref().unwrap()),
    ] {
        let uv: Vec<_> = read
            .read_tex_coords(set)
            .unwrap()
            .into_f32()
            .flatten()
            .collect();
        assert_eq!(&uv, expected);
    }
    let indices: Vec<_> = read.read_indices().unwrap().into_u32().collect();
    assert_eq!(indices, mesh.indices);
    assert_eq!(pos.len() * 3, source.positions.len());
    assert_eq!(normals.len(), pos.len());
    assert_eq!(tangents.len(), pos.len());
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let [p, q, r] = [a, b, c].map(|i| pos[i as usize]);
        assert!((q - p).cross(r - p).dot(normals[a as usize]) > 0.);
    }
    let origin = hip().transform_point3(Vec3::Y);
    let axis = hip().transform_vector3(Vec3::Z);
    let inv_world = world.inverse();
    let inv_frame = frame.inverse();
    for angle in [CAPTURE, 0., -0.91, 0.] {
        let tip = if angle == CAPTURE {
            frames["Elbow"]
        } else {
            frames["Hips"] * elbow(angle)
        };
        let palette = [frames["Hips"] * binds[0], tip * binds[1]];
        let turn = Quat::from_axis_angle(axis, angle);
        for v in 0..pos.len() {
            let mix = WEIGHTS[v % 4];
            let bend = |d: Vec3| d.lerp(turn * d, mix);
            let blend = joints[v]
                .iter()
                .zip(weights[v])
                .fold(Mat4::ZERO, |sum, (&i, w)| sum + palette[usize::from(i)] * w);
            let point = bind.transform_point3(Vec3::from_slice(&source.positions[v * 3..]));
            let expected = (origin + bend(point - origin)) * UNIT + OFFSET;
            near(
                blend.transform_point3(pos[v]),
                expected,
                "position",
                v,
                angle,
            );
            let bound = bind.transform_vector3(Vec3::from_slice(&source.normals[v * 3..]));
            let local = inv_world.transform_vector3(bend(bound));
            let normal = inv_world.transpose().transform_vector3(local).normalize();
            let skinned = (inv_frame * blend).transform_vector3(normals[v]);
            let rendered = inv_frame.transpose().transform_vector3(skinned).normalize();
            near(rendered, normal, "shader normal", v, angle);
            let t = Vec3::from_slice(&tangents[v]);
            assert!(t.is_normalized() && normals[v].is_normalized());
            assert!(t.dot(normals[v]).abs() < EPS);
            assert_eq!(tangents[v][3], mesh.tangents.as_ref().unwrap()[4 * v + 3]);
            let input = Vec3::from_slice(&source.tangents.as_ref().unwrap()[v * 4..]);
            let tangent = bend(bind.transform_vector3(input)).normalize();
            near(
                blend.transform_vector3(t).normalize(),
                tangent,
                "tangent",
                v,
                angle,
            );
        }
    }
    frame
}

#[test]
fn scaled_skin_matches_source_at_capture_rest_rebend_and_return() {
    let world = source_world(Vec3::new(0.82, 1., 1.1));
    let frame = compare(world, world);
    assert!(frame.abs_diff_eq(pivot() * world, EPS));
}

#[test]
fn mirrored_skin_preserves_repaired_faces_and_tangent_handedness() {
    let world = source_world(Vec3::new(1.3, -0.7, 0.85));
    compare(world, Mat4::from_rotation_y(0.18) * world);
}

#[test]
fn scaled_parent_and_rotated_child_preserve_shear_through_skinning() {
    let parent = source_world(Vec3::new(0.6, 1.1, 1.7));
    let world = parent * Mat4::from_rotation_z(0.63) * Mat4::from_rotation_x(-0.74);
    compare(world, world);
}

#[test]
fn rigid_and_uniform_skins_keep_the_canonical_frame() {
    for scale in [Vec3::ONE, Vec3::splat(2.), Vec3::new(-1., 1., 1.)] {
        let world = source_world(scale);
        assert_eq!(compare(world, world), Mat4::IDENTITY);
    }
}
