use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Instant;

use rayon::prelude::*;
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, ConditionedSubmeshData, EncodedMaterialTextures,
    MaterialAlphaMode, MaterialRendererPath, RawBakedAovBuffers, T2aError, T2aResult,
};

use crate::ao::{AoBakeOptions, GpuAoBaker};
use crate::bvh::{rasterize_uv_geometry, LinearBvh};
use crate::color::{
    compute_coverage_ratio, compute_max_rgb, encode_linear_rgba_to_u8, encode_rgba8_png,
    fold_uniform_rgba8_4x4,
};
use crate::device::GpuContext;
pub use crate::finalize_meta::build_material_bake_ir;
use crate::finalize_meta::{
    channel_uses_srgb_rgb, extra_channel_force_opaque, make_descriptor,
};
use crate::jfa::JfaDilator;
pub use crate::ssaa::{GpuSsaaDownsampler, SsaaDispatchDesc};

#[derive(Debug, Clone)]
pub struct MaterialFinalizeOptions {
    pub bake_ao: bool,
    pub ao_options: AoBakeOptions,
    pub include_coverage_map: bool,
    pub include_empty_emissive: bool,
    pub uri_prefix: String,
}

impl Default for MaterialFinalizeOptions {
    fn default() -> Self {
        Self {
            bake_ao: false,
            ao_options: AoBakeOptions::default(),
            include_coverage_map: false,
            include_empty_emissive: false,
            uri_prefix: "textures".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FinalizedMaterialOutput {
    pub encoded: EncodedMaterialTextures,
    pub jfa_passes: u32,
    pub jfa_duration_ms: f64,
    pub ao_duration_ms: f64,
    pub bake_duration_ms: f64,
}

pub struct MaterialFinalizer {
    pub jfa: JfaDilator,
    pub ao: GpuAoBaker,
    pub ssaa: GpuSsaaDownsampler,
}

fn make_storage_rw_buf(ctx: &GpuContext, label: &str, bytes: u64) -> wgpu::Buffer {
    ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn make_out_buf(ctx: &GpuContext, label: &str, bytes: u64) -> wgpu::Buffer {
    ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

impl MaterialFinalizer {
    pub fn new(ctx: &GpuContext) -> Self {
        Self {
            jfa: JfaDilator::new(ctx),
            ao: GpuAoBaker::new(ctx),
            ssaa: GpuSsaaDownsampler::new(ctx),
        }
    }

    pub fn finalize_material(
        &self,
        ctx: &GpuContext,
        raw: &RawBakedAovBuffers,
        submeshes: Option<&[&ConditionedSubmeshData]>,
        occluder_bvh: Option<&LinearBvh>,
        opts: &MaterialFinalizeOptions,
    ) -> T2aResult<FinalizedMaterialOutput> {
        let meta = &raw.meta;
        let (bake_w, bake_h, out_w, out_h) = (meta.bake_width, meta.bake_height, meta.width, meta.height);
        let expected = (bake_w as usize) * (bake_h as usize) * 4;
        if raw.base_color.len() != expected
            || raw.normal.len() != expected
            || raw.orm.len() != expected
            || raw.emissive.len() != expected
            || raw.coverage.len() != expected
            || raw.extra_channels.values().any(|b| b.len() != expected)
        {
            return Err(T2aError::Gpu(format!(
                "raw AOV buffer lengths do not match {bake_w}x{bake_h}x4 ({expected})"
            )));
        }
        let factor = if meta.downsampled || (bake_w == out_w && bake_h == out_h) {
            1u32
        } else if out_w > 0
            && out_h > 0
            && bake_w.is_multiple_of(out_w)
            && bake_h.is_multiple_of(out_h)
            && bake_w / out_w == bake_h / out_h
        {
            bake_w / out_w
        } else {
            return Err(T2aError::Gpu(format!(
                "incompatible bake {bake_w}x{bake_h} and output {out_w}x{out_h}"
            )));
        };

        let coverage_ratio = compute_coverage_ratio(&raw.coverage);
        // WHY(spec): glTF 2.0 §3.8.3.1 places UV (0,0) at image top-left, so flip when top-left origin.
        let flip_y = !meta.origin_bottom_left;
        let in_bytes = (expected * std::mem::size_of::<f32>()) as u64;
        let out_floats = (out_w as usize) * (out_h as usize) * 4;
        let out_bytes = (out_floats * std::mem::size_of::<f32>()) as u64;
        let lin_desc = SsaaDispatchDesc { in_width: bake_w, in_height: bake_h, factor, is_normal: false, flip_y };
        let norm_desc = SsaaDispatchDesc { is_normal: true, ..lin_desc };

        // WHY(invariant): Reuse `in_buf` and `out_buf` across all channels via queue.write_buffer to cap peak VRAM.
        let in_buf = make_storage_rw_buf(ctx, "t2a-fin-chan-in", in_bytes);
        let out_buf = make_out_buf(ctx, "t2a-fin-chan-out", out_bytes);

        let need_jfa = !meta.jfa_applied || meta.jfa_passes == 0 || opts.bake_ao;
        let mut cov_f = None;
        let (seed_field, jfa_passes, jfa_duration_ms) = if need_jfa || opts.include_coverage_map {
            ctx.queue.write_buffer(&in_buf, 0, bytemuck::cast_slice(&raw.coverage));
            let res = if need_jfa {
                let jfa_start = Instant::now();
                let (seed, passes) = self.jfa.build_seed_field(ctx, bake_w, bake_h, &in_buf)?;
                (Some(seed), passes, jfa_start.elapsed().as_secs_f64() * 1000.0)
            } else {
                (None, meta.jfa_passes, meta.jfa_duration_ms)
            };
            if opts.include_coverage_map {
                let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("t2a-fin-cov-ssaa-enc"),
                });
                self.ssaa.encode_downsample(ctx, &mut enc, &in_buf, &out_buf, lin_desc)?;
                ctx.queue.submit(std::iter::once(enc.finish()));
                cov_f = Some(ctx.read_buffer_f32(&out_buf, out_floats)?);
            }
            res
        } else {
            (None, meta.jfa_passes, meta.jfa_duration_ms)
        };

        let mut jfa_total_ms = jfa_duration_ms;
        let mut ao_duration_ms = meta.ao_duration_ms;
        let finalize_channel = |data: &[f32], desc: SsaaDispatchDesc, run_ao: bool, jfa_ms: &mut f64, ao_ms: &mut f64| -> T2aResult<Vec<f32>> {
            ctx.queue.write_buffer(&in_buf, 0, bytemuck::cast_slice(data));
            if run_ao {
                if let (Some(subs), Some(bvh)) = (submeshes, occluder_bvh) {
                    let ao_start = Instant::now();
                    let uv_geom = rasterize_uv_geometry(subs, bake_w, bake_h, meta.origin_bottom_left);
                    let mut ao_enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("t2a-fin-ao-enc"),
                    });
                    self.ao.encode_ao_pass(ctx, &mut ao_enc, &uv_geom, bvh, &in_buf, &opts.ao_options)?;
                    let sub_idx = ctx.queue.submit(std::iter::once(ao_enc.finish()));
                    ctx.device
                        .poll(wgpu::PollType::Wait { submission_index: Some(sub_idx), timeout: None })
                        .map_err(|err| T2aError::Gpu(format!("AO pass poll failed: {err:?}")))?;
                    *ao_ms = ao_start.elapsed().as_secs_f64() * 1000.0;
                }
            }
            let jfa_t0 = Instant::now();
            if let Some(seed) = &seed_field {
                self.jfa.finalize_channel_striped(ctx, bake_w, bake_h, seed, &in_buf, desc.is_normal)?;
                *jfa_ms += jfa_t0.elapsed().as_secs_f64() * 1000.0;
            }
            let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("t2a-fin-ssaa-enc"),
            });
            self.ssaa.encode_downsample(ctx, &mut enc, &in_buf, &out_buf, desc)?;
            ctx.queue.submit(std::iter::once(enc.finish()));
            ctx.read_buffer_f32(&out_buf, out_floats)
        };

