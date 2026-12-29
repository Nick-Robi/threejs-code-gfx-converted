use image::{ImageEncoder, RgbaImage};
use rayon::prelude::*;
use t2a_types::{
    BakeChannelKind, ConditionedSubmeshData, EncodedMaterialTextures, MotionClip, PartMotion,
    T2aError, T2aResult,
};

use crate::pixel_ops::{linear_to_srgb_u8, srgb_u8_to_linear};

#[path = "surface_bounds.rs"]
pub(crate) mod bounds;

type Rgb = [f32; 3];

fn factor(
    track: &mut PartMotion,
    width: usize,
    times: &[f32],
    looped: bool,
) -> T2aResult<Vec<f32>> {
    let valid = |v: &[f32]| v.len() == width && v.iter().all(|c| c.is_finite() && *c >= 0.);
    if !valid(&track.rest_colors) || !track.colors.iter().all(|v| valid(v)) {
        return Err(T2aError::Export("invalid linear surface samples".into()));
    }
    for sample in track
        .colors
        .iter_mut()
        .chain(std::iter::once(&mut track.rest_colors))
    {
        for c in sample {
            *c = c.min(1.);
        }
    }
    let (floors, peaks) = bounds::ranges(&track.colors, &track.rest_colors, times, looped)?;
    // WHY(invariant): `normalize` needs bounds for the resting pose and the full interpolated trajectory to keep colors in range.
    let normalize = |i: usize, x: f32| {
        if peaks[i] > floors[i] {
            (x - floors[i]) / (peaks[i] - floors[i])
        } else {
            1.
        }
    };
    for (i, rest) in track.rest_colors.iter_mut().enumerate() {
        *rest = normalize(i, *rest);
    }
    for key in &mut track.colors {
        for (i, c) in key.iter_mut().enumerate() {
            *c = normalize(i, *c) - track.rest_colors[i];
        }
    }
    Ok(peaks)
}

#[derive(Clone, Copy, Default)]
struct Gain {
    rest: Rgb,
    peak: Rgb,
}

fn bary(values: [Rgb; 3], w: Rgb) -> Rgb {
    std::array::from_fn(|i| values[0][i] * w[0] + values[1][i] * w[1] + values[2][i] * w[2])
}

fn triangle(
    size: [usize; 2],
    pixels: &mut [Gain],
    uv: [[f32; 2]; 3],
    rest: [Rgb; 3],
    peak: [Rgb; 3],
) {
    let [width, height] = size;
    let [a, b, c] = uv.map(|[u, v]| [u * width as f32 - 0.5, v * height as f32 - 0.5]);
    let bx = b[0] - a[0];
    let by = b[1] - a[1];
    let cx = c[0] - a[0];
    let cy = c[1] - a[1];
    let det = bx * cy - cx * by;
    if det.abs() < 1e-10 {
        return;
    }
    let range = |k: usize, n| {
        ((a[k].min(b[k]).min(c[k])).ceil() as usize)
            ..(((a[k].max(b[k]).max(c[k])).floor() as usize)
                .saturating_add(1)
                .min(n))
    };
    for y in range(1, height) {
        let dy = y as f32 - a[1];
        for x in range(0, width) {
            let dx = x as f32 - a[0];
            let s = (dx * cy - dy * cx) / det;
            let t = (bx * dy - by * dx) / det;
            let w = [1. - s - t, s, t];
            if w.iter().all(|v| *v >= -1e-5) {
                pixels[y * width + x] = Gain {
                    rest: bary(rest, w),
                    peak: bary(peak, w),
                };
            }
        }
    }
}

fn mapped_gain(
    uv: &[f32],
    indices: &[u32],
    rest: &[f32],
    peak: &[f32],
    size: [usize; 2],
    buffer: &mut [Gain],
) -> T2aResult<()> {
    let vertices = rest.len() / 3;
    if uv.len() != vertices * 2
        || !uv.iter().all(|x| x.is_finite())
        || !indices.len().is_multiple_of(3)
        || indices.iter().any(|v| *v as usize >= vertices)
    {
        return Err(T2aError::Export(
            "invalid motion surface atlas mapping".into(),
        ));
    }
    let uv = uv.as_chunks::<2>().0;
    let rest = rest.as_chunks::<3>().0;
    let peak = peak.as_chunks::<3>().0;
    for tri in indices.as_chunks::<3>().0 {
        triangle(
            size,
            buffer,
            tri.map(|i| uv[i as usize]),
            tri.map(|i| rest[i as usize]),
            tri.map(|i| peak[i as usize]),
        );
    }
    Ok(())
}

