use std::f64::consts::{PI, SQRT_2};

use image::RgbImage;
use rayon::prelude::*;
use t2a_types::{T2aError, T2aResult};

use crate::color::{
    hunt_adjust, hyab_distance, linear_rgb_to_xyz_d65, srgb_u8_to_linear_rgb,
    xyz_d65_to_lab, xyz_d65_to_linear_rgb, xyz_to_ycxcz, ycxcz_to_xyz,
};
use crate::metrics::percentile_f64;

pub const DEFAULT_PPD: f64 = 67.0;

const FLIP_QC: f64 = 0.7;
const FLIP_PC: f64 = 0.4;
const FLIP_PT: f64 = 0.95;
const FLIP_W: f64 = 0.082;
const FLIP_QF: f64 = 0.5;

const CSF_B_ACHROMATIC: f64 = 0.0047;
const CSF_B_RED_GREEN: f64 = 0.0053;
const CSF_A1_BLUE_YELLOW: f64 = 34.1;
const CSF_B1_BLUE_YELLOW: f64 = 0.04;
const CSF_A2_BLUE_YELLOW: f64 = 13.5;
const CSF_B2_BLUE_YELLOW: f64 = 0.025;

#[derive(Debug, Clone)]
pub struct FlipResult {
    pub map: Vec<f32>,
    pub width: u32,
    pub height: u32,
    pub mean: f64,
    pub p95: f64,
}

struct OpponentPlanes {
    y: Vec<f64>,
    cx: Vec<f64>,
    cz: Vec<f64>,
    gray: Vec<f64>,
}

struct FeatureKernels {
    radius: usize,
    g0: Vec<f64>,
    g1: Vec<f64>,
    g2: Vec<f64>,
}

fn color_sigma() -> f64 {
    (CSF_B1_BLUE_YELLOW / (2.0 * PI * PI)).sqrt()
}

pub(crate) fn valid_ppd(ppd: f64) -> bool {
    const MAX_KERNEL_RADIUS: f64 = 4096.0;
    let feature_sigma = 0.5 * FLIP_W * ppd;
    ppd > 0.0
        && feature_sigma.powi(2).is_normal()
        && 3.0 * (color_sigma() * ppd).max(feature_sigma) <= MAX_KERNEL_RADIUS
}

pub fn compute_ldr_flip(ref_img: &RgbImage, test_img: &RgbImage) -> T2aResult<FlipResult> {
    compute_ldr_flip_with_ppd(ref_img, test_img, DEFAULT_PPD)
}

pub fn compute_ldr_flip_with_ppd(
    ref_img: &RgbImage,
    test_img: &RgbImage,
    ppd: f64,
) -> T2aResult<FlipResult> {
    let (w, h) = ref_img.dimensions();
    if (w, h) != test_img.dimensions() {
        return Err(T2aError::Qa(format!(
            "FLIP image dimension mismatch: ref {:?} vs test {:?}",
            (w, h),
            test_img.dimensions()
        )));
    }
    if w == 0 || h == 0 || !valid_ppd(ppd) {
        return Err(T2aError::Qa(format!("invalid FLIP inputs: {}x{} ppd={ppd}", w, h)));
    }

    let (ref_planes, test_planes) = rayon::join(
        || rgb_to_opponent_planes(ref_img),
        || rgb_to_opponent_planes(test_img),
    );
    let (color_err, feature_err) = rayon::join(
        || compute_color_error_map(&ref_planes, &test_planes, w as usize, h as usize, ppd),
        || compute_feature_error_map(&ref_planes.gray, &test_planes.gray, w as usize, h as usize, ppd),
    );

    let mut errors_f64: Vec<f64> = color_err
        .par_iter()
        .zip(feature_err.par_iter())
        .map(|(&ce, &fe)| {
            if ce <= 0.0 { 0.0 } else { ce.powf((1.0 - fe).clamp(0.0, 1.0)).clamp(0.0, 1.0) }
        })
        .collect();

    let mean = errors_f64.par_iter().copied().sum::<f64>() / (errors_f64.len() as f64);
    let map: Vec<f32> = errors_f64.par_iter().map(|&v| v as f32).collect();
    let p95 = percentile_f64(&mut errors_f64, 95.0);
    Ok(FlipResult { map, width: w, height: h, mean, p95 })
}

