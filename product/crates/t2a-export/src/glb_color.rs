use gltf_json::accessor::Type;
use gltf_json::mesh::Semantic;
use gltf_json::validation::Checked::Valid;
use gltf_json::{Accessor, Index, Mesh, Root};
use t2a_types::{PartMotion, T2aError, T2aResult};

use crate::glb_accessors::push_f32_accessor;

pub(super) struct ColorTargets {
    mesh: Index<Mesh>,
    accessors: Vec<Index<Accessor>>,
}

pub(super) fn append(
    root: &mut Root,
    bin: &mut Vec<u8>,
    mesh: Index<Mesh>,
    id: &str,
    part: &PartMotion,
    count: usize,
    vertex_count: usize,
) -> T2aResult<ColorTargets> {
    let base = &part.rest_colors;
    let valid = |v: &f32| (0.0..=1.0).contains(v);
    if base.len() != 3 * vertex_count || !base.iter().all(valid) {
        return Err(T2aError::Export(format!(
            "invalid rest colors in motion '{id}'"
        )));
    }
    let colors = push_f32_accessor(
        root,
        bin,
        &format!("{id}_COLOR_0"),
        base,
        Type::Vec3,
        vertex_count,
        None,
    )?;
    let primitive = &mut root.meshes[mesh.value()].primitives[0];
    if primitive
        .attributes
        .insert(Valid(Semantic::Colors(0)), colors)
        .is_some()
    {
        return Err(T2aError::Export(format!(
            "motion '{id}' conflicts with unbaked vertex colors"
        )));
    }
    let mut accessors = Vec::with_capacity(count);
    for (k, delta) in part.colors.iter().take(count).enumerate() {
        if delta.len() != base.len() || !base.iter().zip(delta).all(|(c, d)| valid(&(c + d))) {
            return Err(T2aError::Export(format!(
                "invalid animated colors in motion '{id}' frame {k}"
            )));
        }
        accessors.push(push_f32_accessor(
            root,
            bin,
            &format!("{id}_COLOR_0_{k}"),
            delta,
            Type::Vec3,
            vertex_count,
            None,
        )?);
    }
    Ok(ColorTargets { mesh, accessors })
}

pub(super) fn serialize(root: &Root, colors: Vec<ColorTargets>) -> T2aResult<Vec<u8>> {
    if colors.is_empty() {
        return gltf_json::serialize::to_vec(root)
            .map_err(|err| T2aError::Export(format!("glTF JSON serialization failed: {err}")));
    }
    // WHY(compat): gltf-json's MorphTarget omits glTF 2.0 COLOR_n, so `serialize` adds color targets to the JSON.
    let mut doc = serde_json::to_value(root)?;
    for group in colors {
        let targets = doc["meshes"][group.mesh.value()]["primitives"][0]["targets"]
            .as_array_mut()
            .filter(|items| items.len() == group.accessors.len())
            .ok_or_else(|| T2aError::Export("color morph target count mismatch".into()))?;
        for (target, accessor) in targets.iter_mut().zip(group.accessors) {
            target["COLOR_0"] = accessor.value().into();
        }
    }
    Ok(serde_json::to_vec(&doc)?)
}
