use gltf::image::{Data as ImageData, Format as GltfFormat};

#[derive(Debug, Clone)]
pub struct CpuTexture {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

pub fn image_data_to_rgba8(img: &ImageData) -> CpuTexture {
    let pixel_count = (img.width as usize) * (img.height as usize);
    let mut rgba8 = vec![255u8; pixel_count * 4];
    match img.format {
        GltfFormat::R8G8B8A8 => {
            let n = rgba8.len().min(img.pixels.len());
            rgba8[..n].copy_from_slice(&img.pixels[..n]);
        }
        GltfFormat::R8G8B8 => {
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.as_chunks::<3>().0) {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = 255;
            }
        }
        GltfFormat::R8G8 => {
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.as_chunks::<2>().0) {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = 0;
                dst[3] = 255;
            }
        }
        GltfFormat::R8 => {
            for (dst, &src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.iter()) {
                dst[0] = src;
                dst[1] = src;
                dst[2] = src;
                dst[3] = 255;
            }
        }
        GltfFormat::R16G16B16A16 => {
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.as_chunks::<8>().0) {
                dst[0] = src[1];
                dst[1] = src[3];
                dst[2] = src[5];
                dst[3] = src[7];
            }
        }
        GltfFormat::R16G16B16 => {
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.as_chunks::<6>().0) {
                dst[0] = src[1];
                dst[1] = src[3];
                dst[2] = src[5];
                dst[3] = 255;
            }
        }
        GltfFormat::R16G16 => {
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.as_chunks::<4>().0) {
                dst[0] = src[1];
                dst[1] = src[3];
                dst[2] = 0;
                dst[3] = 255;
            }
        }
        GltfFormat::R16 => {
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(img.pixels.as_chunks::<2>().0) {
                dst[0] = src[1];
                dst[1] = src[1];
                dst[2] = src[1];
                dst[3] = 255;
            }
        }
        GltfFormat::R32G32B32FLOAT => {
            let floats: &[f32] = bytemuck::cast_slice(&img.pixels);
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(floats.as_chunks::<3>().0) {
                dst[0] = (src[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[1] = (src[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[2] = (src[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[3] = 255;
            }
        }
        GltfFormat::R32G32B32A32FLOAT => {
            let floats: &[f32] = bytemuck::cast_slice(&img.pixels);
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(floats.as_chunks::<4>().0) {
                dst[0] = (src[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[1] = (src[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[2] = (src[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[3] = (src[3].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    CpuTexture {
        width: img.width,
        height: img.height,
        rgba8,
    }
}

pub fn combine_orm_textures(
    mr: Option<&CpuTexture>,
    occ: Option<&CpuTexture>,
) -> Option<CpuTexture> {
    match (mr, occ) {
        (None, None) => None,
        (Some(m), None) => {
            let mut rgba8 = m.rgba8.clone();
            for px in rgba8.as_chunks_mut::<4>().0 {
                px[0] = 255;
                px[3] = 255;
            }
            Some(CpuTexture { width: m.width, height: m.height, rgba8 })
        }
        (None, Some(o)) => {
            let mut rgba8 = vec![255u8; (o.width as usize) * (o.height as usize) * 4];
            for (dst, src) in rgba8.as_chunks_mut::<4>().0.iter_mut().zip(o.rgba8.as_chunks::<4>().0) {
                dst[0] = src[0];
            }
            Some(CpuTexture { width: o.width, height: o.height, rgba8 })
        }
        (Some(m), Some(o)) => {
            let mut rgba8 = m.rgba8.clone();
            for y in 0..m.height {
                let oy = ((y as u64) * (o.height as u64) / (m.height.max(1) as u64))
                    .min(o.height.saturating_sub(1) as u64) as usize;
                for x in 0..m.width {
                    let ox = ((x as u64) * (o.width as u64) / (m.width.max(1) as u64))
                        .min(o.width.saturating_sub(1) as u64) as usize;
                    let mi = ((y as usize) * (m.width as usize) + (x as usize)) * 4;
                    let oi = (oy * (o.width as usize) + ox) * 4;
                    rgba8[mi] = o.rgba8[oi];
                    rgba8[mi + 3] = 255;
                }
            }
            Some(CpuTexture { width: m.width, height: m.height, rgba8 })
        }
    }
}