        let base_f = finalize_channel(&raw.base_color, lin_desc, false, &mut jfa_total_ms, &mut ao_duration_ms)?;
        let norm_f = finalize_channel(&raw.normal, norm_desc, false, &mut jfa_total_ms, &mut ao_duration_ms)?;
        let orm_f = finalize_channel(&raw.orm, lin_desc, opts.bake_ao, &mut jfa_total_ms, &mut ao_duration_ms)?;
        let emit_f = finalize_channel(&raw.emissive, lin_desc, false, &mut jfa_total_ms, &mut ao_duration_ms)?;
        let mut extra_f = Vec::with_capacity(raw.extra_channels.len());
        for (&k, data) in &raw.extra_channels {
            let desc = if k == BakeChannelKind::ClearcoatNormal { norm_desc } else { lin_desc };
            extra_f.push((k, finalize_channel(data, desc, false, &mut jfa_total_ms, &mut ao_duration_ms)?));
        }
        let jfa_duration_ms = jfa_total_ms;
        if let Some(seed) = seed_field {
            seed.destroy();
        }
        in_buf.destroy();
        out_buf.destroy();
        let _ = ctx.device.poll(wgpu::PollType::Poll);

        let is_unlit = meta.renderer_path == MaterialRendererPath::Unlit
            || meta.pbr.extensions.unlit == Some(true);
        let synthetic_ao_baked = !is_unlit
            && !meta.has_source_ao
            && opts.bake_ao
            && submeshes.is_some()
            && occluder_bvh.is_some();
        let force_opaque = meta.pbr.alpha_mode == MaterialAlphaMode::Opaque;
        let max_emissive_channel = compute_max_rgb(&emit_f);
        let has_emissive = max_emissive_channel > 1e-4;
        let emissive_scale = max_emissive_channel.max(1.0);
        let emissive_strength = if max_emissive_channel > 1.0 {
            max_emissive_channel
        } else {
            meta.pbr.extensions.emissive_strength.unwrap_or(1.0)
        };

