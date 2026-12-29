pub mod common;

use gltf::animation::{Interpolation, Property};
use gltf::{Accessor, Gltf};
use t2a_export::glb_writer::{write_animated_glb_to_file, write_canonical_glb, CanonicalGlbInput};
use t2a_types::{ConditionedSubmeshData, MotionClip, PartMotion, SkeletonIr, TransformTrs};

fn input<'a>(
    parts: &'a [ConditionedSubmeshData],
    skeleton: &'a SkeletonIr,
) -> CanonicalGlbInput<'a> {
    CanonicalGlbInput {
        asset_name: "Fixture",
        submeshes: parts,
        materials: &[],
        skeleton,
        generator: None,
        include_source_uv: true,
    }
}

fn clip() -> MotionClip {
    let mut frames = vec![vec![0.; 72]; 4];
    frames[0][6] = 0.125;
    frames[1][6] = 0.25;
    frames[2][6] = -0.5;
    frames[3][6] = 0.125;
    let mut normals = vec![vec![0.; 72]; 4];
    normals[1][7] = -0.125;
    let track = PartMotion {
        positions: frames,
        normals,
        ..Default::default()
    };
    MotionClip {
        name: "Spring".into(),
        times: vec![0., 0.25, 0.5, 0.75],
        looped: true,
        parts: [("a".into(), track)].into(),
    }
}

