use super::{GpuContext, OrbitCamera, T2aError, T2aResult, ViewportRenderParams, ViewportRenderer};

fn is_bgra(format: wgpu::TextureFormat) -> T2aResult<bool> {
    match format {
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => Ok(false),
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => Ok(true),
        _ => Err(T2aError::Gpu(format!("unsupported RGBA8 readback format: {format:?}"))),
    }
}

fn unpack_rows(bytes: &[u8], row_bytes: usize, stride: usize, bgra: bool) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(bytes.len() / stride * row_bytes);
    for row in bytes.chunks_exact(stride) {
        rgba.extend_from_slice(&row[..row_bytes]);
    }
    if bgra {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    rgba
}

impl ViewportRenderer {
    pub fn render_offscreen_rgba8(
        &mut self,
        ctx: &GpuContext,
        width: u32,
        height: u32,
        camera: &OrbitCamera,
        params: &ViewportRenderParams,
    ) -> T2aResult<Vec<u8>> {
        if width == 0 || height == 0 {
            return Err(T2aError::Gpu("viewport dimensions must be non-zero".to_string()));
        }
        let bgra = is_bgra(self.color_format)?;
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let color_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("t2a-vp-offscreen-color"), size, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: self.color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let unpadded_bpr = width * 4;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let staging_size = (padded_bpr as u64) * (height as u64);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("t2a-vp-offscreen-read"), size: staging_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("t2a-vp-offscreen-enc") });
        self.render_to_view(&mut encoder, &color_view, width, height, camera, params);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &color_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded_bpr), rows_per_image: Some(height) },
            },
            size,
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let padded = ctx.read_buffer_bytes(&staging, staging_size)?;
        Ok(unpack_rows(&padded, unpadded_bpr as usize, padded_bpr as usize, bgra))
    }
}

#[test]
fn readback_strips_padding_and_normalizes_channel_order() {
    use wgpu::TextureFormat::*;
    let bytes = [9, 5, 1, 7, 0, 0, 0, 0, 2, 6, 8, 4, 0, 0, 0, 0];
    for format in [Rgba8Unorm, Rgba8UnormSrgb] {
        assert_eq!(unpack_rows(&bytes, 4, 8, is_bgra(format).unwrap()), [9, 5, 1, 7, 2, 6, 8, 4]);
    }
    for format in [Bgra8Unorm, Bgra8UnormSrgb] {
        assert_eq!(unpack_rows(&bytes, 4, 8, is_bgra(format).unwrap()), [1, 5, 9, 7, 8, 6, 2, 4]);
    }
    assert!(is_bgra(Rgb10a2Unorm).is_err());
}
