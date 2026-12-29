use std::collections::VecDeque;

use glam::Vec3 as GVec3;

use crate::mesh_math::{orthonormal_basis_from_normal, MIN_TRIANGLE_AREA};

#[derive(Debug, Clone, Copy)]
pub struct CylindricalParams {
    pub origin: GVec3,
    pub axis: GVec3,
    pub x_axis: GVec3,
    pub y_axis: GVec3,
    pub radius: f32,
}

impl CylindricalParams {
    pub fn project_point(&self, p: GVec3) -> (f32, f32) {
        let d = p - self.origin;
        let v = d.dot(self.axis);
        let x = d.dot(self.x_axis);
        let y = d.dot(self.y_axis);
        let angle = y.atan2(x);
        let u = (angle + std::f32::consts::PI) * self.radius;
        (u, v)
    }

    pub fn project_tri(&self, p0: GVec3, p1: GVec3, p2: GVec3) -> [(f32, f32); 3] {
        let mut pts = [
            self.project_point(p0),
            self.project_point(p1),
            self.project_point(p2),
        ];
        let circ = std::f32::consts::TAU * self.radius;
        let half = circ * 0.5;
        let u_min = pts[0].0.min(pts[1].0).min(pts[2].0);
        let u_max = pts[0].0.max(pts[1].0).max(pts[2].0);
        if u_max - u_min > half {
            for pt in &mut pts {
                if pt.0 < half {
                    pt.0 += circ;
                }
            }
        }
        pts
    }
}

