use std::collections::BTreeMap;

use t2a_geom::{decode_f32_b64, decode_u32_b64};
use t2a_types::{ConversionOptions, Mat4, RawSceneExtract, RawScenePart, TextureResolution};

fn transform_world_point(m: &Mat4, p: [f32; 3]) -> [f64; 3] {
    let (x, y, z) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    let w = f64::from(m[3]) * x + f64::from(m[7]) * y + f64::from(m[11]) * z + f64::from(m[15]);
    let inv_w = if w.is_finite() && w.abs() > 1.0e-12 && (w - 1.0).abs() > 1.0e-6 {
        1.0 / w
    } else {
        1.0
    };
    [
        (f64::from(m[0]) * x + f64::from(m[4]) * y + f64::from(m[8]) * z + f64::from(m[12]))
            * inv_w,
        (f64::from(m[1]) * x + f64::from(m[5]) * y + f64::from(m[9]) * z + f64::from(m[13]))
            * inv_w,
        (f64::from(m[2]) * x + f64::from(m[6]) * y + f64::from(m[10]) * z + f64::from(m[14]))
            * inv_w,
    ]
}

fn part_world_surface_area(part: &RawScenePart) -> f64 {
    let Ok(positions) = decode_f32_b64(&part.positions_b64, "positions") else {
        return 0.0;
    };
    let Ok(indices) = decode_u32_b64(&part.indices_b64, "indices") else {
        return 0.0;
    };
    let vcount = positions.len() / 3;
    if vcount < 3 || indices.len() < 3 {
        return 0.0;
    }
    let world_pts: Vec<[f64; 3]> = positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&c| transform_world_point(&part.world_matrix, c))
        .collect();
    let mut area = 0.0f64;
    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= vcount || i1 >= vcount || i2 >= vcount || i0 == i1 || i1 == i2 || i2 == i0 {
            continue;
        }
        let p0 = world_pts[i0];
        let p1 = world_pts[i1];
        let p2 = world_pts[i2];
        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let cx = e1[1] * e2[2] - e1[2] * e2[1];
        let cy = e1[2] * e2[0] - e1[0] * e2[2];
        let cz = e1[0] * e2[1] - e1[1] * e2[0];
        let tri_area = 0.5 * (cx * cx + cy * cy + cz * cz).sqrt();
        if tri_area.is_finite() && tri_area > 0.0 {
            area += tri_area;
        }
    }
    area
}

pub fn compute_per_material_resolutions(
    raw: &RawSceneExtract,
    options: &ConversionOptions,
) -> BTreeMap<String, u32> {
    let mut area_by_mat: BTreeMap<String, f64> = BTreeMap::new();
    for mat in &raw.materials {
        area_by_mat.entry(mat.material_id.clone()).or_insert(0.0);
    }
    for part in &raw.parts {
        let area = part_world_surface_area(part);
        *area_by_mat.entry(part.material_id.clone()).or_insert(0.0) += area;
    }

    let base_res = options.resolution.pixels();
    if !options.adaptive_material_resolution || base_res <= 1024 {
        return area_by_mat.into_keys().map(|id| (id, base_res)).collect();
    }

    let max_area = area_by_mat.values().copied().fold(0.0f64, f64::max);
    if !max_area.is_finite() || max_area <= 1.0e-12 {
        return area_by_mat.into_keys().map(|id| (id, base_res)).collect();
    }

    // WHY(invariant): `adaptive_material_resolution` anchors budgets to max hero area because normalized scenes scale to ~1m.
    area_by_mat
        .into_iter()
        .map(|(id, mat_area)| {
            let area_frac = (mat_area / max_area).max(0.0);
            let res = if area_frac < 0.02 && base_res >= 4096 {
                512
            } else if area_frac >= 0.25 {
                base_res
            } else {
                let ratio = (area_frac.sqrt() as f32).clamp(0.125, 1.0);
                let target = (base_res as f32 * ratio).ceil().max(512.0) as u32;
                TextureResolution::clamp_from_u32(target)
                    .pixels()
                    .clamp(512, base_res)
            };
            (id, res)
        })
        .collect()
}