        let base_kind = if is_unlit { BakeChannelKind::Unlit } else { BakeChannelKind::BaseColor };
        let mut jobs: Vec<(BakeChannelKind, &[f32], bool, f32, bool)> = vec![(
            base_kind,
            base_f.as_slice(),
            !meta.base_color_is_srgb,
            1.0,
            force_opaque,
        )];
        if !is_unlit {
            jobs.push((BakeChannelKind::Normal, norm_f.as_slice(), false, 1.0, true));
            jobs.push((BakeChannelKind::Orm, orm_f.as_slice(), false, 1.0, true));
        }
        if has_emissive || opts.include_empty_emissive {
            jobs.push((BakeChannelKind::Emissive, emit_f.as_slice(), true, emissive_scale, true));
        }
        if let Some(ref cov_data) = cov_f {
            jobs.push((BakeChannelKind::Coverage, cov_data.as_slice(), false, 1.0, false));
        }
        for &(kind, ref data) in &extra_f {
            jobs.push((
                kind,
                data.as_slice(),
                channel_uses_srgb_rgb(kind),
                1.0,
                extra_channel_force_opaque(kind),
            ));
        }
        let encoded_channels = jobs
            .into_par_iter()
            .map(|(kind, floats, srgb, scale, opaque)| -> T2aResult<_> {
                let rgba = encode_linear_rgba_to_u8(floats, srgb, scale, opaque);
                let (enc_rgba, enc_w, enc_h) = match fold_uniform_rgba8_4x4(&rgba, out_w, out_h) {
                    Some((folded, fw, fh)) => (Cow::Owned(folded), fw, fh),
                    None => (Cow::Borrowed(rgba.as_slice()), out_w, out_h),
                };
                let png = encode_rgba8_png(&enc_rgba, enc_w, enc_h)?;
                let desc = make_descriptor(
                    &meta.material_id,
                    &opts.uri_prefix,
                    kind,
                    enc_w,
                    enc_h,
                    meta.ssaa_factor,
                    &png,
                );
                Ok((kind, desc, png))
            })
            .collect::<T2aResult<Vec<_>>>()?;

        let mut textures_by_channel = BTreeMap::new();
        let mut channels = Vec::with_capacity(encoded_channels.len());
        for (kind, desc, png) in encoded_channels {
            channels.push(desc);
            textures_by_channel.insert(kind, png);
        }

        let mut extensions = meta.pbr.extensions.clone();
        if has_emissive && emissive_strength > 1.000_1 {
            extensions.emissive_strength = Some(emissive_strength);
        }

        let material_ir = BakedMaterialIr {
            id: meta.material_id.clone(),
            name: meta.material_name.clone(),
            source_material_type: meta.source_material_type.clone(),
            renderer_path: meta.renderer_path,
            alpha_mode: meta.pbr.alpha_mode,
            alpha_cutoff: meta.pbr.alpha_cutoff,
            double_sided: meta.pbr.double_sided,
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            metallic_factor: if is_unlit { 0.0 } else { 1.0 },
            roughness_factor: 1.0,
            emissive_factor: if has_emissive || opts.include_empty_emissive { [1.0, 1.0, 1.0] } else { [0.0, 0.0, 0.0] },
            extensions,
            channels,
            uses_vertex_colors: meta.pbr.uses_vertex_colors,
            uses_source_uv_transform: meta.pbr.uses_source_uv_transform,
            uses_world_space_shading: meta.pbr.uses_world_space_shading,
            synthetic_ao_baked,
            diagnostics: meta.pbr.diagnostics.clone(),
        };

        Ok(FinalizedMaterialOutput {
            encoded: EncodedMaterialTextures {
                material_ir,
                textures_by_channel,
                max_emissive_channel,
                emissive_strength,
                coverage_ratio,
                dispersion: meta.pbr.dispersion,
            },
            jfa_passes,
            jfa_duration_ms,
            ao_duration_ms,
            bake_duration_ms: meta.bake_duration_ms,
        })
    }
}
