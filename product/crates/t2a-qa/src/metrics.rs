use image::{DynamicImage, RgbImage, RgbaImage};
use rayon::prelude::*;
use t2a_types::{T2aError, T2aResult};

use crate::color::{ciede2000, srgb_u8_to_lab};
pub use crate::ssim::compute_ssim;

const ALPHA_FOREGROUND_THRESHOLD: u8 = 128;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeltaE00Stats {
    pub mean: f64,
    pub p95: f64,
    pub overlap_pixels: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GreenChannelCheck {
    pub mean_deg: f64,
    pub mean_deg_flipped: f64,
    pub inverted_green_detected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalErrorStats {
    pub mean_deg: f64,
    pub p95_deg: f64,
    pub overlap_pixels: usize,
    pub green_check: GreenChannelCheck,
}

pub fn percentile_f64(values: &mut [f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    if values.len() == 1 {
        return values[0];
    }
    values.sort_unstable_by(f64::total_cmp);
    let pos = (p.clamp(0.0, 100.0) / 100.0) * ((values.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - (lo as f64);
    values[lo] + frac * (values[hi] - values[lo])
}

pub fn extract_foreground_mask(img: &DynamicImage) -> Vec<bool> {
    if img.color().has_alpha() {
        extract_foreground_mask_rgba(&img.to_rgba8())
    } else {
        img.to_luma8()
            .as_raw()
            .par_iter()
            .map(|&v| v >= ALPHA_FOREGROUND_THRESHOLD)
            .collect()
    }
}

pub fn extract_foreground_mask_rgba(img: &RgbaImage) -> Vec<bool> {
    let raw = img.as_raw();
    // WHY(compat): `t2a-sandbox` canvas captures emit opaque RGBA8 white-on-black masks; `ALPHA_FOREGROUND_THRESHOLD` matches 50% AA coverage.
    let has_transparency = raw.par_chunks_exact(4).any(|px| px[3] < 255);
    if has_transparency {
        raw.par_chunks_exact(4)
            .map(|px| px[3] >= ALPHA_FOREGROUND_THRESHOLD)
            .collect()
    } else {
        let threshold = f64::from(ALPHA_FOREGROUND_THRESHOLD);
        raw.par_chunks_exact(4)
            .map(|px| {
                0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2])
                    >= threshold
            })
            .collect()
    }
}

pub fn compute_silhouette_iou_masks(ref_mask: &[bool], test_mask: &[bool]) -> T2aResult<f64> {
    if ref_mask.len() != test_mask.len() {
        return Err(T2aError::Qa(format!(
            "silhouette mask length mismatch: ref {} vs test {}",
            ref_mask.len(),
            test_mask.len()
        )));
    }
    let (intersection, union) = ref_mask
        .par_iter()
        .zip(test_mask.par_iter())
        .fold(
            || (0u64, 0u64),
            |(inter, uni), (&r, &t)| (inter + u64::from(r && t), uni + u64::from(r || t)),
        )
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));

    if union == 0 {
        Ok(1.0)
    } else {
        Ok((intersection as f64) / (union as f64))
    }
}

pub fn compute_silhouette_iou(ref_alpha: &RgbaImage, test_alpha: &RgbaImage) -> T2aResult<f64> {
    if ref_alpha.dimensions() != test_alpha.dimensions() {
        return Err(T2aError::Qa(format!(
            "alpha dimension mismatch: ref {:?} vs test {:?}",
            ref_alpha.dimensions(),
            test_alpha.dimensions()
        )));
    }
    let ref_mask = extract_foreground_mask_rgba(ref_alpha);
    let test_mask = extract_foreground_mask_rgba(test_alpha);
    compute_silhouette_iou_masks(&ref_mask, &test_mask)
}

pub fn compute_albedo_delta_e00(
    ref_albedo: &RgbImage,
    test_albedo: &RgbImage,
    ref_mask: &[bool],
    test_mask: &[bool],
) -> T2aResult<DeltaE00Stats> {
    let (stats, _) =
        compute_albedo_delta_e00_with_samples(ref_albedo, test_albedo, ref_mask, test_mask)?;
    Ok(stats)
}

pub(crate) fn compute_albedo_delta_e00_with_samples(
    ref_albedo: &RgbImage,
    test_albedo: &RgbImage,
    ref_mask: &[bool],
    test_mask: &[bool],
) -> T2aResult<(DeltaE00Stats, Vec<f64>)> {
    let (w, h) = ref_albedo.dimensions();
    let expected = (w as usize) * (h as usize);
    if (w, h) != test_albedo.dimensions() || ref_mask.len() != expected || test_mask.len() != expected
    {
        return Err(T2aError::Qa("albedo/mask dimension mismatch".to_string()));
    }

    let ref_raw = ref_albedo.as_raw();
    let test_raw = test_albedo.as_raw();
    let mut samples: Vec<f64> = (0..expected)
        .into_par_iter()
        .filter(|&i| ref_mask[i] && test_mask[i])
        .map(|i| {
            let off = i * 3;
            let lab_r = srgb_u8_to_lab([ref_raw[off], ref_raw[off + 1], ref_raw[off + 2]]);
            let lab_t = srgb_u8_to_lab([test_raw[off], test_raw[off + 1], test_raw[off + 2]]);
            ciede2000(lab_r, lab_t)
        })
        .collect();

    if samples.is_empty() {
        let any_fg = ref_mask.iter().any(|&v| v) || test_mask.iter().any(|&v| v);
        let penalty = if any_fg { 100.0 } else { 0.0 };
        let stats = DeltaE00Stats {
            mean: penalty,
            p95: penalty,
            overlap_pixels: 0,
        };
        return Ok((stats, samples));
    }

    let mean = samples.par_iter().copied().sum::<f64>() / (samples.len() as f64);
    let p95 = percentile_f64(&mut samples, 95.0);
    let stats = DeltaE00Stats {
        mean,
        p95,
        overlap_pixels: samples.len(),
    };
    Ok((stats, samples))
}

#[inline]
fn decode_normal_unit(rgb: [u8; 3]) -> Option<[f64; 3]> {
    let nx = (f64::from(rgb[0]) / 255.0) * 2.0 - 1.0;
    let ny = (f64::from(rgb[1]) / 255.0) * 2.0 - 1.0;
    let nz = (f64::from(rgb[2]) / 255.0) * 2.0 - 1.0;
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    (len >= 1e-6).then_some([nx / len, ny / len, nz / len])
}

#[inline]
fn normal_angle_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    // WHY(spec): IEEE 754 atan2(|a x b|, a . b) matches acos(dot) in [0, 180] deg without acos precision loss near 0 deg.
    let cx = a[1] * b[2] - a[2] * b[1];
    let cy = a[2] * b[0] - a[0] * b[2];
    let cz = a[0] * b[1] - a[1] * b[0];
    let sin_t = (cx * cx + cy * cy + cz * cz).sqrt();
    let cos_t = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    sin_t.atan2(cos_t).to_degrees()
}