fn rgb_to_opponent_planes(img: &RgbImage) -> OpponentPlanes {
    let (w, h) = img.dimensions();
    let len = (w as usize) * (h as usize);
    let raw = img.as_raw();
    let mut y = vec![0.0; len];
    let mut cx = vec![0.0; len];
    let mut cz = vec![0.0; len];
    let mut gray = vec![0.0; len];

    y.par_iter_mut()
        .zip(cx.par_iter_mut())
        .zip(cz.par_iter_mut())
        .zip(gray.par_iter_mut())
        .enumerate()
        .for_each(|(idx, (((py, pcx), pcz), pg))| {
            let off = idx * 3;
            let lin = srgb_u8_to_linear_rgb([raw[off], raw[off + 1], raw[off + 2]]);
            let xyz = linear_rgb_to_xyz_d65(lin);
            let opp = xyz_to_ycxcz(xyz);
            *py = opp[0];
            *pcx = opp[1];
            *pcz = opp[2];
            *pg = ((opp[0] + 16.0) / 116.0).clamp(0.0, 1.0);
        });

    OpponentPlanes { y, cx, cz, gray }
}

fn build_csf_kernel_1d(b: f64, radius: usize, ppd: f64) -> (Vec<f64>, f64) {
    let width = 2 * radius + 1;
    let mut kernel = vec![0.0; width];
    let scale = -(PI * PI) / (b * ppd * ppd);
    let mut sum = 0.0;
    for (idx, slot) in kernel.iter_mut().enumerate() {
        let d = idx as f64 - radius as f64;
        let val = (scale * d * d).exp();
        *slot = val;
        sum += val;
    }
    if sum > 0.0 {
        for slot in &mut kernel {
            *slot /= sum;
        }
    }
    (kernel, sum)
}

fn convolve_1d_horizontal(src: &[f64], w: usize, h: usize, kernel: &[f64], radius: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    let r = radius as isize;
    let max_x = (w - 1) as isize;
    out.par_chunks_mut(w).enumerate().for_each(|(y, dst_row)| {
        let src_row = &src[y * w..(y + 1) * w];
        for (x, dst_px) in dst_row.iter_mut().enumerate() {
            let xi = x as isize;
            let mut acc = 0.0;
            for (ki, &weight) in kernel.iter().enumerate() {
                let sx = (xi + ki as isize - r).clamp(0, max_x) as usize;
                acc += weight * src_row[sx];
            }
            *dst_px = acc;
        }
    });
    out
}

fn convolve_1d_vertical(src: &[f64], w: usize, h: usize, kernel: &[f64], radius: usize) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    let r = radius as isize;
    let max_y = (h - 1) as isize;
    out.par_chunks_mut(w).enumerate().for_each(|(y, dst_row)| {
        let yi = y as isize;
        for (ki, &weight) in kernel.iter().enumerate() {
            let sy = (yi + ki as isize - r).clamp(0, max_y) as usize;
            let src_row = &src[sy * w..(sy + 1) * w];
            for (dst_px, &src_px) in dst_row.iter_mut().zip(src_row.iter()) {
                *dst_px += weight * src_px;
            }
        }
    });
    out
}

fn convolve_separable(src: &[f64], w: usize, h: usize, kernel: &[f64], radius: usize) -> Vec<f64> {
    let tmp = convolve_1d_horizontal(src, w, h, kernel, radius);
    convolve_1d_vertical(&tmp, w, h, kernel, radius)
}

