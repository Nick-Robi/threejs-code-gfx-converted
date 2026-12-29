use std::collections::HashMap;

use glam::Quat;
use gltf_json::accessor::Type;
use gltf_json::animation::{Animation, Channel, Interpolation, Property, Sampler, Target};
use gltf_json::mesh::MorphTarget;
use gltf_json::validation::Checked::Valid;
use gltf_json::{Accessor, Index, Mesh, Node, Root};
use serde_json::json;
use t2a_types::{MotionClip, PartMotion, T2aError, T2aResult, TransformTrs};

use super::glb_color::{self, ColorTargets};
use crate::glb_accessors::{compute_position_bounds, push_f32_accessor};

fn animation_data(
    root: &mut Root,
    bin: &mut Vec<u8>,
    name: &str,
    ty: Type,
    values: &[f32],
) -> T2aResult<Index<Accessor>> {
    let count = values.len() / ty.multiplicity();
    let index = push_f32_accessor(root, bin, name, values, ty, count, None)?;
    // WHY(spec): glTF animation data is neither a vertex array nor an index buffer.
    if let Some(view) = root.accessors[index.value()].buffer_view {
        root.buffer_views[view.value()].target = None;
    }
    Ok(index)
}

fn cubic(clip: &MotionClip, width: usize, value: impl Fn(usize, usize) -> f32) -> Vec<f32> {
    let times = &clip.times;
    let last = times.len() - 1;
    let mut data = Vec::with_capacity(times.len() * 3 * width);
    for k in 0..=last {
        let (prev, next, dt) = crate::surface_bake::bounds::tangent_span(times, clip.looped, k);
        let start = data.len();
        data.extend((0..width).map(|j| (value(next, j) - value(prev, j)) / dt));
        data.extend((0..width).map(|j| value(k, j)));
        data.extend_from_within(start..start + width);
    }
    data
}

fn rotations(id: &str, frames: &[TransformTrs]) -> T2aResult<Vec<[f32; 4]>> {
    let mut previous = Quat::IDENTITY;
    let mut data = Vec::with_capacity(frames.len());
    for frame in frames {
        let raw = Quat::from_array(frame.rotation);
        if !raw.length_squared().is_finite() || raw.length_squared() <= f32::MIN_POSITIVE {
            return Err(T2aError::Export(format!(
                "invalid rotation in motion '{id}'"
            )));
        }
        let mut current = raw.normalize();
        if current.dot(previous) < 0.0 {
            current = -current;
        }
        data.push(current.to_array());
        previous = current;
    }
    Ok(data)
}

fn add_sampler(
    animation: &mut Animation,
    input: Index<Accessor>,
    output: Index<Accessor>,
    interpolation: Interpolation,
) -> Index<Sampler> {
    let index = Index::new(animation.samplers.len() as u32);
    animation.samplers.push(Sampler {
        input,
        output,
        interpolation: Valid(interpolation),
        extensions: None,
        extras: None,
    });
    index
}

fn bind(animation: &mut Animation, sampler: Index<Sampler>, node: Index<Node>, path: Property) {
    animation.channels.push(Channel {
        sampler,
        target: Target {
            node,
            path: Valid(path),
            extensions: None,
            extras: None,
        },
        extensions: None,
        extras: None,
    });
}

fn targets(
    root: &mut Root,
    bin: &mut Vec<u8>,
    id: &str,
    part: &PartMotion,
    node: Index<Node>,
    count: usize,
    vertex_count: usize,
) -> T2aResult<Index<Mesh>> {
    let mesh = root.nodes[node.value()]
        .mesh
        .ok_or_else(|| T2aError::Export(format!("motion '{id}' requires a mesh node")))?;
    let mut targets = Vec::with_capacity(count);
    // WHY(compat): Three.js WebGL sizes morph textures from position deltas, so `targets` includes zero deltas for color-only motion.
    let stationary = if part.positions.is_empty() {
        Some(push_f32_accessor(
            root,
            bin,
            &format!("{id}_POSITION_ZERO"),
            &vec![0.; 3 * vertex_count],
            Type::Vec3,
            vertex_count,
            Some(([0.; 3], [0.; 3])),
        )?)
    } else {
        None
    };
    for k in 0..count {
        let mut attribute = |data: &[f32], name: &str, position: bool| {
            if data.len() != 3 * vertex_count {
                return Err(T2aError::Export(format!(
                    "invalid {name} vertex count in motion '{id}' frame {k}"
                )));
            }
            let bounds = position
                .then(|| compute_position_bounds(data))
                .transpose()?;
            push_f32_accessor(
                root,
                bin,
                &format!("{id}_{name}_{k}"),
                data,
                Type::Vec3,
                vertex_count,
                bounds,
            )
        };
        targets.push(MorphTarget {
            positions: part
                .positions
                .get(k)
                .map(|v| attribute(v, "POSITION", true))
                .transpose()?
                .or(stationary),
            normals: part
                .normals
                .get(k)
                .map(|v| attribute(v, "NORMAL", false))
                .transpose()?,
            tangents: None,
        });
    }
    let target_mesh = &mut root.meshes[mesh.value()];
    target_mesh.primitives[0].targets = Some(targets);
    target_mesh.weights = Some(vec![0.; count]);
    Ok(mesh)
}

