use std::collections::{BTreeMap, HashMap};

use glam::Vec3 as GVec3;
use rayon::prelude::*;
use t2a_types::{ConditionedSubmeshData, DualUvAtlasMetadata, SubmeshXrefSummary};

use crate::conditioner::ConditionedPart;
use crate::mesh_math::{compose_remap, remap_u16_attribute, remap_vec_attribute};
use crate::uv_area_weights::compute_material_chart_weights;
use crate::uv_charts::{cluster_part_charts, ChartClusterOptions, ChartProjection, ProjectedChart};
use crate::uv_pack::{pack_charts_skyline, PackOptions, PackRectInput, PackedChartRect};

#[derive(Debug, Clone, PartialEq)]
pub struct DualUvOptions {
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub padding_px: u32,
    pub block_align: u32,
    pub chart_angle_deg: f32,
    pub max_chart_deviation_deg: f32,
    pub max_chart_aspect: f32,
    pub allow_rotate: bool,
    pub per_material_resolutions: BTreeMap<String, u32>,
}

impl Default for DualUvOptions {
    fn default() -> Self {
        Self {
            atlas_width: 2048,
            atlas_height: 2048,
            padding_px: 4,
            block_align: 4,
            chart_angle_deg: 46.0,
            max_chart_deviation_deg: 45.0,
            max_chart_aspect: 8.0,
            allow_rotate: true,
            per_material_resolutions: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DualUvOutput {
    pub submeshes: Vec<ConditionedSubmeshData>,
    pub source_vertices: Vec<Vec<u32>>,
    pub xref_summaries: Vec<SubmeshXrefSummary>,
    pub metadata: DualUvAtlasMetadata,
    pub overlapping_chart_pairs: usize,
    pub packed_charts_by_material: BTreeMap<String, Vec<PackedChartRect>>,
}

fn map_raw_uv_to_rect(
    raw_u: f32,
    raw_v: f32,
    chart: &ProjectedChart,
    rect: PackedChartRect,
    inv_w: f32,
    inv_h: f32,
) -> (f32, f32, bool) {
    let du = rect.u_max - rect.u_min;
    let dv = rect.v_max - rect.v_min;
    let u_n = ((raw_u - chart.min_u) * inv_w).clamp(0.0, 1.0);
    let v_n = ((raw_v - chart.min_v) * inv_h).clamp(0.0, 1.0);
    let (u, v) = if rect.rotated {
        (rect.u_min + v_n * du, rect.v_min + (1.0 - u_n) * dv)
    } else {
        (rect.u_min + u_n * du, rect.v_min + v_n * dv)
    };
    let oob = !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v);
    (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), oob)
}

fn project_tri_raw_uvs(part: &ConditionedPart, chart: &ProjectedChart, f: u32) -> [(f32, f32); 3] {
    let base = f as usize * 3;
    let p0 = GVec3::from_slice(&part.positions[part.indices[base] as usize * 3..part.indices[base] as usize * 3 + 3]);
    let p1 = GVec3::from_slice(&part.positions[part.indices[base + 1] as usize * 3..part.indices[base + 1] as usize * 3 + 3]);
    let p2 = GVec3::from_slice(&part.positions[part.indices[base + 2] as usize * 3..part.indices[base + 2] as usize * 3 + 3]);
    match chart.projection {
        ChartProjection::Planar { u_axis, v_axis } => [
            (p0.dot(u_axis), p0.dot(v_axis)),
            (p1.dot(u_axis), p1.dot(v_axis)),
            (p2.dot(u_axis), p2.dot(v_axis)),
        ],
        ChartProjection::Cylindrical(cyl) => cyl.project_tri(p0, p1, p2),
    }
}

fn remap_part_with_charts(
    part: &ConditionedPart,
    charts: &[(&ProjectedChart, PackedChartRect)],
) -> (ConditionedSubmeshData, SubmeshXrefSummary, u32, Vec<u32>) {
    let orig_vcount = part.positions.len() / 3;
    let fcount = part.indices.len() / 3;
    let mut new_indices = vec![0u32; fcount * 3];
    let mut xref: Vec<u32> = Vec::with_capacity(orig_vcount);
    let mut bake_uvs: Vec<f32> = Vec::with_capacity(orig_vcount * 2);
    let mut first_key = vec![(u32::MAX, 0i32, 0i32); orig_vcount];
    let mut first_new_v = vec![u32::MAX; orig_vcount];
    let mut seam_map: HashMap<(u32, u32, i32, i32), u32> = HashMap::new();
    let mut oob_count = 0u32;

    for (local_cid, &(chart, rect)) in charts.iter().enumerate() {
        let cid_u32 = local_cid as u32;
        let inv_w = 1.0 / chart.metric_w.max(1.0e-6);
        let inv_h = 1.0 / chart.metric_h.max(1.0e-6);
        for &f in &chart.tris {
            let base = f as usize * 3;
            let raw_uvs = project_tri_raw_uvs(part, chart, f);
            for (c, (ru, rv)) in raw_uvs.into_iter().enumerate() {
                let old_v = part.indices[base + c];
                let old_vu = old_v as usize;
                let (u, v, oob) = map_raw_uv_to_rect(ru, rv, chart, rect, inv_w, inv_h);
                let uq = (u * 1.0e5).round() as i32;
                let vq = (v * 1.0e5).round() as i32;
                let ckey = (cid_u32, uq, vq);
                let new_v = if first_key[old_vu] == ckey {
                    first_new_v[old_vu]
                } else if first_key[old_vu].0 == u32::MAX {
                    let assigned = xref.len() as u32;
                    first_key[old_vu] = ckey;
                    first_new_v[old_vu] = assigned;
                    xref.push(old_v);
                    if oob {
                        oob_count += 1;
                    }
                    bake_uvs.push(u);
                    bake_uvs.push(v);
                    assigned
                } else {
                    *seam_map.entry((old_v, cid_u32, uq, vq)).or_insert_with(|| {
                        let assigned = xref.len() as u32;
                        xref.push(old_v);
                        if oob {
                            oob_count += 1;
                        }
                        bake_uvs.push(u);
                        bake_uvs.push(v);
                        assigned
                    })
                };
                new_indices[base + c] = new_v;
            }
        }
    }

    let remapped_vcount = xref.len() as u32;
    let summary = SubmeshXrefSummary {
        original_vertex_count: orig_vcount as u32,
        remapped_vertex_count: remapped_vcount,
        seam_split_count: remapped_vcount.saturating_sub(orig_vcount as u32),
    };

    let submesh = ConditionedSubmeshData {
        id: part.id.clone(),
        name: part.name.clone(),
        source_node_id: part.source_node_id.clone(),
        material_id: part.material_id.clone(),
        positions: remap_vec_attribute(&part.positions, 3, &xref),
        normals: remap_vec_attribute(&part.normals, 3, &xref),
        bake_uvs,
        source_uvs: part.source_uvs.as_deref().map(|u| remap_vec_attribute(u, 2, &xref)),
        tangents: None,
        colors: part.colors.as_deref().map(|c| remap_vec_attribute(c, 3, &xref)),
        indices: new_indices,
        bake_local_positions: part
            .bake_local_positions
            .as_deref()
            .map(|p| remap_vec_attribute(p, 3, &xref)),
        bake_local_normals: part
            .bake_local_normals
            .as_deref()
            .map(|n| remap_vec_attribute(n, 3, &xref)),
        orig_world_matrix: part.orig_world_matrix,
        skin_joints: part
            .skin_joints
            .as_deref()
            .map(|j| remap_u16_attribute(j, 4, &xref)),
        skin_weights: part
            .skin_weights
            .as_deref()
            .map(|w| remap_vec_attribute(w, 4, &xref)),
        skin_bone_node_ids: part.skin_bone_node_ids.clone(),
        skin_inverse_bind_matrices: part.skin_inverse_bind_matrices.clone(),
    };

    let source_vertices = if part.source_vertices.is_empty() {
        Vec::new()
    } else {
        compose_remap(&part.source_vertices, &xref)
    };
    (submesh, summary, oob_count, source_vertices)
}

pub fn unwrap_and_pack_dual_uv(parts: &[ConditionedPart], opts: &DualUvOptions) -> DualUvOutput {
    let cluster_opts = ChartClusterOptions {
        chart_angle_deg: opts.chart_angle_deg,
        max_chart_deviation_deg: opts.max_chart_deviation_deg,
        max_chart_aspect: opts.max_chart_aspect,
    };
    let charts_per_part: Vec<Vec<ProjectedChart>> = parts
        .par_iter()
        .enumerate()
        .map(|(idx, part)| cluster_part_charts(idx, part, cluster_opts))
        .collect();

    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, part) in parts.iter().enumerate() {
        groups.entry(part.material_id.clone()).or_default().push(idx);
    }