fn filter_opponent_planes(planes: &OpponentPlanes, w: usize, h: usize, ppd: f64) -> [Vec<f64>; 3] {
    let sigma_max = color_sigma();
    let radius = (3.0 * sigma_max * ppd).ceil().max(1.0) as usize;

    let (ky, _) = build_csf_kernel_1d(CSF_B_ACHROMATIC, radius, ppd);
    let (kcx, _) = build_csf_kernel_1d(CSF_B_RED_GREEN, radius, ppd);
    let (kcz1, s1) = build_csf_kernel_1d(CSF_B1_BLUE_YELLOW, radius, ppd);
    let (kcz2, s2) = build_csf_kernel_1d(CSF_B2_BLUE_YELLOW, radius, ppd);

    // WHY(invariant): NVIDIA FLIP HPG 2020 models blue-yellow CSF as a 2-Gaussian sum; separating `build_csf_kernel_1d` avoids 2D cross-terms.
    let w1 = CSF_A1_BLUE_YELLOW * (PI / CSF_B1_BLUE_YELLOW) * s1 * s1;
    let w2 = CSF_A2_BLUE_YELLOW * (PI / CSF_B2_BLUE_YELLOW) * s2 * s2;
    let alpha1 = w1 / (w1 + w2);
    let alpha2 = w2 / (w1 + w2);

    let fy = convolve_separable(&planes.y, w, h, &ky, radius);
    let fcx = convolve_separable(&planes.cx, w, h, &kcx, radius);
    let fcz1 = convolve_separable(&planes.cz, w, h, &kcz1, radius);
    let fcz2 = convolve_separable(&planes.cz, w, h, &kcz2, radius);
    let fcz: Vec<f64> = fcz1
        .par_iter()
        .zip(fcz2.par_iter())
        .map(|(&a, &b)| alpha1 * a + alpha2 * b)
        .collect();
    [fy, fcx, fcz]
}

fn compute_color_max_distance() -> f64 {
    let green_lab = hunt_adjust(xyz_d65_to_lab(linear_rgb_to_xyz_d65([0.0, 1.0, 0.0])));
    let blue_lab = hunt_adjust(xyz_d65_to_lab(linear_rgb_to_xyz_d65([0.0, 0.0, 1.0])));
    hyab_distance(green_lab, blue_lab).powf(FLIP_QC)
}

#[inline]
fn filtered_ycxcz_to_hunt_lab(ycxcz: [f64; 3]) -> [f64; 3] {
    let lin = xyz_d65_to_linear_rgb(ycxcz_to_xyz(ycxcz));
    let clamped = [
        lin[0].clamp(0.0, 1.0),
        lin[1].clamp(0.0, 1.0),
        lin[2].clamp(0.0, 1.0),
    ];
    hunt_adjust(xyz_d65_to_lab(linear_rgb_to_xyz_d65(clamped)))
}

fn compute_color_error_map(
    ref_planes: &OpponentPlanes,
    test_planes: &OpponentPlanes,
    w: usize,
    h: usize,
    ppd: f64,
) -> Vec<f64> {
    let (ref_f, test_f) = rayon::join(
        || filter_opponent_planes(ref_planes, w, h, ppd),
        || filter_opponent_planes(test_planes, w, h, ppd),
    );
    let c_max = compute_color_max_distance();
    let pc_cmax = FLIP_PC * c_max;
    let len = w * h;

    (0..len)
        .into_par_iter()
        .map(|i| {
            let ref_lab = filtered_ycxcz_to_hunt_lab([ref_f[0][i], ref_f[1][i], ref_f[2][i]]);
            let test_lab = filtered_ycxcz_to_hunt_lab([test_f[0][i], test_f[1][i], test_f[2][i]]);
            let cdiff = hyab_distance(ref_lab, test_lab).powf(FLIP_QC);
            let mapped = if cdiff < pc_cmax {
                cdiff * (FLIP_PT / pc_cmax)
            } else {
                FLIP_PT + ((cdiff - pc_cmax) / (c_max - pc_cmax)) * (1.0 - FLIP_PT)
            };
            mapped.clamp(0.0, 1.0)
        })
        .collect()
}

