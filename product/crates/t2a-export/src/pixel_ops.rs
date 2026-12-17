use std::io::Cursor;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ColorType, ImageEncoder, Rgba, RgbaImage};
use rayon::prelude::*;
use t2a_types::{T2aError, T2aResult};

pub fn encode_optimized_png_bytes(img: &RgbaImage) -> T2aResult<Vec<u8>> {
    let (w, h) = img.dimensions();
    let raw = img.as_raw();
    let all_opaque = raw.par_chunks_exact(4).all(|px| px[3] == 255);
    let mut bytes = Vec::with_capacity(raw.len() / 2 + 128);
    let encoder = PngEncoder::new_with_quality(
        Cursor::new(&mut bytes),
        CompressionType::Best,
        FilterType::Adaptive,
    );
    if all_opaque {
        let mut rgb = vec![0u8; (w as usize) * (h as usize) * 3];
        rgb.par_chunks_exact_mut(3)
            .zip(raw.par_chunks_exact(4))
            .for_each(|(dst, src)| {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
            });
        encoder
            .write_image(&rgb, w, h, ColorType::Rgb8.into())
            .map_err(|err| T2aError::Export(format!("PNG encode failed: {err}")))?;
    } else {
        encoder
            .write_image(raw, w, h, ColorType::Rgba8.into())
            .map_err(|err| T2aError::Export(format!("PNG encode failed: {err}")))?;
    }
    Ok(bytes)
}

