use image::RgbImage;
use rayon::prelude::*;
use t2a_types::{T2aError, T2aResult};

const SSIM_RADIUS: usize = 5;
const SSIM_SIGMA: f64 = 1.5;
const SSIM_C1: f64 = 0.01 * 0.01;
const SSIM_C2: f64 = 0.03 * 0.03;

#[inline]
fn reflect_index(idx: isize, len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let mut i = idx;
    let n = len as isize;
    while i < 0 || i >= n {
        if i < 0 {
            i = -i - 1;
        }
        if i >= n {
            i = 2 * n - i - 1;
        }
    }
    i as usize
}

fn build_ssim_gaussian_1d() -> [f64; 11] {
    let mut kernel = [0.0; 11];
    let inv_two_var = 1.0 / (2.0 * SSIM_SIGMA * SSIM_SIGMA);
    let mut sum = 0.0;
    for (i, slot) in kernel.iter_mut().enumerate() {
        let d = (i as f64) - (SSIM_RADIUS as f64);
        let val = (-d * d * inv_two_var).exp();
        *slot = val;
        sum += val;
    }
    for slot in &mut kernel {
        *slot /= sum;
    }
    kernel
}

fn ssim_blur_2d(plane: &[f64], w: usize, h: usize, kernel: &[f64; 11]) -> Vec<f64> {
    let mut tmp = vec![0.0; w * h];
    let r = SSIM_RADIUS as isize;
    tmp.par_chunks_mut(w).enumerate().for_each(|(y, dst_row)| {
        let src_row = &plane[y * w..(y + 1) * w];
        for (x, dst_px) in dst_row.iter_mut().enumerate() {
            let xi = x as isize;
            let mut acc = 0.0;
            for (k, &wt) in kernel.iter().enumerate() {
                acc += wt * src_row[reflect_index(xi + (k as isize) - r, w)];
            }
            *dst_px = acc;
        }
    });

    let mut out = vec![0.0; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, dst_row)| {
        let yi = y as isize;
        for (k, &wt) in kernel.iter().enumerate() {
            let sy = reflect_index(yi + (k as isize) - r, h);
            let src_row = &tmp[sy * w..(sy + 1) * w];
            for (dst_px, &src_px) in dst_row.iter_mut().zip(src_row.iter()) {
                *dst_px += wt * src_px;
            }
        }
    });
    out
}

fn compute_ssim_channel(
    x_plane: &[f64],
    y_plane: &[f64],
    w: usize,
    h: usize,
    k: &[f64; 11],
) -> f64 {
    let xx: Vec<f64> = x_plane.par_iter().map(|&v| v * v).collect();
    let yy: Vec<f64> = y_plane.par_iter().map(|&v| v * v).collect();
    let xy: Vec<f64> = x_plane
        .par_iter()
        .zip(y_plane.par_iter())
        .map(|(&a, &b)| a * b)
        .collect();

    let mu_x = ssim_blur_2d(x_plane, w, h, k);
    let mu_y = ssim_blur_2d(y_plane, w, h, k);
    let mu_xx = ssim_blur_2d(&xx, w, h, k);
    let mu_yy = ssim_blur_2d(&yy, w, h, k);
    let mu_xy = ssim_blur_2d(&xy, w, h, k);

    let pad = if w > 2 * SSIM_RADIUS && h > 2 * SSIM_RADIUS {
        SSIM_RADIUS
    } else {
        0
    };
    let x_start = pad;
    let x_end = w - pad;
    let count = ((h - 2 * pad) * (w - 2 * pad)) as f64;

    let sum: f64 = (pad..(h - pad))
        .into_par_iter()
        .map(|y| {
            let row_off = y * w;
            let mut row_acc = 0.0;
            for x in x_start..x_end {
                let i = row_off + x;
                let mx = mu_x[i];
                let my = mu_y[i];
                let vx = (mu_xx[i] - mx * mx).max(0.0);
                let vy = (mu_yy[i] - my * my).max(0.0);
                let cov = mu_xy[i] - mx * my;
                let num = (2.0 * mx * my + SSIM_C1) * (2.0 * cov + SSIM_C2);
                let den = (mx * mx + my * my + SSIM_C1) * (vx + vy + SSIM_C2);
                row_acc += num / den;
            }
            row_acc
        })
        .sum();
    (sum / count).clamp(-1.0, 1.0)
}

pub fn compute_ssim(ref_img: &RgbImage, test_img: &RgbImage) -> T2aResult<f64> {
    let (w, h) = ref_img.dimensions();
    if (w, h) != test_img.dimensions() {
        return Err(T2aError::Qa(format!(
            "SSIM image dimension mismatch: ref {:?} vs test {:?}",
            (w, h),
            test_img.dimensions()
        )));
    }
    if w == 0 || h == 0 {
        return Err(T2aError::Qa("SSIM input image cannot be empty".to_string()));
    }
    let wu = w as usize;
    let hu = h as usize;
    let kernel = build_ssim_gaussian_1d();
    let ref_raw = ref_img.as_raw();
    let test_raw = test_img.as_raw();

    let channel_scores: Vec<f64> = (0..3usize)
        .into_par_iter()
        .map(|ch| {
            let x_plane: Vec<f64> = (0..wu * hu)
                .map(|i| f64::from(ref_raw[i * 3 + ch]) / 255.0)
                .collect();
            let y_plane: Vec<f64> = (0..wu * hu)
                .map(|i| f64::from(test_raw[i * 3 + ch]) / 255.0)
                .collect();
            compute_ssim_channel(&x_plane, &y_plane, wu, hu, &kernel)
        })
        .collect();

    Ok(channel_scores.iter().sum::<f64>() / 3.0)
}
