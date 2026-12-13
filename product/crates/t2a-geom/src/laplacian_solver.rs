use std::collections::HashMap;

use glam::DVec3;
use nalgebra::Vector3;
use rayon::prelude::*;

pub struct CsrMatrix {
    pub n: usize,
    pub row_ptr: Vec<usize>,
    pub col_idx: Vec<usize>,
    pub values: Vec<f64>,
}

impl CsrMatrix {
    pub fn spmv_par(&self, x: &[Vector3<f64>]) -> Vec<Vector3<f64>> {
        (0..self.n)
            .into_par_iter()
            .map(|r| {
                let mut acc = Vector3::zeros();
                for k in self.row_ptr[r]..self.row_ptr[r + 1] {
                    acc += x[self.col_idx[k]] * self.values[k];
                }
                acc
            })
            .collect()
    }

    pub fn transpose(&self) -> Self {
        let mut counts = vec![0usize; self.n];
        for &c in &self.col_idx {
            counts[c] += 1;
        }
        let mut row_ptr = vec![0usize; self.n + 1];
        for i in 0..self.n {
            row_ptr[i + 1] = row_ptr[i] + counts[i];
        }
        let mut cursor = row_ptr[..self.n].to_vec();
        let mut col_idx = vec![0usize; self.values.len()];
        let mut values = vec![0.0f64; self.values.len()];
        for r in 0..self.n {
            for k in self.row_ptr[r]..self.row_ptr[r + 1] {
                let c = self.col_idx[k];
                let dst = cursor[c];
                col_idx[dst] = r;
                values[dst] = self.values[k];
                cursor[c] += 1;
            }
        }
        Self { n: self.n, row_ptr, col_idx, values }
    }
}

pub fn compute_cotangent_laplacian(verts: &[DVec3], tris: &[[usize; 3]]) -> (CsrMatrix, Vec<f64>) {
    let n = verts.len();
    let mut areas = vec![0.0f64; n];
    let mut edge_weights: HashMap<(usize, usize), f64> = HashMap::with_capacity(tris.len() * 3);

    for &[i, j, k] in tris {
        let (pi, pj, pk) = (verts[i], verts[j], verts[k]);
        let (e_ij, e_ik, e_jk) = (pj - pi, pk - pi, pk - pj);
        let cross_len = e_ij.cross(e_ik).length();
        if cross_len <= 1.0e-12 {
            continue;
        }
        let tri_area = 0.5 * cross_len;
        let cot_i = (e_ij.dot(e_ik) / cross_len).clamp(0.05, 25.0);
        let cot_j = ((-e_ij).dot(e_jk) / cross_len).clamp(0.05, 25.0);
        let cot_k = ((-e_ik).dot(-e_jk) / cross_len).clamp(0.05, 25.0);

        if e_ij.dot(e_ik) < 0.0 {
            areas[i] += 0.5 * tri_area;
            areas[j] += 0.25 * tri_area;
            areas[k] += 0.25 * tri_area;
        } else if (-e_ij).dot(e_jk) < 0.0 {
            areas[j] += 0.5 * tri_area;
            areas[i] += 0.25 * tri_area;
            areas[k] += 0.25 * tri_area;
        } else if (-e_ik).dot(-e_jk) < 0.0 {
            areas[k] += 0.5 * tri_area;
            areas[i] += 0.25 * tri_area;
            areas[j] += 0.25 * tri_area;
        } else {
            areas[i] += 0.125 * (e_ik.length_squared() * cot_j + e_ij.length_squared() * cot_k);
            areas[j] += 0.125 * (e_ij.length_squared() * cot_k + e_jk.length_squared() * cot_i);
            areas[k] += 0.125 * (e_jk.length_squared() * cot_i + e_ik.length_squared() * cot_j);
        }

        for (u, v, w) in [(i, j, 0.5 * cot_k), (j, k, 0.5 * cot_i), (k, i, 0.5 * cot_j)] {
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_weights.entry(key).or_insert(0.0) += w;
        }
    }

    let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut diag_sum = vec![0.0f64; n];
    for ((u, v), w) in edge_weights {
        rows[u].push((v, -w));
        rows[v].push((u, -w));
        diag_sum[u] += w;
        diag_sum[v] += w;
    }

    let mut row_ptr = Vec::with_capacity(n + 1);
    let mut col_idx = Vec::new();
    let mut values = Vec::new();
    row_ptr.push(0);
    for r in 0..n {
        let d = diag_sum[r];
        if d > 1.0e-12 {
            // WHY(invariant): Row-normalized L = I - D^-1 W via `diag_sum` bounds spectrum to [0, 2] so PCG never diverges on sliver meshes.
            let inv_d = 1.0 / d;
            rows[r].push((r, d));
            rows[r].sort_unstable_by_key(|&(c, _)| c);
            for &(c, val) in &rows[r] {
                col_idx.push(c);
                values.push(val * inv_d);
            }
        }
        row_ptr.push(col_idx.len());
    }

    (CsrMatrix { n, row_ptr, col_idx, values }, areas)
}