pub(crate) fn srgb_u8_to_linear(val: u8) -> f64 {
    let c = f64::from(val) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn linear_to_srgb_u8(val: f32) -> u8 {
    let clamped = val.clamp(0.0, 1.0);
    let encoded = if clamped <= 0.003_130_8 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub(crate) fn unit_to_u8(val: f32) -> u8 {
    (val.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub(crate) fn solid_rgba(width: u32, height: u32, pixel: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba(pixel))
}

fn box_downsample_rgba<F>(src: &RgbaImage, dst_w: u32, dst_h: u32, reduce: F) -> RgbaImage
where
    F: Fn(&[u8], u32, u32, u32, u32, u32) -> [u8; 4] + Sync,
{
    let (src_w, src_h) = src.dimensions();
    if src_w == dst_w && src_h == dst_h {
        return src.clone();
    }
    let src_raw = src.as_raw();
    let row_bytes = (dst_w as usize) * 4;
    let mut dst_raw = vec![0u8; row_bytes * (dst_h as usize)];

    dst_raw
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(dy, row)| {
            let y0 = ((dy as u64) * (src_h as u64) / (dst_h as u64)) as u32;
            let y1 = ((((dy + 1) as u64) * (src_h as u64)).div_ceil(dst_h as u64) as u32)
                .max(y0 + 1)
                .min(src_h);
            for dx in 0..dst_w {
                let x0 = ((dx as u64) * (src_w as u64) / (dst_w as u64)) as u32;
                let x1 = ((((dx + 1) as u64) * (src_w as u64)).div_ceil(dst_w as u64) as u32)
                    .max(x0 + 1)
                    .min(src_w);
                let out_off = (dx as usize) * 4;
                row[out_off..out_off + 4].copy_from_slice(&reduce(src_raw, src_w, x0, x1, y0, y1));
            }
        });

    RgbaImage::from_raw(dst_w, dst_h, dst_raw).unwrap_or_else(|| solid_rgba(dst_w, dst_h, [0; 4]))
}

pub fn resize_rgba_box(src: &RgbaImage, dst_w: u32, dst_h: u32, is_normal: bool) -> RgbaImage {
    box_downsample_rgba(src, dst_w, dst_h, |src_raw, src_w, x0, x1, y0, y1| {
        let mut acc = [0.0f64; 4];
        let mut count = 0.0f64;
        for sy in y0..y1 {
            let row_off = (sy as usize) * (src_w as usize) * 4;
            for sx in x0..x1 {
                let off = row_off + (sx as usize) * 4;
                acc[0] += src_raw[off] as f64;
                acc[1] += src_raw[off + 1] as f64;
                acc[2] += src_raw[off + 2] as f64;
                acc[3] += src_raw[off + 3] as f64;
                count += 1.0;
            }
        }
        if is_normal {
            let nx = (acc[0] / count) / 255.0 * 2.0 - 1.0;
            let ny = (acc[1] / count) / 255.0 * 2.0 - 1.0;
            let nz = (acc[2] / count) / 255.0 * 2.0 - 1.0;
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            let (ux, uy, uz) = if len > 1e-6 {
                (nx / len, ny / len, nz / len)
            } else {
                (0.0, 0.0, 1.0)
            };
            [
                ((ux * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
                ((uy * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
                ((uz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
                255,
            ]
        } else {
            [
                (acc[0] / count).round().clamp(0.0, 255.0) as u8,
                (acc[1] / count).round().clamp(0.0, 255.0) as u8,
                (acc[2] / count).round().clamp(0.0, 255.0) as u8,
                (acc[3] / count).round().clamp(0.0, 255.0) as u8,
            ]
        }
    })
}

pub fn resize_rgba_box_srgb(src: &RgbaImage, dst_w: u32, dst_h: u32) -> RgbaImage {
    let lut: [f64; 256] = std::array::from_fn(|i| srgb_u8_to_linear(i as u8));
    box_downsample_rgba(src, dst_w, dst_h, |src_raw, src_w, x0, x1, y0, y1| {
        let mut acc = [0.0f64; 4];
        let mut count = 0.0f64;
        for sy in y0..y1 {
            let row_off = (sy as usize) * (src_w as usize) * 4;
            for sx in x0..x1 {
                let off = row_off + (sx as usize) * 4;
                acc[0] += lut[src_raw[off] as usize];
                acc[1] += lut[src_raw[off + 1] as usize];
                acc[2] += lut[src_raw[off + 2] as usize];
                acc[3] += f64::from(src_raw[off + 3]);
                count += 1.0;
            }
        }
        [
            linear_to_srgb_u8((acc[0] / count) as f32),
            linear_to_srgb_u8((acc[1] / count) as f32),
            linear_to_srgb_u8((acc[2] / count) as f32),
            (acc[3] / count).round().clamp(0.0, 255.0) as u8,
        ]
    })
}

pub(crate) fn try_fold_near_constant_4x4(
    rgba: &RgbaImage,
    is_normal: bool,
    tol_cfg: u8,
) -> Option<RgbaImage> {
    if tol_cfg == 0 {
        return None;
    }
    let (w, h) = rgba.dimensions();
    if w <= 4 && h <= 4 {
        return None;
    }
    let tol = if is_normal { tol_cfg.min(1) } else { tol_cfg };
    let mut min_c = [u8::MAX; 4];
    let mut max_c = [0u8; 4];
    let mut sum_c = [0u64; 4];
    let mut count = 0u64;
    for px in rgba.as_raw().as_chunks::<4>().0 {
        for c in 0..4 {
            let v = px[c];
            if v < min_c[c] {
                min_c[c] = v;
            }
            if v > max_c[c] {
                max_c[c] = v;
            }
            sum_c[c] += u64::from(v);
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    for c in 0..4 {
        if max_c[c].saturating_sub(min_c[c]) > tol {
            return None;
        }
    }
    let mut avg = [
        ((sum_c[0] + count / 2) / count) as u8,
        ((sum_c[1] + count / 2) / count) as u8,
        ((sum_c[2] + count / 2) / count) as u8,
        ((sum_c[3] + count / 2) / count) as u8,
    ];
    if is_normal {
        let nx = (f32::from(avg[0]) / 255.0) * 2.0 - 1.0;
        let ny = (f32::from(avg[1]) / 255.0) * 2.0 - 1.0;
        let nz = (f32::from(avg[2]) / 255.0) * 2.0 - 1.0;
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        let (ux, uy, uz) = if len > 1.0e-5 {
            (nx / len, ny / len, nz / len)
        } else {
            (0.0, 0.0, 1.0)
        };
        avg[0] = ((ux * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        avg[1] = ((uy * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        avg[2] = ((uz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        avg[3] = 255;
    }
    Some(RgbaImage::from_pixel(4, 4, Rgba(avg)))
}

pub fn downscale_rgba_box_max_res(src: &RgbaImage, max_res: u32, is_normal: bool) -> RgbaImage {
    let (w, h) = src.dimensions();
    let cap = max_res.max(1);
    let longest = w.max(h);
    if longest <= cap {
        return src.clone();
    }
    let scale = (cap as f64) / (longest as f64);
    let dst_w = ((w as f64) * scale).round().max(1.0) as u32;
    let dst_h = ((h as f64) * scale).round().max(1.0) as u32;
    resize_rgba_box(src, dst_w, dst_h, is_normal)
}

pub fn flip_normal_green_dx(normal_gl: &RgbaImage) -> RgbaImage {
    let (w, h) = normal_gl.dimensions();
    let src = normal_gl.as_raw();
    let mut dst = vec![0u8; src.len()];
    dst.par_chunks_exact_mut(4)
        .zip(src.par_chunks_exact(4))
        .for_each(|(out, inp)| {
            out[0] = inp[0];
            out[1] = 255u8.saturating_sub(inp[1]);
            out[2] = inp[2];
            out[3] = 255;
        });
    RgbaImage::from_raw(w, h, dst).unwrap_or_else(|| solid_rgba(w, h, [128, 128, 255, 255]))
}

pub fn pack_ue5_orm_image(ao: &RgbaImage, orm: &RgbaImage) -> RgbaImage {
    let (w, h) = orm.dimensions();
    let ao_fit = resize_rgba_box(ao, w, h, false);
    let src_orm = orm.as_raw();
    let src_ao = ao_fit.as_raw();
    let mut dst = vec![0u8; src_orm.len()];
    dst.par_chunks_exact_mut(4)
        .zip(src_orm.par_chunks_exact(4))
        .zip(src_ao.par_chunks_exact(4))
        .for_each(|((out, o_px), a_px)| {
            out[0] = a_px[0];
            out[1] = o_px[1];
            out[2] = o_px[2];
            out[3] = 255;
        });
    RgbaImage::from_raw(w, h, dst).unwrap_or_else(|| solid_rgba(w, h, [255, 128, 0, 255]))
}

pub fn pack_unity_urp_metallic_smoothness(orm: &RgbaImage) -> RgbaImage {
    let (w, h) = orm.dimensions();
    let src = orm.as_raw();
    let mut dst = vec![0u8; src.len()];
    dst.par_chunks_exact_mut(4)
        .zip(src.par_chunks_exact(4))
        .for_each(|(out, px)| {
            let metallic = px[2];
            let smoothness = 255u8.saturating_sub(px[1]);
            out[0] = metallic;
            out[1] = metallic;
            out[2] = metallic;
            out[3] = smoothness;
        });
    RgbaImage::from_raw(w, h, dst).unwrap_or_else(|| solid_rgba(w, h, [0, 0, 0, 128]))
}

pub fn pack_unity_hdrp_mask_map(ao: &RgbaImage, orm: &RgbaImage) -> RgbaImage {
    let (w, h) = orm.dimensions();
    let ao_fit = resize_rgba_box(ao, w, h, false);
    let src_orm = orm.as_raw();
    let src_ao = ao_fit.as_raw();
    let mut dst = vec![0u8; src_orm.len()];
    dst.par_chunks_exact_mut(4)
        .zip(src_orm.par_chunks_exact(4))
        .zip(src_ao.par_chunks_exact(4))
        .for_each(|((out, o_px), a_px)| {
            out[0] = o_px[2];
            out[1] = a_px[0];
            out[2] = 0;
            out[3] = 255u8.saturating_sub(o_px[1]);
        });
    RgbaImage::from_raw(w, h, dst).unwrap_or_else(|| solid_rgba(w, h, [0, 255, 0, 128]))
}

pub fn extract_grayscale_channel(img: &RgbaImage, channel_idx: usize) -> RgbaImage {
    let (w, h) = img.dimensions();
    let ch = channel_idx.min(3);
    let src = img.as_raw();
    let mut dst = vec![0u8; src.len()];
    dst.par_chunks_exact_mut(4)
        .zip(src.par_chunks_exact(4))
        .for_each(|(out, px)| {
            let v = px[ch];
            out[0] = v;
            out[1] = v;
            out[2] = v;
            out[3] = 255;
        });
    RgbaImage::from_raw(w, h, dst).unwrap_or_else(|| solid_rgba(w, h, [255; 4]))
}

pub(crate) fn extract_emissive_luma_mask(emissive: &RgbaImage) -> RgbaImage {
    let (w, h) = emissive.dimensions();
    let src = emissive.as_raw();
    let mut dst = vec![0u8; src.len()];
    dst.par_chunks_exact_mut(4)
        .zip(src.par_chunks_exact(4))
        .for_each(|(out, px)| {
            let luma = (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32)
                .round()
                .clamp(0.0, 255.0) as u8;
            out[0] = luma;
            out[1] = luma;
            out[2] = luma;
            out[3] = 255;
        });
    RgbaImage::from_raw(w, h, dst).unwrap_or_else(|| solid_rgba(w, h, [0, 0, 0, 255]))
}
