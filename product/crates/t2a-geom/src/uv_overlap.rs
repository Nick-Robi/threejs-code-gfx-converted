use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct OverlapStats {
    pub overlap_pairs: usize,
    pub overlapping_tri_count: usize,
    pub mean_u: f32,
    pub mean_v: f32,
    pub span_u: f32,
    pub span_v: f32,
}

fn tri_signed_area_2d(tri: [f32; 6]) -> f32 {
    0.5 * ((tri[2] - tri[0]) * (tri[5] - tri[1]) - (tri[3] - tri[1]) * (tri[4] - tri[0]))
}

fn orient_ccw(tri: [f32; 6]) -> Option<([f32; 2], [f32; 2], [f32; 2])> {
    let area = tri_signed_area_2d(tri);
    if area.abs() <= 1.0e-12 {
        return None;
    }
    let p0 = [tri[0], tri[1]];
    let p1 = [tri[2], tri[3]];
    let p2 = [tri[4], tri[5]];
    if area > 0.0 {
        Some((p0, p1, p2))
    } else {
        Some((p0, p2, p1))
    }
}

fn separated_by_edge_axis(
    a: &[[f32; 2]; 3],
    b: &[[f32; 2]; 3],
    eps_edge: f32,
) -> bool {
    for i in 0..3 {
        let p0 = a[i];
        let p1 = a[(i + 1) % 3];
        let ex = p1[0] - p0[0];
        let ey = p1[1] - p0[1];
        let elen = (ex * ex + ey * ey).sqrt();
        if elen <= 1.0e-12 {
            return true;
        }
        let inv_len = 1.0 / elen;
        let mut max_inward = f32::NEG_INFINITY;
        for q in b {
            let perp = (ex * (q[1] - p0[1]) - ey * (q[0] - p0[0])) * inv_len;
            if perp > max_inward {
                max_inward = perp;
            }
        }
        if max_inward <= eps_edge {
            return true;
        }
    }
    false
}

pub fn triangles_overlap_2d_strict(a: [f32; 6], b: [f32; 6], eps_edge: f32) -> bool {
    let Some((a0, a1, a2)) = orient_ccw(a) else {
        return false;
    };
    let Some((b0, b1, b2)) = orient_ccw(b) else {
        return false;
    };
    let va = [a0, a1, a2];
    let vb = [b0, b1, b2];
    !separated_by_edge_axis(&va, &vb, eps_edge) && !separated_by_edge_axis(&vb, &va, eps_edge)
}

