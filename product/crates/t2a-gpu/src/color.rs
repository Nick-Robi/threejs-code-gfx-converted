use std::io::Cursor;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ColorType, ImageEncoder};
use rayon::prelude::*;
use t2a_types::{T2aError, T2aResult};

pub fn linear_to_srgb(linear: f32) -> f32 {
    if !linear.is_finite() || linear <= 0.0 {
        return 0.0;
    }
    if linear >= 1.0 {
        return 1.0;
    }
    // WHY(spec): IEC 61966-2-1 sRGB electro-optical transfer piecewise threshold is 0.0031308.
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

pub fn srgb_to_linear(srgb: f32) -> f32 {
    if !srgb.is_finite() || srgb <= 0.0 {
        return 0.0;
    }
    if srgb >= 1.0 {
        return 1.0;
    }
    if srgb <= 0.040_45 {
        srgb / 12.92
    } else {
        ((srgb + 0.055) / 1.055).powf(2.4)
    }
}

pub fn float_to_u8(val: f32) -> u8 {
    if !val.is_finite() {
        return 0;
    }
    (val.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn encode_linear_rgba_to_u8(
    linear_rgba: &[f32],
    srgb_rgb: bool,
    rgb_scale: f32,
    force_opaque_alpha: bool,
) -> Vec<u8> {
    let inv_scale = if rgb_scale.is_finite() && rgb_scale > 1e-6 {
        1.0 / rgb_scale
    } else {
        1.0
    };
    let pixel_count = linear_rgba.len() / 4;
    let mut out = vec![0u8; pixel_count * 4];
    out.par_chunks_mut(4)
        .enumerate()
        .for_each(|(i, dst)| {
            let base = i * 4;
            let r = linear_rgba[base] * inv_scale;
            let g = linear_rgba[base + 1] * inv_scale;
            let b = linear_rgba[base + 2] * inv_scale;
            let a = if force_opaque_alpha {
                1.0
            } else {
                linear_rgba[base + 3]
            };
            if srgb_rgb {
                dst[0] = float_to_u8(linear_to_srgb(r));
                dst[1] = float_to_u8(linear_to_srgb(g));
                dst[2] = float_to_u8(linear_to_srgb(b));
            } else {
                dst[0] = float_to_u8(r);
                dst[1] = float_to_u8(g);
                dst[2] = float_to_u8(b);
            }
            dst[3] = float_to_u8(a);
        });
    out
}

pub fn encode_rgba8_png(rgba: &[u8], width: u32, height: u32) -> T2aResult<Vec<u8>> {
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(T2aError::Gpu(format!(
            "RGBA8 PNG buffer length {} != expected {}",
            rgba.len(),
            expected
        )));
    }
    let all_opaque = rgba.par_chunks_exact(4).all(|px| px[3] == 255);
    let mut bytes = Vec::with_capacity(expected / 2 + 128);
    let encoder = PngEncoder::new_with_quality(
        Cursor::new(&mut bytes),
        CompressionType::Best,
        FilterType::Adaptive,
    );
    if all_opaque {
        let pixel_count = (width as usize) * (height as usize);
        let mut rgb = vec![0u8; pixel_count * 3];
        rgb.par_chunks_exact_mut(3)
            .zip(rgba.par_chunks_exact(4))
            .for_each(|(dst, src)| {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
            });
        encoder
            .write_image(&rgb, width, height, ColorType::Rgb8.into())
            .map_err(|err| T2aError::Gpu(format!("PNG encode failed: {err}")))?;
    } else {
        encoder
            .write_image(rgba, width, height, ColorType::Rgba8.into())
            .map_err(|err| T2aError::Gpu(format!("PNG encode failed: {err}")))?;
    }
    Ok(bytes)
}

pub fn fold_uniform_rgba8_4x4(rgba: &[u8], width: u32, height: u32) -> Option<(Vec<u8>, u32, u32)> {
    if (width <= 4 && height <= 4) || rgba.len() < 4 || !rgba.len().is_multiple_of(4) {
        return None;
    }
    let first = [rgba[0], rgba[1], rgba[2], rgba[3]];
    if !rgba.par_chunks_exact(4).all(|px| px == first) {
        return None;
    }
    Some((first.repeat(16), 4, 4))
}

pub fn sha256_hex_bytes(data: &[u8]) -> String {
    t2a_ir::sha256_hex(data)
}

pub fn compute_max_rgb(linear_rgba: &[f32]) -> f32 {
    linear_rgba
        .par_chunks_exact(4)
        .map(|px| {
            let r = if px[0].is_finite() { px[0].max(0.0) } else { 0.0 };
            let g = if px[1].is_finite() { px[1].max(0.0) } else { 0.0 };
            let b = if px[2].is_finite() { px[2].max(0.0) } else { 0.0 };
            r.max(g).max(b)
        })
        .reduce(|| 0.0f32, f32::max)
}

pub fn compute_coverage_ratio(coverage_rgba: &[f32]) -> f32 {
    let total = coverage_rgba.len() / 4;
    if total == 0 {
        return 0.0;
    }
    let covered = coverage_rgba
        .par_chunks_exact(4)
        .filter(|px| px[0] > 0.5 && px[3] > 0.5)
        .count();
    covered as f32 / total as f32
}