pub fn solve_contraction_cg(
    l: &CsrMatrix,
    lt: &CsrMatrix,
    wl: f64,
    wh: &[f64],
    v_in: &[Vector3<f64>],
    max_iters: usize,
    tol: f64,
) -> Vec<Vector3<f64>> {
    let n = l.n;
    let wl2 = wl * wl;
    let inv_diag: Vec<f64> = (0..n)
        .into_par_iter()
        .map(|i| {
            let col_sq: f64 = lt.values[lt.row_ptr[i]..lt.row_ptr[i + 1]]
                .iter()
                .map(|&v| v * v)
                .sum();
            1.0 / (wl2 * col_sq + wh[i] * wh[i]).max(1.0e-12)
        })
        .collect();

    let apply_a = |x: &[Vector3<f64>]| -> Vec<Vector3<f64>> {
        let lx = l.spmv_par(x);
        let ltlx = lt.spmv_par(&lx);
        (0..n)
            .into_par_iter()
            .map(|i| ltlx[i] * wl2 + x[i] * (wh[i] * wh[i]))
            .collect()
    };

    let dot_axes = |a: &[Vector3<f64>], b: &[Vector3<f64>]| -> [f64; 3] {
        a.par_iter()
            .zip(b.par_iter())
            .map(|(u, v)| [u.x * v.x, u.y * v.y, u.z * v.z])
            .reduce(|| [0.0; 3], |s, t| [s[0] + t[0], s[1] + t[1], s[2] + t[2]])
    };

    let b: Vec<Vector3<f64>> = (0..n).map(|i| v_in[i] * (wh[i] * wh[i])).collect();
    let mut x = v_in.to_vec();
    let ax = apply_a(&x);
    let mut r: Vec<Vector3<f64>> = (0..n).map(|i| b[i] - ax[i]).collect();
    let mut z: Vec<Vector3<f64>> = (0..n).map(|i| r[i] * inv_diag[i]).collect();
    let mut p = z.clone();

    let b_sq = dot_axes(&b, &b);
    let b_norm = [
        b_sq[0].sqrt().max(1.0e-12),
        b_sq[1].sqrt().max(1.0e-12),
        b_sq[2].sqrt().max(1.0e-12),
    ];
    let mut rz_old = dot_axes(&r, &z);
    let mut active = [true; 3];

    for _ in 0..max_iters {
        let r_sq = dot_axes(&r, &r);
        for axis in 0..3 {
            if r_sq[axis].sqrt() <= tol * b_norm[axis] {
                active[axis] = false;
            }
        }
        if !active[0] && !active[1] && !active[2] {
            break;
        }
        let ap = apply_a(&p);
        let pap = dot_axes(&p, &ap);
        let mut alpha = [0.0f64; 3];
        for axis in 0..3 {
            if active[axis] && pap[axis].is_finite() && pap[axis] > 1.0e-18 {
                alpha[axis] = rz_old[axis] / pap[axis];
            } else {
                active[axis] = false;
            }
        }
        if !active[0] && !active[1] && !active[2] {
            break;
        }
        for i in 0..n {
            for axis in 0..3 {
                if active[axis] {
                    x[i][axis] += p[i][axis] * alpha[axis];
                    r[i][axis] -= ap[i][axis] * alpha[axis];
                    z[i][axis] = r[i][axis] * inv_diag[i];
                }
            }
        }
        let rz_new = dot_axes(&r, &z);
        let mut beta = [0.0f64; 3];
        for axis in 0..3 {
            if active[axis] && rz_new[axis].is_finite() && rz_old[axis].abs() > 1.0e-20 {
                beta[axis] = rz_new[axis] / rz_old[axis];
            } else {
                active[axis] = false;
            }
        }
        for i in 0..n {
            for axis in 0..3 {
                if active[axis] {
                    p[i][axis] = z[i][axis] + p[i][axis] * beta[axis];
                } else {
                    p[i][axis] = 0.0;
                }
            }
        }
        rz_old = rz_new;
    }
    x
}