fn compensate(img: &mut RgbaImage, gains: &[Gain]) {
    let lut: [f32; 256] = std::array::from_fn(|i| srgb_u8_to_linear(i as u8) as f32);
    let width = img.width() as usize;
    img.as_mut()
        .par_chunks_exact_mut(4)
        .enumerate()
        .for_each(|(i, px)| {
            let mut g = gains[i];
            if g.rest[0] < 0. {
                let x = i % width;
                let neigh = [
                    i.wrapping_sub(width),
                    i + width,
                    if x > 0 { i - 1 } else { i },
                    if x + 1 < width { i + 1 } else { i },
                ];
                let Some(found) = neigh
                    .into_iter()
                    .filter_map(|n| gains.get(n))
                    .find(|v| v.rest[0] >= 0.)
                else {
                    return;
                };
                g = *found;
            }
            for c in 0..3 {
                let v = lut[px[c] as usize];
                let gain = g.rest[c];
                let quantized_black = v == 0. && gain * g.peak[c] < 0.5 / (255. * 12.92);
                let value = if gain > 0. && !quantized_black {
                    v / gain
                } else {
                    g.peak[c]
                };
                px[c] = linear_to_srgb_u8(value);
            }
        });
}

fn near_cutout(img: &RgbaImage) -> bool {
    let (mut count, mut solid, mut error) = (0u64, 0u64, 0u64);
    for a in img.pixels().map(|p| p[3]).filter(|a| *a > 2) {
        count += 1;
        solid += u64::from(a >= 250);
        error += u64::from(a.min(255 - a));
    }
    count > 0 && solid * 10 > count * 7 && error * 25 < count * 255
}

fn encode(img: &RgbaImage) -> T2aResult<Vec<u8>> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| T2aError::Export(format!("motion atlas PNG: {e}")))?;
    Ok(bytes)
}

