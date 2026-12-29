use std::collections::{BTreeMap, BTreeSet};

use t2a_geom::{decode_f32_b64, ConditionedGeometryOutput};
use t2a_sandbox::SandboxSession;
use t2a_types::{
    JobStage, JobStatus, MotionClip, MotionInfo, MotionSample, PartMotion, PivotNormalization,
    RawSceneExtract, T2aError, T2aResult, TransformTrs,
};

use crate::pipeline_types::{ensure_not_cancelled, CancelToken, EventEmitter};

const MAX_MOTION_BYTES: usize = 384 * 1024 * 1024;

#[path = "pipeline_surface.rs"]
pub(super) mod surface;

fn detail_budget(adaptive: u32, requested: u32, alpha: t2a_types::MaterialAlphaMode) -> u32 {
    // WHY(invariant): `detail_budget` reserves more pixels for small alpha features that fill the frame during a turn or close-up.
    let floor = if alpha == t2a_types::MaterialAlphaMode::Opaque {
        1024
    } else {
        2048
    };
    adaptive.max(floor.min(requested / 2))
}

pub(super) struct Source {
    count: usize,
    origin: [f32; 3],
}

pub(super) struct PreparedScene {
    pub conditioned: ConditionedGeometryOutput,
    pub per_material_resolutions: BTreeMap<String, u32>,
    pub recording: Option<(MotionInfo, BTreeMap<String, Source>)>,
}

pub(super) async fn condition(
    raw: RawSceneExtract,
    options: t2a_types::ConversionOptions,
    info: Option<MotionInfo>,
) -> T2aResult<PreparedScene> {
    if info.is_some() && options.clay_mode == t2a_types::ClayTopologyMode::Manifold {
        return Err(T2aError::Geometry(
            "animation requires stable topology, use hard-surface clay or animation: false".into(),
        ));
    }
    tokio::task::spawn_blocking(move || {
        let recording = info.map(|info| (info, sources(&raw)));
        let mut budgets = crate::material_budget::compute_per_material_resolutions(&raw, &options);
        if recording.is_some() && options.adaptive_material_resolution {
            for mat in &raw.materials {
                if let Some(res) = budgets.get_mut(&mat.material_id) {
                    *res = detail_budget(*res, options.resolution.pixels(), mat.pbr.alpha_mode);
                }
            }
        }
        let conditioned =
            t2a_geom::condition_raw_scene_with_material_resolutions(&raw, &options, &budgets)?;
        Ok(PreparedScene {
            conditioned,
            per_material_resolutions: budgets,
            recording,
        })
    })
    .await
    .map_err(|err| T2aError::Geometry(format!("geometry conditioning panicked: {err}")))?
}

fn sources(raw: &RawSceneExtract) -> BTreeMap<String, Source> {
    raw.parts
        .iter()
        .map(|part| {
            let [x, y, z] = [
                part.world_matrix[12],
                part.world_matrix[13],
                part.world_matrix[14],
            ];
            (
                part.id.clone(),
                Source {
                    count: part.vertex_count as usize,
                    origin: [x, y, z],
                },
            )
        })
        .collect()
}

fn remap(encoded: &str, count: usize, indices: &[u32], scale: f32) -> T2aResult<Vec<f32>> {
    let raw = decode_f32_b64(encoded, "motion")?;
    if raw.len() != count * 3 || !raw.iter().all(|x| x.is_finite()) {
        return Err(T2aError::Geometry(
            "invalid motion attribute length or value".into(),
        ));
    }
    let mut values = Vec::with_capacity(indices.len() * 3);
    let triples = raw.as_chunks::<3>().0;
    for &idx in indices {
        let v = triples
            .get(idx as usize)
            .ok_or_else(|| T2aError::Geometry("invalid motion source vertex".into()))?;
        values.extend(v.iter().map(|x| x * scale));
    }
    Ok(values)
}

fn move_origin(trs: &mut TransformTrs, origin: [f32; 3], pivot: &PivotNormalization) {
    let [x, y, z, w] = trs.rotation;
    let q = [x, y, z];
    let v: [f32; 3] = std::array::from_fn(|i| origin[i] * trs.scale[i]);
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cross(q, v);
    let u = cross(q, t);
    for i in 0..3 {
        let rotated = v[i] + 2.0 * (w * t[i] + u[i]);
        trs.position[i] =
            (trs.position[i] + rotated) * pivot.unit_scale + pivot.translation_offset[i];
    }
}