    let group_vec: Vec<(String, Vec<usize>)> = groups.into_iter().collect();
    let group_results: Vec<_> = group_vec
        .par_iter()
        .map(|(mat_id, part_indices)| {
            let mut chart_refs: Vec<&ProjectedChart> = Vec::new();
            for &pi in part_indices {
                for ch in &charts_per_part[pi] {
                    chart_refs.push(ch);
                }
            }
            let weights = compute_material_chart_weights(parts, part_indices, &chart_refs);
            let inputs: Vec<PackRectInput> = chart_refs
                .iter()
                .enumerate()
                .map(|(id, ch)| {
                    let w = weights.get(id).copied().unwrap_or(1.0);
                    PackRectInput {
                        id,
                        metric_w: ch.metric_w * w,
                        metric_h: ch.metric_h * w,
                    }
                })
                .collect();
            let (mat_w, mat_h, mat_pad) =
                if let Some(&mat_res) = opts.per_material_resolutions.get(mat_id) {
                    let r = mat_res.max(64);
                    (r, r, (r / 512).clamp(4, 16))
                } else {
                    (opts.atlas_width, opts.atlas_height, opts.padding_px)
                };
            let group_pack_opts = PackOptions {
                atlas_width: mat_w,
                atlas_height: mat_h,
                padding_px: mat_pad,
                block_align: opts.block_align,
                allow_rotate: opts.allow_rotate,
            };
            let packed = pack_charts_skyline(&inputs, &group_pack_opts);

            let mut by_part: HashMap<usize, Vec<(&ProjectedChart, PackedChartRect)>> =
                HashMap::new();
            for (cid, &ch) in chart_refs.iter().enumerate() {
                by_part.entry(ch.part_idx).or_default().push((ch, packed.rects[cid]));
            }
            let mut sub_out = Vec::with_capacity(part_indices.len());
            for &pi in part_indices {
                let assigned = by_part.remove(&pi).unwrap_or_default();
                sub_out.push((pi, remap_part_with_charts(&parts[pi], &assigned)));
            }
            (mat_id.clone(), packed, sub_out)
        })
        .collect();