pub fn factor_surfaces(
    clip: &mut MotionClip,
    meshes: &[ConditionedSubmeshData],
    materials: &mut [EncodedMaterialTextures],
) -> T2aResult<()> {
    let mut pending = clip
        .parts
        .iter()
        .filter(|(_, p)| !p.colors.is_empty())
        .map(|(id, _)| id.clone())
        .collect::<std::collections::BTreeSet<_>>();
    for mat in materials {
        let id = &mat.material_ir.id;
        let parts: Vec<_> = meshes
            .iter()
            .filter(|s| s.material_id == *id && pending.contains(&s.id))
            .collect();
        if parts.is_empty() {
            continue;
        }
        let kind = BakeChannelKind::Unlit;
        let png = mat.textures_by_channel.get_mut(&kind).ok_or_else(|| {
            T2aError::Export(format!(
                "surface animation needs baked unlit atlas for {id}"
            ))
        })?;
        let desc = mat
            .material_ir
            .channels
            .iter_mut()
            .find(|c| c.channel == kind)
            .ok_or_else(|| T2aError::Export(format!("missing unlit atlas descriptor for {id}")))?;
        let mut img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .map_err(|e| T2aError::Export(format!("motion atlas decode: {e}")))?
            .into_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        if img.dimensions() != (desc.width, desc.height) || size[0] == 0 || size[1] == 0 {
            return Err(T2aError::Export(format!(
                "invalid surface atlas dimensions for {id}"
            )));
        }
        let mut atlas = vec![
            Gain {
                rest: [-1.; 3],
                peak: [0.; 3]
            };
            size[0] * size[1]
        ];
        // WHY(compat): glTF BLEND loses source depth writes, so `near_cutout` limits depth-tested masks to nearly binary coverage.
        if mat.material_ir.alpha_mode == t2a_types::MaterialAlphaMode::Blend
            && parts.iter().all(|s| clip.parts[&s.id].surface_depth_write)
            && near_cutout(&img)
        {
            mat.material_ir.alpha_mode = t2a_types::MaterialAlphaMode::Mask;
            mat.material_ir.alpha_cutoff = 0.5;
        }
        for mesh in parts {
            if !pending.remove(&mesh.id) {
                return Err(T2aError::Export("duplicate animated surface".into()));
            }
            let track = clip
                .parts
                .get_mut(&mesh.id)
                .ok_or_else(|| T2aError::Export("missing color track".into()))?;
            let peaks = factor(track, mesh.positions.len(), &clip.times, clip.looped)?;
            mapped_gain(
                &mesh.bake_uvs,
                &mesh.indices,
                &track.rest_colors,
                &peaks,
                size,
                &mut atlas,
            )?;
        }
        compensate(&mut img, &atlas);
        *png = encode(&img)?;
        desc.sha256 = t2a_ir::sha256_hex(png);
    }
    if !pending.is_empty() {
        return Err(T2aError::Export("unmapped animated surface".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn translucent_fabric_retains_blending_and_binary_edges_can_write_depth() {
        let mut img = RgbaImage::from_pixel(32, 32, Rgba([255, 255, 255, 255]));
        img.put_pixel(0, 0, Rgba([255, 255, 255, 81]));
        assert!(near_cutout(&img));
        assert!(!near_cutout(&RgbaImage::from_pixel(
            16,
            16,
            Rgba([20, 30, 40, 160])
        )));
        assert!(!near_cutout(&RgbaImage::new(16, 16)));
    }

    #[test]
    fn bright_and_quantized_black_keys_use_the_texture_range() {
        let mut p = PartMotion {
            rest_colors: vec![0.5, 0.00012, 0.],
            colors: vec![vec![0.5, 0.00012, 0.], vec![4., 0.8, 0.]],
            ..Default::default()
        };
        let peaks = factor(&mut p, 3, &[0., 1.], false).unwrap();
        assert_eq!(peaks, [1., 0.8, 0.]);
        let mut img = RgbaImage::from_pixel(1, 1, Rgba([188, 0, 0, 255]));
        compensate(
            &mut img,
            &[Gain {
                rest: p.rest_colors.try_into().unwrap(),
                peak: peaks.try_into().unwrap(),
            }],
        );
        assert_eq!(img[(0, 0)].0, [255, linear_to_srgb_u8(0.8), 0, 255]);
    }

    #[test]
    fn peak_texture_and_color_targets_reconstruct_the_original_radiance() {
        let mut part = PartMotion {
            rest_colors: vec![0., 0.2, 0.6],
            colors: vec![vec![0., 0.2, 0.6], vec![0.9, 0.8, 0.1]],
            ..Default::default()
        };
        let expected = part.colors.clone();
        let peaks = factor(&mut part, 3, &[0., 1.], false).unwrap();
        assert_eq!(peaks, [0.9, 0.8, 0.6]);
        let mut img = RgbaImage::from_pixel(
            2,
            2,
            Rgba([0, linear_to_srgb_u8(0.2), linear_to_srgb_u8(0.6), 79]),
        );
        let mut atlas = vec![
            Gain {
                rest: [-1.; 3],
                peak: [0.; 3]
            };
            4
        ];
        mapped_gain(
            &[0., 0., 0., 1., 1., 0., 1., 1.],
            &[0, 1, 2, 3, 1, 2],
            &part.rest_colors.repeat(4),
            &peaks.repeat(4),
            [2, 2],
            &mut atlas,
        )
        .unwrap();
        compensate(&mut img, &atlas);
        for pixel in img.pixels() {
            assert_eq!(pixel[3], 79);
            for (key, source) in part.colors.iter().zip(&expected) {
                for c in 0..3 {
                    let linear = srgb_u8_to_linear(pixel[c]) as f32;
                    let actual = linear * (part.rest_colors[c] + key[c]);
                    assert!((source[c] - actual).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn invalid_samples_and_out_of_range_uv_indices_are_rejected() {
        let mut p = PartMotion {
            rest_colors: vec![0.; 3],
            colors: vec![vec![f32::NAN; 3]],
            ..Default::default()
        };
        assert!(factor(&mut p, 3, &[0., 1.], false).is_err());
        assert!(mapped_gain(
            &[0.; 6],
            &[0, 1, 3],
            &[1.; 9],
            &[1.; 9],
            [1, 1],
            &mut [Gain::default()]
        )
        .is_err());
    }
}