fn record_channel(
    channel: &mut Vec<Vec<f32>>,
    encoded: Option<&str>,
    index: usize,
    count: usize,
    map: &[u32],
    scale: f32,
    remaining: &mut usize,
) -> T2aResult<()> {
    if let Some(data) = encoded {
        let bytes = (index + 1 - channel.len())
            .saturating_mul(map.len())
            .saturating_mul(12);
        *remaining = remaining
            .checked_sub(bytes)
            .ok_or_else(|| T2aError::Geometry("motion exceeds 384 MiB sample budget".into()))?;
        channel.resize_with(index, || vec![0.; map.len() * 3]);
        channel.push(remap(data, count, map, scale)?);
    }
    Ok(())
}

fn record_frame(
    clip: &mut MotionClip,
    index: usize,
    samples: Vec<MotionSample>,
    source: &BTreeMap<String, Source>,
    maps: &BTreeMap<&str, &[u32]>,
    scale: f32,
    remaining: &mut usize,
) -> T2aResult<()> {
    let mut seen = BTreeSet::new();
    for sample in samples {
        let id = sample.id.clone();
        if !seen.insert(id.clone()) {
            return Err(T2aError::Geometry(format!("duplicate motion sample {id}")));
        }
        let input = source
            .get(&id)
            .ok_or_else(|| T2aError::Geometry(format!("unknown motion part {id}")))?;
        let map = maps
            .get(id.as_str())
            .filter(|m| !m.is_empty())
            .ok_or_else(|| T2aError::Geometry(format!("missing motion vertex mapping {id}")))?;
        if sample.positions_b64.is_none()
            && sample.normals_b64.is_none()
            && sample.transform.is_none()
            && sample.colors_b64.is_none()
            && sample.rest_colors_b64.is_none()
        {
            continue;
        }
        let part = clip.parts.entry(id).or_default();
        surface::record(part, &sample, index, input.count, map, remaining)?;
        record_channel(
            &mut part.positions,
            sample.positions_b64.as_deref(),
            index,
            input.count,
            map,
            scale,
            remaining,
        )?;
        record_channel(
            &mut part.normals,
            sample.normals_b64.as_deref(),
            index,
            input.count,
            map,
            1.,
            remaining,
        )?;
        if let Some(trs) = sample.transform {
            part.transforms.resize(index, TransformTrs::default());
            part.transforms.push(trs);
        }
    }
    Ok(())
}

fn complete(part: &mut PartMotion, n: usize, width: usize, remaining: &mut usize) -> T2aResult<()> {
    for channel in [&mut part.positions, &mut part.normals] {
        if !channel.is_empty() {
            let bytes = (n - channel.len()).saturating_mul(width).saturating_mul(4);
            *remaining = remaining
                .checked_sub(bytes)
                .ok_or_else(|| T2aError::Geometry("motion exceeds 384 MiB sample budget".into()))?;
            channel.resize_with(n, || vec![0.; width]);
        }
    }
    if !part.transforms.is_empty() {
        part.transforms.resize(n, TransformTrs::default());
    }
    Ok(())
}