    let mut submeshes: Vec<Option<ConditionedSubmeshData>> = vec![None; parts.len()];
    let mut summaries: Vec<Option<SubmeshXrefSummary>> = vec![None; parts.len()];
    let mut source_vertices: Vec<Option<Vec<u32>>> = vec![None; parts.len()];
    let mut packed_charts_by_material = BTreeMap::new();
    let (mut total_charts, mut total_oob, mut total_overlaps) = (0u32, 0u32, 0usize);
    let (mut sum_fill, mut sum_tpu, mut group_count) = (0.0f64, 0.0f64, 0.0f64);
    let mut has_grid_fallback = false;
    let mut effective_padding = opts.padding_px;

    for (mat_id, packed, sub_out) in group_results {
        total_charts += packed.rects.len() as u32;
        total_overlaps += packed.overlapping_pairs;
        sum_fill += f64::from(packed.fill_ratio);
        has_grid_fallback |= packed.scale_px_per_unit == 0.0;
        sum_tpu += f64::from(packed.scale_px_per_unit);
        effective_padding = effective_padding.min(packed.effective_padding_px);
        group_count += 1.0;
        packed_charts_by_material.insert(mat_id, packed.rects);
        for (pi, (sub, xref_sum, oob, sources)) in sub_out {
            source_vertices[pi] = Some(sources);
            total_oob += oob;
            submeshes[pi] = Some(sub);
            summaries[pi] = Some(xref_sum);
        }
    }

    let final_submeshes: Vec<ConditionedSubmeshData> = submeshes.into_iter().flatten().collect();
    let final_summaries: Vec<SubmeshXrefSummary> = summaries.into_iter().flatten().collect();
    let before_total: u32 = final_summaries.iter().map(|s| s.original_vertex_count).sum();
    let after_total: u32 = final_summaries.iter().map(|s| s.remapped_vertex_count).sum();
    let denom = group_count.max(1.0);

    DualUvOutput {
        submeshes: final_submeshes,
        source_vertices: source_vertices.into_iter().flatten().collect(),
        xref_summaries: final_summaries,
        metadata: DualUvAtlasMetadata {
            uv_attribute_name: "aBakeUv".to_string(),
            preserved_source_uv_name: "uv".to_string(),
            atlas_width: opts.atlas_width,
            atlas_height: opts.atlas_height,
            texels_per_unit: if has_grid_fallback { 0.0 } else { (sum_tpu / denom).max(1.0e-3) as f32 },
            padding_px: effective_padding,
            chart_count: total_charts.max(1),
            fill_ratio: (sum_fill / denom).clamp(0.0, 1.0) as f32,
            has_xref_remap: true,
            xref_vertex_count_before: before_total,
            xref_vertex_count_after: after_total,
            out_of_bounds_uv_count: total_oob,
        },
        overlapping_chart_pairs: total_overlaps,
        packed_charts_by_material,
    }
}
