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

fn tinted() -> MotionClip {
    let mut motion = clip();
    let a = motion.parts.get_mut("a").unwrap();
    a.rest_colors = [0.25, 0.625, 1.0].repeat(24);
    a.colors = vec![vec![0.; 72]; 4];
    a.colors[1][0..3].copy_from_slice(&[0.75, 0.125, -0.25]);
    a.colors[2][71] = -1.;
    motion
}

#[test]
fn color_deltas_survive_binary_export_on_deforming_and_rigid_parts() {
    let mut motion = tinted();
    let rigid = PartMotion {
        rest_colors: vec![0.75; 72],
        colors: vec![vec![-0.5; 72]; 4],
        transforms: vec![TransformTrs::default(); 4],
        ..Default::default()
    };
    motion.parts.insert("b".into(), rigid);
    let parts = ["a", "b", "c"].map(|id| common::make_watertight_cube_submesh(id, "shared", false));
    let path = common::fresh_temp_dir("motion_colors").join("asset.glb");
    let output = write_animated_glb_to_file(
        &input(&parts, &common::make_test_skeleton()),
        &motion,
        &path,
    )
    .unwrap();
    assert!(output.validation.valid);
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes, output.bytes);
    let doc = Gltf::from_slice(&bytes).unwrap();
    let glb = gltf::binary::Glb::from_slice(&bytes).unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&glb.json).unwrap();
    let data = |reference: &serde_json::Value| {
        let index = reference.as_u64().expect("missing morph attribute") as usize;
        let a = doc.accessors().nth(index).unwrap();
        assert_eq!(a.dimensions(), gltf::accessor::Dimensions::Vec3);
        assert_eq!(a.data_type(), gltf::accessor::DataType::F32);
        assert_eq!(a.count(), 24);
        values(&doc, a)
    };
    for (idx, id) in ["a", "b"].into_iter().enumerate() {
        let primitive = &raw["meshes"][idx]["primitives"][0];
        let part = &motion.parts[id];
        assert_eq!(data(&primitive["attributes"]["COLOR_0"]), part.rest_colors);
        let targets = primitive["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 3);
        for (k, target) in targets.iter().enumerate() {
            assert_eq!(data(&target["COLOR_0"]), part.colors[k]);
            if id == "a" {
                assert_eq!(data(&target["POSITION"]), part.positions[k]);
                assert_eq!(data(&target["NORMAL"]), part.normals[k]);
            } else {
                assert_eq!(target["POSITION"], targets[0]["POSITION"]);
                assert_eq!(data(&target["POSITION"]), vec![0.; 72]);
            }
        }
    }
    let still = &raw["meshes"][2]["primitives"][0];
    assert!(still["attributes"].get("COLOR_0").is_none());
    assert!(still.get("targets").is_none());
    let anim = doc.animations().next().unwrap();
    let samplers: Vec<_> = anim
        .channels()
        .filter(|ch| ch.target().property() == Property::MorphTargetWeights)
        .map(|ch| ch.sampler().index())
        .collect();
    assert_eq!(samplers, [0, 0]);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn invalid_color_data_never_replaces_a_valid_file() {
    let parts = [common::make_watertight_cube_submesh("a", "m", false)];
    let path = common::fresh_temp_dir("invalid_colors").join("asset.glb");
    std::fs::write(&path, b"prior asset").unwrap();
    let reject = |change: fn(&mut PartMotion)| {
        let mut motion = tinted();
        change(motion.parts.get_mut("a").unwrap());
        assert!(write_animated_glb_to_file(
            &input(&parts, &common::make_test_skeleton()),
            &motion,
            &path
        )
        .is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"prior asset");
    };
    reject(|p| p.colors.clear());
    reject(|p| p.rest_colors.clear());
    reject(|p| p.rest_colors.truncate(71));
    reject(|p| p.rest_colors[0] = f32::NAN);
    reject(|p| p.rest_colors[0] = 1.1);
    reject(|p| p.rest_colors[0] = -0.1);
    reject(|p| p.colors.truncate(3));
    reject(|p| p.colors[1].truncate(71));
    reject(|p| p.colors[1][0] = f32::INFINITY);
    reject(|p| p.colors[1][0] = f32::NAN);
    reject(|p| p.colors[1][0] = 0.9);
    reject(|p| p.colors[1][0] = -0.5);
    reject(|p| p.colors[3][0] = 0.1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn surface_option_round_trips_in_recipes_and_replay_scripts() {
    use t2a_export::{
        build_headless_recipe, render_reproduce_ps1, render_reproduce_sh, RecipeBuildInput,
    };
    use t2a_types::{ConversionOptions, RendererMode, SourceInputKind};
    let mut hashes = Vec::new();
    for enabled in [false, true] {
        let recipe = build_headless_recipe(&RecipeBuildInput {
            source_code: "export default function create() {}".into(),
            entry_file: "scene.js".into(),
            source_kind: SourceInputKind::WebgpuTslJs,
            renderer_mode: RendererMode::WebgpuTsl,
            options: ConversionOptions {
                surface_motion: enabled,
                ..Default::default()
            },
            created_at_iso: None,
        })
        .unwrap();
        for command in [
            recipe.cli_command.clone(),
            render_reproduce_ps1(&recipe),
            render_reproduce_sh(&recipe),
        ] {
            assert_eq!(command.contains("--surface-motion"), enabled);
        }
        hashes.push(recipe.recipe_hash);
    }
    assert_ne!(hashes[0], hashes[1]);
}