pub(super) async fn capture(
    session: &SandboxSession,
    info: MotionInfo,
    geometry: &mut ConditionedGeometryOutput,
    source: &BTreeMap<String, Source>,
    emitter: &EventEmitter,
    cancel: Option<&CancelToken>,
) -> T2aResult<Option<MotionClip>> {
    let n = info.times.len();
    if !(2..=121).contains(&n)
        || info.times[0] != 0.
        || info
            .times
            .windows(2)
            .any(|t| !t[1].is_finite() || t[0] >= t[1])
    {
        return Err(T2aError::Geometry("invalid animation sample times".into()));
    }
    let mut clip = MotionClip {
        name: info.name,
        times: info.times,
        looped: info.looped,
        parts: BTreeMap::new(),
    };
    let maps = geometry
        .submeshes
        .iter()
        .zip(&geometry.source_vertices)
        .map(|(s, m)| (s.id.as_str(), m.as_slice()))
        .collect();
    let mut remaining = MAX_MOTION_BYTES;
    for index in 0..n {
        ensure_not_cancelled(cancel, "motion sampling")?;
        let samples = session.motion_frame(index).await?;
        record_frame(
            &mut clip,
            index,
            samples,
            source,
            &maps,
            geometry.pivot_normalization.unit_scale,
            &mut remaining,
        )?;
    }
    surface::prune_static(&mut clip)?;
    if clip.parts.is_empty() {
        return Ok(None);
    }
    let pivot = &geometry.pivot_normalization;
    for sub in &mut geometry.submeshes {
        let Some(part) = clip.parts.get_mut(&sub.id) else {
            continue;
        };
        complete(part, n, sub.positions.len(), &mut remaining)?;
        if !part.transforms.is_empty() {
            let origin = source[&sub.id].origin;
            part.rest_position =
                std::array::from_fn(|i| origin[i] * pivot.unit_scale + pivot.translation_offset[i]);
            // WHY(invariant): `move_origin` needs the authored pivot for interpolation even after the parent transform is baked into the mesh.
            for pos in sub.positions.as_chunks_mut::<3>().0 {
                for i in 0..3 {
                    pos[i] -= part.rest_position[i];
                }
            }
            for key in &mut part.transforms {
                move_origin(key, origin, pivot);
            }
        }
    }
    emitter.emit(
        JobStage::AssemblingGlb,
        JobStatus::Running,
        69.0,
        format!(
            "Captured animation '{}' with {} keys on {} parts",
            clip.name,
            n,
            clip.parts.len()
        ),
    );
    Ok(Some(clip))
}

#[cfg(test)]
mod tests {
    use super::*;
    use t2a_types::{Box3Bounds, MaterialAlphaMode};

    #[test]
    fn detail_is_bounded_by_request_and_preserves_hero_budget() {
        assert_eq!(detail_budget(512, 512, MaterialAlphaMode::Mask), 512);
        assert_eq!(detail_budget(512, 4096, MaterialAlphaMode::Blend), 2048);
        assert_eq!(detail_budget(512, 4096, MaterialAlphaMode::Opaque), 1024);
        assert_eq!(detail_budget(4096, 4096, MaterialAlphaMode::Opaque), 4096);
    }

    #[test]
    fn source_indices_duplicate_seam_vertices_and_reject_bad_payloads() {
        let data = t2a_geom::encode_f32_b64(&[1., 2., 3., 4., 5., 6.]);
        assert_eq!(
            remap(&data, 2, &[1, 0, 1], 2.).unwrap(),
            [8., 10., 12., 2., 4., 6., 8., 10., 12.]
        );
        assert!(remap(&data, 2, &[2], 1.).is_err());
        assert!(remap(&data, 1, &[0], 1.).is_err());
        let invalid = t2a_geom::encode_f32_b64(&[1., f32::NAN, 3.]);
        assert!(remap(&invalid, 1, &[0], 1.).is_err());
    }

    #[test]
    fn sparse_samples_charge_padding_against_the_budget() {
        let data = t2a_geom::encode_f32_b64(&[1., 2., 3.]);
        let mut part = PartMotion::default();
        let mut budget = 24;
        record_channel(
            &mut part.positions,
            Some(&data),
            1,
            1,
            &[0],
            1.,
            &mut budget,
        )
        .unwrap();
        assert_eq!(part.positions[0], [0.; 3]);
        assert!(complete(&mut part, 3, 3, &mut budget).is_err());
        complete(&mut part, 3, 3, &mut 12).unwrap();
        assert_eq!(part.positions[2], [0.; 3]);
    }

    #[test]
    fn rotations_use_authored_origin_and_normalized_units() {
        let pivot = t2a_geom::compute_pivot_normalization(
            &Box3Bounds {
                min: [-1., -2., -3.],
                max: [3., 4., 5.],
            },
            2.,
            true,
        );
        let mut key = TransformTrs {
            position: [2., 1., -2.],
            rotation: [0., 0., 1., 0.],
            scale: [2., 1., 0.5],
        };
        move_origin(&mut key, [1., 3., 4.], &pivot);
        assert_eq!(key.position, [-2., 0., -2.]);
    }
}