fn validate_part(clip: &MotionClip, id: &str, part: &PartMotion) -> T2aResult<()> {
    let counts = [
        part.positions.len(),
        part.normals.len(),
        part.colors.len(),
        part.transforms.len(),
    ];
    if counts == [0; 4]
        || counts.iter().any(|&n| n != 0 && n != clip.times.len())
        || part.colors.is_empty() != part.rest_colors.is_empty()
    {
        return Err(T2aError::Export(format!(
            "invalid motion sample count for '{id}'"
        )));
    }
    if clip.looped {
        let closed = part
            .transforms
            .first()
            .zip(part.transforms.last())
            .is_none_or(|(a, b)| {
                a.position == b.position
                    && a.scale == b.scale
                    && (a.rotation == b.rotation || a.rotation == b.rotation.map(|x| -x))
            });
        if !closed
            || part.positions.first() != part.positions.last()
            || part.normals.first() != part.normals.last()
            || part.colors.first() != part.colors.last()
        {
            return Err(T2aError::Export(format!("unclosed motion loop for '{id}'")));
        }
    }
    Ok(())
}

pub(super) fn append(
    root: &mut Root,
    bin: &mut Vec<u8>,
    clip: &MotionClip,
    nodes: &HashMap<&str, (Index<Node>, usize)>,
) -> T2aResult<Vec<ColorTargets>> {
    let times = &clip.times;
    if times.len() < 2 + usize::from(clip.looped)
        || times[0] < 0.
        || times.windows(2).any(|pair| pair[0] >= pair[1])
        || clip.parts.is_empty()
    {
        return Err(T2aError::Export(
            "motion requires parts and strictly increasing nonnegative key times".into(),
        ));
    }
    let input = animation_data(root, bin, "MotionTime", Type::Scalar, times)?;
    root.accessors[input.value()].min = Some(json!([times[0]]));
    root.accessors[input.value()].max = Some(json!([times[times.len() - 1]]));
    let mut animation = Animation {
        name: Some(clip.name.clone()),
        samplers: vec![],
        channels: vec![],
        extensions: None,
        extras: None,
    };
    let mut weights = None;
    let mut colors = Vec::new();
    for (id, part) in &clip.parts {
        let &(node, vertex_count) = nodes
            .get(id.as_str())
            .ok_or_else(|| T2aError::Export(format!("unknown motion target '{id}'")))?;
        validate_part(clip, id, part)?;
        if !part.positions.is_empty() || !part.normals.is_empty() || !part.colors.is_empty() {
            let count = times.len() - usize::from(clip.looped);
            let mesh = targets(root, bin, id, part, node, count, vertex_count)?;
            if !part.colors.is_empty() {
                colors.push(glb_color::append(
                    root,
                    bin,
                    mesh,
                    id,
                    part,
                    count,
                    vertex_count,
                )?);
            }
            let sampler = match weights {
                Some(index) => index,
                None => {
                    let values = cubic(clip, count, |k, j| f32::from(k % count == j));
                    let output = animation_data(root, bin, "MotionWeights", Type::Scalar, &values)?;
                    let index =
                        add_sampler(&mut animation, input, output, Interpolation::CubicSpline);
                    weights = Some(index);
                    index
                }
            };
            bind(&mut animation, sampler, node, Property::MorphTargetWeights);
        }
        let frames = &part.transforms;
        if !frames.is_empty() {
            if !part.rest_position.iter().all(|v| v.is_finite()) {
                return Err(T2aError::Export(format!(
                    "invalid rest position for '{id}'"
                )));
            }
            let rotation = rotations(id, frames)?;
            root.nodes[node.value()].translation = Some(part.rest_position);
            for (path, ty, values, mode) in [
                (
                    Property::Translation,
                    Type::Vec3,
                    cubic(clip, 3, |k, j| frames[k].position[j]),
                    Interpolation::CubicSpline,
                ),
                (
                    Property::Rotation,
                    Type::Vec4,
                    rotation.into_flattened(),
                    Interpolation::Linear,
                ),
                (
                    Property::Scale,
                    Type::Vec3,
                    cubic(clip, 3, |k, j| frames[k].scale[j]),
                    Interpolation::CubicSpline,
                ),
            ] {
                let output = animation_data(root, bin, &format!("{id}_{path:?}"), ty, &values)?;
                let sampler = add_sampler(&mut animation, input, output, mode);
                bind(&mut animation, sampler, node, path);
            }
        }
    }
    root.animations.push(animation);
    Ok(colors)
}