fn smallest_eigenvector_sym3(cov: [f64; 6]) -> Option<GVec3> {
    let mut a = [
        [cov[0], cov[1], cov[2]],
        [cov[1], cov[3], cov[4]],
        [cov[2], cov[4], cov[5]],
    ];
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..12 {
        let mut p = 0usize;
        let mut q = 1usize;
        let mut max_off = a[0][1].abs();
        for &(i, j) in &[(0usize, 2usize), (1, 2)] {
            if a[i][j].abs() > max_off {
                max_off = a[i][j].abs();
                p = i;
                q = j;
            }
        }
        if max_off < 1.0e-12 {
            break;
        }
        let tau = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
        let t = if tau >= 0.0 {
            1.0 / (tau + (1.0 + tau * tau).sqrt())
        } else {
            -1.0 / (-tau + (1.0 + tau * tau).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        let app = a[p][p] - t * a[p][q];
        let aqq = a[q][q] + t * a[p][q];
        a[p][p] = app;
        a[q][q] = aqq;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
        for r in 0..3 {
            if r != p && r != q {
                let arp = a[r][p];
                let arq = a[r][q];
                a[r][p] = c * arp - s * arq;
                a[p][r] = a[r][p];
                a[r][q] = s * arp + c * arq;
                a[q][r] = a[r][q];
            }
            let vrp = v[r][p];
            let vrq = v[r][q];
            v[r][p] = c * vrp - s * vrq;
            v[r][q] = s * vrp + c * vrq;
        }
    }
    let mut min_col = 0usize;
    for col in 1..3 {
        if a[col][col] < a[min_col][min_col] {
            min_col = col;
        }
    }
    let axis = GVec3::new(v[0][min_col] as f32, v[1][min_col] as f32, v[2][min_col] as f32);
    if axis.length_squared() > 0.5 {
        Some(axis.normalize())
    } else {
        None
    }
}

pub fn try_fit_cylindrical_chart(
    positions: &[f32],
    indices: &[u32],
    tris: &[u32],
    face_normals: &[GVec3],
    face_areas: &[f32],
) -> Option<(CylindricalParams, f32, f32, f32, f32)> {
    if tris.len() < 12 {
        return None;
    }
    let mut centroid = GVec3::ZERO;
    let mut total_a = 0.0f32;
    let mut n_cov = [0.0f64; 6];
    for &f in tris {
        let a = face_areas[f as usize].max(MIN_TRIANGLE_AREA);
        let n = face_normals[f as usize];
        n_cov[0] += f64::from(n.x * n.x * a);
        n_cov[1] += f64::from(n.x * n.y * a);
        n_cov[2] += f64::from(n.x * n.z * a);
        n_cov[3] += f64::from(n.y * n.y * a);
        n_cov[4] += f64::from(n.y * n.z * a);
        n_cov[5] += f64::from(n.z * n.z * a);
        let b = f as usize * 3;
        let p0 = GVec3::from_slice(&positions[indices[b] as usize * 3..indices[b] as usize * 3 + 3]);
        let p1 = GVec3::from_slice(&positions[indices[b + 1] as usize * 3..indices[b + 1] as usize * 3 + 3]);
        let p2 = GVec3::from_slice(&positions[indices[b + 2] as usize * 3..indices[b + 2] as usize * 3 + 3]);
        centroid += (p0 + p1 + p2) * (a / 3.0);
        total_a += a;
    }
    if total_a <= 1.0e-8 {
        return None;
    }
    centroid /= total_a;

    let mut best_axis = GVec3::Y;
    let mut best_dot_sq = f32::INFINITY;
    let mut candidates = Vec::with_capacity(4);
    candidates.extend_from_slice(&[GVec3::X, GVec3::Y, GVec3::Z]);
    if let Some(pca_axis) = smallest_eigenvector_sym3(n_cov) {
        candidates.push(pca_axis);
    }
    for cand in candidates {
        let q = cand.x * (cand.x * n_cov[0] as f32 + cand.y * n_cov[1] as f32 + cand.z * n_cov[2] as f32)
            + cand.y * (cand.x * n_cov[1] as f32 + cand.y * n_cov[3] as f32 + cand.z * n_cov[4] as f32)
            + cand.z * (cand.x * n_cov[2] as f32 + cand.y * n_cov[4] as f32 + cand.z * n_cov[5] as f32);
        let norm_q = q / total_a;
        if norm_q < best_dot_sq {
            best_dot_sq = norm_q;
            best_axis = cand;
        }
    }
    if best_dot_sq > 0.18 {
        return None;
    }
    let (x_axis, y_axis) = orthonormal_basis_from_normal(best_axis);
    let q_dir = |dir: GVec3| -> f32 {
        (dir.x * (dir.x * n_cov[0] as f32 + dir.y * n_cov[1] as f32 + dir.z * n_cov[2] as f32)
            + dir.y * (dir.x * n_cov[1] as f32 + dir.y * n_cov[3] as f32 + dir.z * n_cov[4] as f32)
            + dir.z * (dir.x * n_cov[2] as f32 + dir.y * n_cov[4] as f32 + dir.z * n_cov[5] as f32))
            / total_a
    };
    // WHY(invariant): Require `q_dir` normal spread around both radial axes so planar sheets never unwrap cylindrically.
    if q_dir(x_axis).min(q_dir(y_axis)) < 0.14 {
        return None;
    }

    let mut rad_sum = 0.0f64;
    let mut rad_cnt = 0u32;
    let mut align_sum = 0.0f64;
    let mut low_align_area = 0.0f32;
    for &f in tris {
        let b = f as usize * 3;
        let p0 = GVec3::from_slice(&positions[indices[b] as usize * 3..indices[b] as usize * 3 + 3]);
        let p1 = GVec3::from_slice(&positions[indices[b + 1] as usize * 3..indices[b + 1] as usize * 3 + 3]);
        let p2 = GVec3::from_slice(&positions[indices[b + 2] as usize * 3..indices[b + 2] as usize * 3 + 3]);
        for p in [p0, p1, p2] {
            let d = p - centroid;
            let radial = d - best_axis * d.dot(best_axis);
            rad_sum += f64::from(radial.length());
            rad_cnt += 1;
        }
        let a = face_areas[f as usize].max(MIN_TRIANGLE_AREA);
        let fc = (p0 + p1 + p2) * (1.0 / 3.0) - centroid;
        let r_vec = fc - best_axis * fc.dot(best_axis);
        let n = face_normals[f as usize];
        let n_perp = n - best_axis * n.dot(best_axis);
        let r_len = r_vec.length();
        let n_len = n_perp.length();
        let align = if r_len > 1.0e-5 && n_len > 1.0e-5 {
            (r_vec / r_len).dot(n_perp / n_len)
        } else {
            0.0
        };
        align_sum += f64::from(align * a);
        if align.abs() < 0.84 {
            low_align_area += a;
        }
    }
    // WHY(invariant): Reject flat/boxy shells via `align_sum` when face normals do not point radially from the axis.
    if (align_sum.abs() as f32) / total_a < 0.92 || low_align_area / total_a > 0.12 {
        return None;
    }
    let radius = (rad_sum / f64::from(rad_cnt.max(1))) as f32;
    if radius <= 1.0e-4 {
        return None;
    }

    let mut params = CylindricalParams {
        origin: centroid,
        axis: best_axis,
        x_axis,
        y_axis,
        radius,
    };
    let (mut min_u, mut max_u) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_v, mut max_v) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut area_2d_sum = 0.0f64;
    let mut pos_count = 0usize;
    let mut neg_count = 0usize;
    let max_tri_u_span = std::f32::consts::TAU * radius * 0.45;
    for &f in tris {
        let b = f as usize * 3;
        let p0 = GVec3::from_slice(&positions[indices[b] as usize * 3..indices[b] as usize * 3 + 3]);
        let p1 = GVec3::from_slice(&positions[indices[b + 1] as usize * 3..indices[b + 1] as usize * 3 + 3]);
        let p2 = GVec3::from_slice(&positions[indices[b + 2] as usize * 3..indices[b + 2] as usize * 3 + 3]);
        let uv = params.project_tri(p0, p1, p2);
        let tri_u_min = uv[0].0.min(uv[1].0).min(uv[2].0);
        let tri_u_max = uv[0].0.max(uv[1].0).max(uv[2].0);
        if tri_u_max - tri_u_min > max_tri_u_span {
            return None;
        }
        let a2 = 0.5 * ((uv[1].0 - uv[0].0) * (uv[2].1 - uv[0].1) - (uv[1].1 - uv[0].1) * (uv[2].0 - uv[0].0));
        if a2.abs() <= MIN_TRIANGLE_AREA {
            return None;
        }
        if a2 > 0.0 {
            pos_count += 1;
        } else {
            neg_count += 1;
        }
    }
    if pos_count > 0 && neg_count > 0 {
        return None;
    }
    if neg_count > 0 {
        // WHY(invariant): Keep cylindrical UV orientation positive via `y_axis` so bake derivatives never reflect tangent frames.
        params.y_axis = -params.y_axis;
    }
    let mut tri_uvs: Vec<[f32; 6]> = Vec::with_capacity(tris.len());
    for &f in tris {
        let b = f as usize * 3;
        let p0 = GVec3::from_slice(&positions[indices[b] as usize * 3..indices[b] as usize * 3 + 3]);
        let p1 = GVec3::from_slice(&positions[indices[b + 1] as usize * 3..indices[b + 1] as usize * 3 + 3]);
        let p2 = GVec3::from_slice(&positions[indices[b + 2] as usize * 3..indices[b + 2] as usize * 3 + 3]);
        let uv = params.project_tri(p0, p1, p2);
        for (u, v) in uv {
            min_u = min_u.min(u);
            max_u = max_u.max(u);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        let a2 = 0.5 * ((uv[1].0 - uv[0].0) * (uv[2].1 - uv[0].1) - (uv[1].1 - uv[0].1) * (uv[2].0 - uv[0].0));
        if a2 <= MIN_TRIANGLE_AREA {
            return None;
        }
        tri_uvs.push([uv[0].0, uv[0].1, uv[1].0, uv[1].1, uv[2].0, uv[2].1]);
        area_2d_sum += f64::from(a2);
    }
    let w = (max_u - min_u).max(1.0e-5);
    let h = (max_v - min_v).max(1.0e-5);
    if area_2d_sum > f64::from(w) * f64::from(h) * 1.02
        || crate::uv_overlap::find_2d_overlap_stats(&tri_uvs).is_some()
    {
        return None;
    }
    Some((params, min_u, min_v, w, h))
}

pub struct CylindricalScanInput<'a> {
    pub positions: &'a [f32],
    pub indices: &'a [u32],
    pub seed_order: &'a [usize],
    pub adj_offsets: &'a [u32],
    pub adj_neighbors: &'a [u32],
    pub face_normals: &'a [GVec3],
    pub face_areas: &'a [f32],
    pub cos_step: f32,
}

pub fn extract_cylindrical_components(
    input: &CylindricalScanInput<'_>,
    visited: &mut [bool],
) -> Vec<(Vec<u32>, CylindricalParams, f32, f32, f32, f32)> {
    let fcount = input.face_normals.len();
    let mut comp_visited = vec![false; fcount];
    let mut queue = VecDeque::new();
    let mut found = Vec::new();
    for &seed in input.seed_order {
        if comp_visited[seed] {
            continue;
        }
        comp_visited[seed] = true;
        queue.push_back(seed as u32);
        let mut comp = Vec::new();
        while let Some(curr) = queue.pop_front() {
            comp.push(curr);
            let cn = input.face_normals[curr as usize];
            let start = input.adj_offsets[curr as usize] as usize;
            let end = input.adj_offsets[curr as usize + 1] as usize;
            for &nbr in &input.adj_neighbors[start..end] {
                let nu = nbr as usize;
                if !comp_visited[nu] && cn.dot(input.face_normals[nu]) >= input.cos_step {
                    comp_visited[nu] = true;
                    queue.push_back(nbr);
                }
            }
        }
        // WHY(invariant): Run `try_fit_cylindrical_chart` on smooth cylindrical shells before planar splitting chops them into grazing strips.
        if let Some((cyl, cu, cv, cw, ch)) = try_fit_cylindrical_chart(
            input.positions,
            input.indices,
            &comp,
            input.face_normals,
            input.face_areas,
        ) {
            for &f in &comp {
                visited[f as usize] = true;
            }
            found.push((comp, cyl, cu, cv, cw, ch));
        }
    }
    found
}
