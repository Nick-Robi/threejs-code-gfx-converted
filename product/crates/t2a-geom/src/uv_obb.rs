use glam::Vec3 as GVec3;

fn cross2d(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn convex_hull_2d(pts: &mut Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    pts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    pts.dedup_by(|a, b| (a.0 - b.0).abs() <= 1.0e-9 && (a.1 - b.1).abs() <= 1.0e-9);
    if pts.len() <= 2 {
        return pts.clone();
    }
    let mut lower: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for &p in pts.iter() {
        while lower.len() >= 2 && cross2d(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross2d(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn obb_area_for_axis(hull: &[(f64, f64)], cos_a: f64, sin_a: f64) -> f64 {
    let (mut min_u, mut max_u) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min_v, mut max_v) = (f64::INFINITY, f64::NEG_INFINITY);
    for &(x, y) in hull {
        let u = x * cos_a + y * sin_a;
        let v = -x * sin_a + y * cos_a;
        min_u = min_u.min(u);
        max_u = max_u.max(u);
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }
    (max_u - min_u) * (max_v - min_v)
}

pub fn align_chart_basis_min_obb(
    positions: &[f32],
    indices: &[u32],
    tris: &[u32],
    u0: GVec3,
    v0: GVec3,
) -> (GVec3, GVec3) {
    let mut unique_verts = Vec::with_capacity(tris.len() * 3);
    for &f in tris {
        let base = f as usize * 3;
        unique_verts.extend_from_slice(&indices[base..base + 3]);
    }
    unique_verts.sort_unstable();
    unique_verts.dedup();
    if unique_verts.len() <= 2 {
        return (u0, v0);
    }
    let mut pts: Vec<(f64, f64)> = unique_verts
        .iter()
        .map(|&v| {
            let p = GVec3::from_slice(&positions[v as usize * 3..v as usize * 3 + 3]);
            (f64::from(p.dot(u0)), f64::from(p.dot(v0)))
        })
        .collect();
    let hull = convex_hull_2d(&mut pts);
    if hull.len() < 3 {
        return (u0, v0);
    }
    let mut best_area = obb_area_for_axis(&hull, 1.0, 0.0);
    let (mut best_c, mut best_s) = (1.0f64, 0.0f64);
    let step = (hull.len() / 64).max(1);
    let mut i = 0;
    while i < hull.len() {
        let a = hull[i];
        let b = hull[(i + 1) % hull.len()];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len > 1.0e-9 {
            let (c, s) = (dx / len, dy / len);
            let area = obb_area_for_axis(&hull, c, s);
            if area < best_area * (1.0 - 1.0e-4) {
                best_area = area;
                best_c = c;
                best_s = s;
            }
        }
        i += step;
    }
    let (c, s) = (best_c as f32, best_s as f32);
    let u = (u0 * c + v0 * s).normalize_or_zero();
    let v = (-u0 * s + v0 * c).normalize_or_zero();
    if u.length_squared() > 0.5 && v.length_squared() > 0.5 { (u, v) } else { (u0, v0) }
}
