use std::path::Path;
use t2a_geom::ConditionedGeometryOutput;
use t2a_types::{MotionClip, MotionSample, PartMotion, T2aError, T2aResult};

use super::{record_channel, remap};
use crate::pipeline_bake::{persist_material_textures, StreamingBakeOutput};

pub(super) fn record(
    part: &mut PartMotion,
    sample: &MotionSample,
    index: usize,
    count: usize,
    map: &[u32],
    remaining: &mut usize,
) -> T2aResult<()> {
    if let Some(rest) = sample.rest_colors_b64.as_deref() {
        if index != 0 || sample.colors_b64.is_none() {
            return Err(T2aError::Geometry("unexpected surface reference".into()));
        }
        *remaining = remaining
            .checked_sub(map.len().saturating_mul(12))
            .ok_or_else(|| T2aError::Geometry("surface reference exceeds motion budget".into()))?;
        part.rest_colors = remap(rest, count, map, 1.)?;
        part.surface_depth_write = sample.surface_depth_write;
    }
    if sample.colors_b64.is_some() && (part.rest_colors.is_empty() || part.colors.len() != index) {
        return Err(T2aError::Geometry("missing motion surface samples".into()));
    }
    record_channel(
        &mut part.colors,
        sample.colors_b64.as_deref(),
        index,
        count,
        map,
        1.,
        remaining,
    )
}

pub(super) fn prune_static(clip: &mut MotionClip) -> T2aResult<()> {
    for part in clip.parts.values_mut() {
        if !part.colors.is_empty() && part.colors.len() != clip.times.len() {
            return Err(T2aError::Geometry("incomplete animated surface".into()));
        }
        if part.colors.iter().all(|v| v == &part.rest_colors) {
            part.colors.clear();
            part.rest_colors.clear();
        }
    }
    clip.parts.retain(|_, p| {
        !p.transforms.is_empty()
            || !p.positions.is_empty()
            || !p.normals.is_empty()
            || !p.colors.is_empty()
    });
    Ok(())
}

pub(in crate::pipeline) async fn finish(
    geometry: ConditionedGeometryOutput,
    mut bake: StreamingBakeOutput,
    mut clip: Option<MotionClip>,
    output: &Path,
) -> T2aResult<(
    ConditionedGeometryOutput,
    StreamingBakeOutput,
    Option<MotionClip>,
)> {
    if !clip
        .as_ref()
        .is_some_and(|c| c.parts.values().any(|p| !p.colors.is_empty()))
    {
        return Ok((geometry, bake, clip));
    }
    let output = output.to_owned();
    tokio::task::spawn_blocking(move || {
        if let Some(c) = &mut clip {
            t2a_export::surface_bake::factor_surfaces(
                c,
                &geometry.submeshes,
                &mut bake.encoded_materials,
            )?;
            for encoded in &bake.encoded_materials {
                let ir = &encoded.material_ir;
                let desc = bake
                    .material_bake
                    .materials
                    .iter_mut()
                    .find(|m| m.id == ir.id)
                    .ok_or_else(|| {
                        T2aError::Export(format!("missing surface material {}", ir.id))
                    })?;
                if desc.channels != ir.channels {
                    persist_material_textures(&output, encoded)?;
                    desc.channels.clone_from(&ir.channels);
                }
                desc.alpha_mode = ir.alpha_mode;
                desc.alpha_cutoff = ir.alpha_cutoff;
            }
        }
        Ok((geometry, bake, clip))
    })
    .await
    .map_err(|e| T2aError::Export(format!("motion surface processing failed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use t2a_geom::encode_f32_b64;
    #[test]
    fn surface_samples_require_complete_reference_and_consistent_budget() {
        let data = encode_f32_b64(&[0.2, 0.3, 0.4]);
        let mut sample = MotionSample {
            colors_b64: Some(data.clone()),
            ..Default::default()
        };
        let mut part = PartMotion::default();
        assert!(record(&mut part, &sample, 0, 1, &[0], &mut 128).is_err());
        sample.rest_colors_b64 = Some(data);
        assert!(record(&mut part, &sample, 0, 1, &[0, 0], &mut 23).is_err());
        let mut remaining = 48;
        record(&mut part, &sample, 0, 1, &[0, 0], &mut remaining).unwrap();
        assert_eq!(remaining, 0);
        assert_eq!(part.rest_colors, [0.2, 0.3, 0.4, 0.2, 0.3, 0.4]);
        let mut clip = MotionClip {
            times: vec![0., 1.],
            ..Default::default()
        };
        clip.parts.insert("surface".into(), part);
        assert!(prune_static(&mut clip).is_err());
        let p = clip.parts.get_mut("surface").unwrap();
        p.colors.push(p.rest_colors.clone());
        prune_static(&mut clip).unwrap();
        assert!(clip.parts.is_empty());
    }
}