pub fn find_2d_overlap_stats(tri_uvs: &[[f32; 6]]) -> Option<(OverlapStats, Vec<bool>)> {
    if tri_uvs.len() < 2 {
        return None;
    }

    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let mut aabbs: Vec<[f32; 4]> = Vec::with_capacity(tri_uvs.len());

    for t in tri_uvs {
        let t_min_u = t[0].min(t[2]).min(t[4]);
        let t_max_u = t[0].max(t[2]).max(t[4]);
        let t_min_v = t[1].min(t[3]).min(t[5]);
        let t_max_v = t[1].max(t[3]).max(t[5]);
        min_u = min_u.min(t_min_u);
        max_u = max_u.max(t_max_u);
        min_v = min_v.min(t_min_v);
        max_v = max_v.max(t_max_v);
        aabbs.push([t_min_u, t_max_u, t_min_v, t_max_v]);
    }

    let span_u = (max_u - min_u).max(1.0e-5);
    let span_v = (max_v - min_v).max(1.0e-5);
    let chart_extent = span_u.max(span_v);
    // WHY(invariant): `eps_edge` scales with `chart_extent` so shared 2D edges never false-positive in `triangles_overlap_2d_strict`.
    let eps_edge = (chart_extent * 1.0e-5).max(1.0e-7);

    let grid_n = ((tri_uvs.len() as f64).sqrt().round() as usize).clamp(8, 96);
    let inv_cell_u = (grid_n as f32) / span_u;
    let inv_cell_v = (grid_n as f32) / span_v;

    let cell_box = |bb: [f32; 4]| -> [i32; 4] {
        let max_idx = (grid_n as i32) - 1;
        let cx0 = (((bb[0] - eps_edge - min_u) * inv_cell_u).floor() as i32).clamp(0, max_idx);
        let cx1 = (((bb[1] + eps_edge - min_u) * inv_cell_u).floor() as i32).clamp(0, max_idx);
        let cy0 = (((bb[2] - eps_edge - min_v) * inv_cell_v).floor() as i32).clamp(0, max_idx);
        let cy1 = (((bb[3] + eps_edge - min_v) * inv_cell_v).floor() as i32).clamp(0, max_idx);
        [cx0, cx1, cy0, cy1]
    };

    let mut cell_boxes: Vec<[i32; 4]> = Vec::with_capacity(tri_uvs.len());
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::with_capacity(tri_uvs.len() * 2);
    for (idx, &bb) in aabbs.iter().enumerate() {
        let cb = cell_box(bb);
        cell_boxes.push(cb);
        for cy in cb[2]..=cb[3] {
            for cx in cb[0]..=cb[1] {
                cells.entry((cx, cy)).or_default().push(idx);
            }
        }
    }

    let mut in_overlap = vec![false; tri_uvs.len()];
    let mut overlap_pairs = 0usize;

    for (&(cx, cy), list) in &cells {
        if list.len() < 2 {
            continue;
        }
        for i_pos in 0..list.len() {
            let i = list[i_pos];
            let ba = aabbs[i];
            let ca = cell_boxes[i];
            for &j in &list[i_pos + 1..] {
                let cb = cell_boxes[j];
                // WHY(invariant): Testing `cell_boxes` pairs only at their top-left shared cell prevents duplicate `triangles_overlap_2d_strict` calls.
                if ca[0].max(cb[0]) != cx || ca[2].max(cb[2]) != cy {
                    continue;
                }
                let bb = aabbs[j];
                if ba[1] - bb[0] <= eps_edge
                    || bb[1] - ba[0] <= eps_edge
                    || ba[3] - bb[2] <= eps_edge
                    || bb[3] - ba[2] <= eps_edge
                {
                    continue;
                }
                if triangles_overlap_2d_strict(tri_uvs[i], tri_uvs[j], eps_edge) {
                    in_overlap[i] = true;
                    in_overlap[j] = true;
                    overlap_pairs += 1;
                }
            }
        }
    }

    if overlap_pairs == 0 {
        return None;
    }

    let mut count = 0usize;
    let mut sum_u = 0.0f64;
    let mut sum_v = 0.0f64;
    let mut ov_min_u = f32::INFINITY;
    let mut ov_max_u = f32::NEG_INFINITY;
    let mut ov_min_v = f32::INFINITY;
    let mut ov_max_v = f32::NEG_INFINITY;

    for (idx, &hit) in in_overlap.iter().enumerate() {
        if hit {
            let t = tri_uvs[idx];
            let cu = (t[0] + t[2] + t[4]) / 3.0;
            let cv = (t[1] + t[3] + t[5]) / 3.0;
            sum_u += f64::from(cu);
            sum_v += f64::from(cv);
            ov_min_u = ov_min_u.min(cu);
            ov_max_u = ov_max_u.max(cu);
            ov_min_v = ov_min_v.min(cv);
            ov_max_v = ov_max_v.max(cv);
            count += 1;
        }
    }

    Some((
        OverlapStats {
            overlap_pairs,
            overlapping_tri_count: count,
            mean_u: (sum_u / count as f64) as f32,
            mean_v: (sum_v / count as f64) as f32,
            span_u: (ov_max_u - ov_min_u).max(1.0e-5),
            span_v: (ov_max_v - ov_min_v).max(1.0e-5),
        },
        in_overlap,
    ))
}