fn normalize_signed_kernel(kernel: &mut [f64]) {
    let mut pos = 0.0;
    let mut neg = 0.0;
    for &v in kernel.iter() {
        if v > 0.0 {
            pos += v;
        } else {
            neg -= v;
        }
    }
    let pos_norm = pos.max(1e-12);
    let neg_norm = neg.max(1e-12);
    for v in kernel.iter_mut() {
        *v /= if *v > 0.0 { pos_norm } else { neg_norm };
    }
}

fn build_feature_kernels(ppd: f64) -> FeatureKernels {
    let std_dev = 0.5 * FLIP_W * ppd;
    let radius = (3.0 * std_dev).ceil().max(1.0) as usize;
    let width = 2 * radius + 1;
    let inv_var = 1.0 / (std_dev * std_dev);
    let inv_two_var = 0.5 * inv_var;

    let mut g0 = vec![0.0; width];
    let mut g1 = vec![0.0; width];
    let mut g2 = vec![0.0; width];
    let mut g0_sum = 0.0;

    for i in 0..width {
        let x = i as f64 - radius as f64;
        let g = (-x * x * inv_two_var).exp();
        g0[i] = g;
        g1[i] = -x * g;
        g2[i] = (x * x * inv_var - 1.0) * g;
        g0_sum += g;
    }

    let g0_norm = g0_sum.max(1e-12);
    for v in &mut g0 {
        *v /= g0_norm;
    }
    normalize_signed_kernel(&mut g1);
    normalize_signed_kernel(&mut g2);
    FeatureKernels { radius, g0, g1, g2 }
}

fn compute_edge_and_point_mags(
    gray: &[f64],
    w: usize,
    h: usize,
    k: &FeatureKernels,
) -> (Vec<f64>, Vec<f64>) {
    let gx = convolve_1d_horizontal(gray, w, h, &k.g0, k.radius);
    let dx_h = convolve_1d_horizontal(gray, w, h, &k.g1, k.radius);
    let ddx_h = convolve_1d_horizontal(gray, w, h, &k.g2, k.radius);

    let dx = convolve_1d_vertical(&dx_h, w, h, &k.g0, k.radius);
    let dy = convolve_1d_vertical(&gx, w, h, &k.g1, k.radius);
    let ddx = convolve_1d_vertical(&ddx_h, w, h, &k.g0, k.radius);
    let ddy = convolve_1d_vertical(&gx, w, h, &k.g2, k.radius);

    let edges: Vec<f64> = dx.par_iter().zip(dy.par_iter()).map(|(&a, &b)| a.hypot(b)).collect();
    let points: Vec<f64> = ddx.par_iter().zip(ddy.par_iter()).map(|(&a, &b)| a.hypot(b)).collect();
    (edges, points)
}

fn compute_feature_error_map(
    ref_gray: &[f64],
    test_gray: &[f64],
    w: usize,
    h: usize,
    ppd: f64,
) -> Vec<f64> {
    let kernels = build_feature_kernels(ppd);
    let ((ref_e, ref_p), (test_e, test_p)) = rayon::join(
        || compute_edge_and_point_mags(ref_gray, w, h, &kernels),
        || compute_edge_and_point_mags(test_gray, w, h, &kernels),
    );
    let inv_sqrt2 = 1.0 / SQRT_2;
    (0..w * h)
        .into_par_iter()
        .map(|i| {
            let e_diff = (ref_e[i] - test_e[i]).abs();
            let p_diff = (ref_p[i] - test_p[i]).abs();
            (inv_sqrt2 * e_diff.max(p_diff)).clamp(0.0, 1.0).powf(FLIP_QF)
        })
        .collect()
}