fn values(doc: &Gltf, accessor: Accessor<'_>) -> Vec<f32> {
    let view = accessor.view().unwrap();
    let offset = view.offset() + accessor.offset();
    let bytes = &doc.blob.as_ref().unwrap()[offset..offset + accessor.size() * accessor.count()];
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

fn export(parts: &[ConditionedSubmeshData], clip: &MotionClip) -> Gltf {
    let path = common::fresh_temp_dir("motion").join("asset.glb");
    let output =
        write_animated_glb_to_file(&input(parts, &common::make_test_skeleton()), clip, &path)
            .unwrap();
    assert!(output.validation.valid);
    assert_eq!(std::fs::read(&path).unwrap(), output.bytes);
    let doc = Gltf::open(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    doc
}

#[test]
fn cyclic_morphs_keep_vertex_order_bind_independently_and_share_a_smooth_clock() {
    let mut clip = clip();
    clip.parts.insert("b".into(), clip.parts["a"].clone());
    let parts =
        ["a", "b", "still"].map(|id| common::make_watertight_cube_submesh(id, "shared", false));
    let doc = export(&parts, &clip);
    assert_eq!(doc.meshes().count(), 3);
    let root = doc.default_scene().unwrap().nodes().next().unwrap();
    let moving: Vec<_> = root.children().filter(|n| n.mesh().is_some()).collect();
    assert_eq!(moving.len(), 2);
    assert_eq!(doc.animations().count(), 1);
    let animation = doc.animations().next().unwrap();
    assert_eq!(animation.name(), Some("Spring"));
    assert_eq!(animation.channels().count(), 2);
    assert_eq!(animation.samplers().count(), 1);
    for (channel, node) in animation.channels().zip(moving) {
        assert_eq!(channel.target().property(), Property::MorphTargetWeights);
        assert_eq!(channel.target().node().index(), node.index());
        let mesh = node.mesh().unwrap();
        assert_eq!(mesh.weights().unwrap(), [0.; 3]);
        let primitive = mesh.primitives().next().unwrap();
        assert_eq!(
            values(&doc, primitive.get(&gltf::Semantic::Positions).unwrap()),
            parts[0].positions
        );
        assert_eq!(primitive.morph_targets().count(), 3);
        let initial = primitive.morph_targets().next().unwrap();
        assert_eq!(values(&doc, initial.positions().unwrap())[6], 0.125);
        let pose = primitive.morph_targets().nth(1).unwrap();
        let positions = pose.positions().unwrap();
        assert_eq!(positions.max().unwrap(), serde_json::json!([0.25, 0., 0.]));
        assert_eq!(values(&doc, positions), clip.parts["a"].positions[1]);
        assert_eq!(
            values(&doc, pose.normals().unwrap()),
            clip.parts["a"].normals[1]
        );
    }
    let sampler = animation.samplers().next().unwrap();
    assert_eq!(sampler.interpolation(), Interpolation::CubicSpline);
    assert!(sampler.input().view().unwrap().target().is_none());
    assert!(sampler.output().view().unwrap().target().is_none());
    assert_eq!(sampler.input().min().unwrap(), serde_json::json!([0.]));
    assert_eq!(sampler.input().max().unwrap(), serde_json::json!([0.75]));
    assert_eq!(values(&doc, sampler.input()), clip.times);
    let weights = values(&doc, sampler.output());
    assert_eq!(weights.len(), 36);
    assert_eq!(&weights[..9], &[0., 2., -2., 1., 0., 0., 0., 2., -2.]);
    assert_eq!(&weights[27..], &weights[..9]);
    assert_eq!(&weights[12..15], &[0., 1., 0.]);
    assert_eq!(&weights[21..24], &[0., 0., 1.]);

    let static_output = write_canonical_glb(&input(&parts, &common::make_test_skeleton())).unwrap();
    let original = Gltf::from_slice(&static_output.bytes).unwrap();
    assert_eq!(original.animations().count(), 0);
    assert_eq!(original.meshes().count(), 1);
}

#[test]
fn rigid_motion_retains_the_frozen_pose_and_uses_short_arc_quaternions() {
    let parts = [common::make_watertight_cube_submesh("a", "m", false)];
    let mut clip = clip();
    clip.looped = false;
    clip.times = vec![0., 0.5, 2.];
    let mut transforms = vec![TransformTrs::default(); 3];
    transforms[0].position = [2., 0., 0.];
    transforms[0].scale = [2.; 3];
    transforms[0].rotation = [0., 0., 0.6, 0.8];
    transforms[1].position = [3., 0., 0.];
    transforms[1].rotation = [0., -3., 0., -4.];
    transforms[2].position = [8., 0., 0.];
    clip.parts.insert(
        "a".into(),
        PartMotion {
            rest_position: [7., -1., 3.],
            transforms,
            ..Default::default()
        },
    );
    let doc = export(&parts, &clip);
    let animation = doc.animations().next().unwrap();
    assert_eq!(animation.channels().count(), 3);
    for channel in animation.channels() {
        let node = channel.target().node();
        assert_eq!(
            node.transform().decomposed(),
            ([7., -1., 3.], [0., 0., 0., 1.], [1.; 3])
        );
        assert!(node.mesh().unwrap().weights().is_none());
        let sampler = channel.sampler();
        let data = values(&doc, sampler.output());
        match channel.target().property() {
            Property::Rotation => {
                assert_eq!(sampler.interpolation(), Interpolation::Linear);
                assert_eq!(&data[..4], &[0., 0., 0.6, 0.8]);
                assert_eq!(&data[4..8], &[0., 0.6, 0., 0.8]);
            }
            Property::Translation => {
                assert_eq!(sampler.interpolation(), Interpolation::CubicSpline);
                assert_eq!(&data[3..6], &[2., 0., 0.]);
                assert_eq!(&data[9..18], &[3., 0., 0., 3., 0., 0., 3., 0., 0.]);
                assert_eq!(data[21], 8.);
            }
            Property::Scale => {
                assert_eq!(sampler.interpolation(), Interpolation::CubicSpline);
                assert_eq!(&data[3..6], &[2.; 3]);
            }
            other => panic!("unexpected property {other:?}"),
        }
    }
}

#[test]
fn a_non_looping_morph_keeps_the_final_pose_and_can_share_a_node_with_trs() {
    let parts = [common::make_watertight_cube_submesh("a", "m", false)];
    let mut clip = clip();
    clip.looped = false;
    let part = clip.parts.get_mut("a").unwrap();
    part.positions[3][0] = 1.;
    part.normals.clear();
    part.transforms = vec![TransformTrs::default(); 4];
    part.transforms[2].position[0] = 0.25;
    let doc = export(&parts, &clip);
    let animation = doc.animations().next().unwrap();
    assert_eq!(animation.channels().count(), 4);
    let morph = animation
        .channels()
        .find(|c| c.target().property() == Property::MorphTargetWeights)
        .unwrap();
    let node = morph.target().node();
    assert!(animation
        .channels()
        .all(|c| c.target().node().index() == node.index()));
    let mesh = node.mesh().unwrap();
    assert_eq!(mesh.weights().unwrap(), [0.; 4]);
    let final_pose = mesh
        .primitives()
        .next()
        .unwrap()
        .morph_targets()
        .nth(3)
        .unwrap();
    assert!(final_pose.normals().is_none());
    assert_eq!(values(&doc, final_pose.positions().unwrap())[0], 1.);
    assert_eq!(
        &values(&doc, morph.sampler().output())[40..44],
        &[0., 0., 0., 1.]
    );
}

#[test]
fn invalid_motion_cannot_replace_a_valid_file() {
    let parts = [common::make_watertight_cube_submesh("a", "m", false)];
    let skeleton = common::make_test_skeleton();
    let path = common::fresh_temp_dir("invalid_motion").join("asset.glb");
    std::fs::write(&path, b"prior asset").unwrap();
    let reject = |change: fn(&mut MotionClip)| {
        let mut motion = clip();
        change(&mut motion);
        assert!(write_animated_glb_to_file(&input(&parts, &skeleton), &motion, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"prior asset");
    };
    reject(|c| c.times[2] = c.times[1]);
    reject(|c| c.times[0] = -1.);
    reject(|c| c.times[1] = f32::NAN);
    reject(|c| c.parts.clear());
    reject(|c| {
        c.parts.insert("missing".into(), c.parts["a"].clone());
    });
    reject(|c| {
        c.parts.get_mut("a").unwrap().positions.pop();
    });
    reject(|c| c.parts.get_mut("a").unwrap().normals[1].clear());
    reject(|c| c.parts.get_mut("a").unwrap().positions[1][0] = f32::INFINITY);
    reject(|c| c.parts.get_mut("a").unwrap().positions[3][0] = 1.);
    reject(|c| {
        let part = c.parts.get_mut("a").unwrap();
        part.transforms = vec![TransformTrs::default(); 4];
        part.rest_position[0] = f32::NAN;
    });
    reject(|c| {
        c.parts.get_mut("a").unwrap().transforms = vec![
            TransformTrs {
                rotation: [0.; 4],
                ..Default::default()
            };
            4
        ]
    });
    std::fs::remove_file(path).unwrap();
}
