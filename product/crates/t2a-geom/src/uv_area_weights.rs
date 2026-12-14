use glam::Vec3 as GVec3;

use crate::conditioner::ConditionedPart;
use crate::mesh_math::{triangle_area_and_normal, MIN_TRIANGLE_AREA};
use crate::uv_charts::ProjectedChart;

pub fn compute_part_surface_area(part: &ConditionedPart) -> f64 {
    let mut area = 0.0f64;
    for tri in part.indices.as_chunks::<3>().0 {
        let i0 = tri[0] as usize * 3;
        let i1 = tri[1] as usize * 3;
        let i2 = tri[2] as usize * 3;
        let (a, _) = triangle_area_and_normal(
            GVec3::from_slice(&part.positions[i0..i0 + 3]),
            GVec3::from_slice(&part.positions[i1..i1 + 3]),
            GVec3::from_slice(&part.positions[i2..i2 + 3]),
        );
        area += f64::from(a.max(MIN_TRIANGLE_AREA));
    }
    area
}

pub fn compute_material_chart_weights(
    parts: &[ConditionedPart],
    part_indices: &[usize],
    charts: &[&ProjectedChart],
) -> Vec<f32> {
    if charts.is_empty() {
        return Vec::new();
    }
    if part_indices.len() < 8 {
        return vec![1.0; charts.len()];
    }

    let mut part_area_map = vec![0.0f64; parts.len()];
    let mut max_part_area = 0.0f64;
    let mut total_mat_area = 0.0f64;
    for &pi in part_indices {
        let a = compute_part_surface_area(&parts[pi]);
        part_area_map[pi] = a;
        max_part_area = max_part_area.max(a);
        total_mat_area += a;
    }
    if max_part_area <= 1.0e-12 || total_mat_area <= 1.0e-12 {
        return vec![1.0; charts.len()];
    }

    let hero_thresh = max_part_area * 0.25;
    let small_thresh = max_part_area * 0.05;
    let mut small_part_count = 0usize;
    let mut hero_area = 0.0f64;
    for &pi in part_indices {
        let a = part_area_map[pi];
        if a < small_thresh {
            small_part_count += 1;
        }
        if a >= hero_thresh {
            hero_area += a;
        }
    }
    // WHY(invariant): `compute_material_chart_weights` only down-weights tiny repeated parts when >=8 small parts risk starving hero UVs.
    if small_part_count < 8 || hero_area <= 1.0e-12 {
        return vec![1.0; charts.len()];
    }

    let mut weights = Vec::with_capacity(charts.len());
    let mut is_hero = Vec::with_capacity(charts.len());
    let mut hero_metric_area = 0.0f64;
    let mut small_metric_area = 0.0f64;

    for &ch in charts {
        let pa = part_area_map[ch.part_idx];
        let hero = pa >= hero_thresh;
        let w = if hero {
            1.0f32
        } else if pa < small_thresh {
            ((pa / small_thresh).powf(0.28) as f32).clamp(0.32, 0.95)
        } else {
            ((pa / hero_thresh).powf(0.15) as f32).clamp(0.75, 1.0)
        };
        let ma = f64::from(ch.metric_w.max(1.0e-5))
            * f64::from(ch.metric_h.max(1.0e-5))
            * f64::from(w)
            * f64::from(w);
        if hero {
            hero_metric_area += ma;
        } else {
            small_metric_area += ma;
        }
        is_hero.push(hero);
        weights.push(w);
    }

    let hero_floor = (hero_area / total_mat_area).clamp(0.45, 0.72);
    let total_weighted = hero_metric_area + small_metric_area;
    if total_weighted > 1.0e-12
        && small_metric_area > 1.0e-12
        && (hero_metric_area / total_weighted) < hero_floor
    {
        let target_ratio = (hero_metric_area * (1.0 - hero_floor)) / (small_metric_area * hero_floor);
        let scale_k = (target_ratio.sqrt() as f32).clamp(0.25, 1.0);
        for (i, &hero) in is_hero.iter().enumerate() {
            if !hero {
                weights[i] = (weights[i] * scale_k).max(0.20);
            }
        }
    }

    weights
}