pub fn compute_world_normal_error(
    ref_norm: &RgbImage,
    test_norm: &RgbImage,
    ref_mask: &[bool],
    test_mask: &[bool],
) -> T2aResult<NormalErrorStats> {
    let (stats, _) =
        compute_world_normal_error_with_samples(ref_norm, test_norm, ref_mask, test_mask)?;
    Ok(stats)
}

pub(crate) fn compute_world_normal_error_with_samples(
    ref_norm: &RgbImage,
    test_norm: &RgbImage,
    ref_mask: &[bool],
    test_mask: &[bool],
) -> T2aResult<(NormalErrorStats, Vec<f64>)> {
    let (w, h) = ref_norm.dimensions();
    let expected = (w as usize) * (h as usize);
    if (w, h) != test_norm.dimensions() || ref_mask.len() != expected || test_mask.len() != expected
    {
        return Err(T2aError::Qa("normal/mask dimension mismatch".to_string()));
    }

    let ref_raw = ref_norm.as_raw();
    let test_raw = test_norm.as_raw();
    let pairs: Vec<(f64, f64)> = (0..expected)
        .into_par_iter()
        .filter(|&i| ref_mask[i] && test_mask[i])
        .map(|i| {
            let off = i * 3;
            let nr = decode_normal_unit([ref_raw[off], ref_raw[off + 1], ref_raw[off + 2]]);
            let nt = decode_normal_unit([test_raw[off], test_raw[off + 1], test_raw[off + 2]]);
            match (nr, nt) {
                (Some(a), Some(b)) => (
                    normal_angle_deg(a, b),
                    normal_angle_deg(a, [b[0], -b[1], b[2]]),
                ),
                (None, None) => (0.0, 0.0),
                _ => (90.0, 90.0),
            }
        })
        .collect();

    if pairs.is_empty() {
        let any_fg = ref_mask.iter().any(|&v| v) || test_mask.iter().any(|&v| v);
        let penalty = if any_fg { 180.0 } else { 0.0 };
        let green_check = GreenChannelCheck {
            mean_deg: penalty,
            mean_deg_flipped: penalty,
            inverted_green_detected: false,
        };
        let stats = NormalErrorStats {
            mean_deg: penalty,
            p95_deg: penalty,
            overlap_pixels: 0,
            green_check,
        };
        return Ok((stats, Vec::new()));
    }

    let count = pairs.len() as f64;
    let mean_deg = pairs.par_iter().map(|&(a, _)| a).sum::<f64>() / count;
    let mean_deg_flipped = pairs.par_iter().map(|&(_, b)| b).sum::<f64>() / count;
    let inverted_green_detected =
        mean_deg > 2.0 && (mean_deg_flipped + 2.0) < mean_deg && mean_deg_flipped < mean_deg * 0.5;

    let mut samples: Vec<f64> = pairs.into_iter().map(|(a, _)| a).collect();
    let p95_deg = percentile_f64(&mut samples, 95.0);
    let stats = NormalErrorStats {
        mean_deg,
        p95_deg,
        overlap_pixels: samples.len(),
        green_check: GreenChannelCheck {
            mean_deg,
            mean_deg_flipped,
            inverted_green_detected,
        },
    };
    Ok((stats, samples))
}

pub fn detect_inverted_green_channel(
    ref_norm: &RgbImage,
    test_norm: &RgbImage,
    ref_mask: &[bool],
    test_mask: &[bool],
) -> T2aResult<GreenChannelCheck> {
    let stats = compute_world_normal_error(ref_norm, test_norm, ref_mask, test_mask)?;
    Ok(stats.green_check)
}
