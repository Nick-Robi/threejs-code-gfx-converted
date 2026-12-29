use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use t2a_types::{T2aError, T2aResult};
use wgpu::util::DeviceExt;

use crate::device::GpuContext;

const JFA_WGSL: &str = include_str!("shaders/jfa.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct JfaParamsUniform {
    width: u32,
    height: u32,
    step_size: i32,
    y_offset: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JfaResult {
    pub passes: u32,
    pub duration_ms: f64,
}

pub struct JfaChannelsMut<'a> {
    pub base_color: &'a mut [f32],
    pub normal: &'a mut [f32],
    pub orm: &'a mut [f32],
    pub emissive: &'a mut [f32],
    pub coverage: &'a [f32],
}

pub struct JfaGpuBuffers<'a> {
    pub base_color: &'a wgpu::Buffer,
    pub normal: &'a wgpu::Buffer,
    pub orm: &'a wgpu::Buffer,
    pub emissive: &'a wgpu::Buffer,
    pub coverage: &'a wgpu::Buffer,
}

pub struct JfaDilator {
    seed_bgl: wgpu::BindGroupLayout,
    finalize_bgl: wgpu::BindGroupLayout,
    seed_pipeline: wgpu::ComputePipeline,
    step_pipeline: wgpu::ComputePipeline,
    finalize_pipeline: wgpu::ComputePipeline,
    finalize_single_pipeline: wgpu::ComputePipeline,
}

pub fn jfa_step_schedule(width: u32, height: u32) -> Vec<i32> {
    let dim = width.max(height);
    if dim <= 1 {
        return Vec::new();
    }
    let mut step = (dim.next_power_of_two() >> 1).max(1);
    let mut steps = Vec::new();
    while step >= 1 {
        steps.push(step as i32);
        step >>= 1;
    }
    steps
}

pub(crate) fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn make_compute(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    entry: &str,
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn make_jfa_uniform(device: &wgpu::Device, width: u32, height: u32, step_size: i32, y_offset: u32) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("t2a-jfa-params"),
        contents: bytemuck::bytes_of(&JfaParamsUniform {
            width,
            height,
            step_size,
            y_offset,
        }),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn stripe_height(width: u32, height: u32) -> u32 {
    let groups_per_row = width.div_ceil(8).max(1);
    let group_rows = (524_288 / 64 / groups_per_row).max(1);
    (group_rows * 8).min(height)
}

fn dispatch_2d(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipeline: &wgpu::ComputePipeline,
    bg: &wgpu::BindGroup,
    wg_x: u32,
    wg_y: u32,
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some(label),
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bg, &[]);
    pass.dispatch_workgroups(wg_x, wg_y, 1);
}

fn upload_f32_buf(device: &wgpu::Device, label: &str, data: &[f32], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(data),
        usage,
    })
}

impl JfaDilator {
    pub fn new(ctx: &GpuContext) -> Self {
        let module = ctx.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("t2a-jfa-wgsl"),
            source: wgpu::ShaderSource::Wgsl(JFA_WGSL.into()),
        });
        let seed_bgl = ctx.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("t2a-jfa-seed-step-bgl"),
            entries: &[uniform_entry(0), storage_entry(1, true), storage_entry(2, false)],
        });
        let finalize_bgl = ctx.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("t2a-jfa-finalize-bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(3, false),
                storage_entry(4, false),
                storage_entry(5, false),
                storage_entry(6, false),
            ],
        });
        let seed_layout = ctx.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("t2a-jfa-seed-pl"),
            bind_group_layouts: &[Some(&seed_bgl)],
            immediate_size: 0,
        });
        let finalize_layout = ctx.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("t2a-jfa-finalize-pl"),
            bind_group_layouts: &[Some(&finalize_bgl)],
            immediate_size: 0,
        });

        Self {
            seed_pipeline: make_compute(&ctx.device, "t2a-jfa-seed", &seed_layout, &module, "jfa_seed"),
            step_pipeline: make_compute(&ctx.device, "t2a-jfa-step", &seed_layout, &module, "jfa_step"),
            finalize_pipeline: make_compute(&ctx.device, "t2a-jfa-fin", &finalize_layout, &module, "jfa_finalize"),
            finalize_single_pipeline: make_compute(&ctx.device, "t2a-jfa-fin-single", &seed_layout, &module, "jfa_finalize_single"),
            seed_bgl,
            finalize_bgl,
        }
    }

    pub fn encode_dilation(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        width: u32,
        height: u32,
        buffers: &JfaGpuBuffers<'_>,
    ) -> T2aResult<u32> {
        self.encode_dilation_with_extras(ctx, encoder, width, height, buffers, &[])
    }

    fn make_seed_bg(&self, ctx: &GpuContext, label: &str, u: &wgpu::Buffer, src: &wgpu::Buffer, dst: &wgpu::Buffer) -> wgpu::BindGroup {
        ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.seed_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: u.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: src.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: dst.as_entire_binding() },
            ],
        })
    }

    fn alloc_seed_pair(ctx: &GpuContext, width: u32, height: u32) -> T2aResult<(wgpu::Buffer, wgpu::Buffer)> {
        if width == 0 || height == 0 {
            return Err(T2aError::Gpu("JFA dimensions must be non-zero".to_string()));
        }
        let size = (width as u64) * (height as u64) * 16;
        let mk = |label| ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label), size, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false,
        });
        Ok((mk("t2a-jfa-seed-a"), mk("t2a-jfa-seed-b")))
    }

    fn run_striped_pass(
        &self,
        ctx: &GpuContext,
        label: &str,
        pipe: &wgpu::ComputePipeline,
        dims: (u32, u32),
        step: i32,
        io: (&wgpu::Buffer, &wgpu::Buffer),
    ) -> T2aResult<()> {
        let (width, height) = dims;
        let (src, dst) = io;
        let stripe_h = stripe_height(width, height);
        let wg_x = width.div_ceil(8);
        let mut y_off = 0u32;
        while y_off < height {
            let rows = stripe_h.min(height - y_off);
            let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
            let u = make_jfa_uniform(&ctx.device, width, height, step, y_off);
            let bg = self.make_seed_bg(ctx, label, &u, src, dst);
            dispatch_2d(&mut enc, label, pipe, &bg, wg_x, rows.div_ceil(8));
            let sub = ctx.queue.submit(std::iter::once(enc.finish()));
            ctx.device
                .poll(wgpu::PollType::Wait { submission_index: Some(sub), timeout: None })
                .map_err(|err| T2aError::Gpu(format!("{label} poll failed: {err:?}")))?;
            y_off += rows;
        }
        Ok(())
    }

    pub fn build_seed_field(&self, ctx: &GpuContext, width: u32, height: u32, coverage: &wgpu::Buffer) -> T2aResult<(wgpu::Buffer, u32)> {
        let (seed_a, seed_b) = Self::alloc_seed_pair(ctx, width, height)?;
        // WHY(platform): Stripe each JFA pass into <=512K-texel submits so high-res atlases never hit Windows 2s TDR.
        self.run_striped_pass(ctx, "t2a-jfa-seed", &self.seed_pipeline, (width, height), 0, (coverage, &seed_a))?;
        let steps = jfa_step_schedule(width, height);
        let mut read_a = true;
        for &step in &steps {
            let io = if read_a { (&seed_a, &seed_b) } else { (&seed_b, &seed_a) };
            self.run_striped_pass(ctx, "t2a-jfa-step", &self.step_pipeline, (width, height), step, io)?;
            read_a = !read_a;
        }
        let (final_seed, unused) = if read_a { (seed_a, seed_b) } else { (seed_b, seed_a) };
        unused.destroy();
        Ok((final_seed, steps.len() as u32))
    }

    pub fn finalize_channel_striped(
        &self, ctx: &GpuContext, width: u32, height: u32, seed_field: &wgpu::Buffer, channel: &wgpu::Buffer, is_normal: bool,
    ) -> T2aResult<()> {
        self.run_striped_pass(ctx, "t2a-jfa-fin-single", &self.finalize_single_pipeline, (width, height), i32::from(is_normal), (seed_field, channel))
    }

    pub fn encode_finalize_channel(
        &self, ctx: &GpuContext, encoder: &mut wgpu::CommandEncoder, dims: (u32, u32),
        seed_field: &wgpu::Buffer, channel: &wgpu::Buffer, is_normal: bool,
    ) {
        let (width, height) = dims;
        let (wg_x, wg_y) = (width.div_ceil(8), height.div_ceil(8));
        let u = make_jfa_uniform(&ctx.device, width, height, i32::from(is_normal), 0);
        let bg = self.make_seed_bg(ctx, "t2a-jfa-fin-single-bg", &u, seed_field, channel);
        dispatch_2d(encoder, "t2a-jfa-fin-single-pass", &self.finalize_single_pipeline, &bg, wg_x, wg_y);
    }

    pub fn encode_dilation_with_extras(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        width: u32,
        height: u32,
        buffers: &JfaGpuBuffers<'_>,
        extras: &[&wgpu::Buffer],
    ) -> T2aResult<u32> {
        let (seed_a, seed_b) = Self::alloc_seed_pair(ctx, width, height)?;
        let (wg_x, wg_y) = (width.div_ceil(8), height.div_ceil(8));
        let seed_u = make_jfa_uniform(&ctx.device, width, height, 0, 0);
        let seed_bg = self.make_seed_bg(ctx, "t2a-jfa-seed-bg", &seed_u, buffers.coverage, &seed_a);
        dispatch_2d(encoder, "t2a-jfa-seed-pass", &self.seed_pipeline, &seed_bg, wg_x, wg_y);
        let steps = jfa_step_schedule(width, height);
        let mut read_a = true;
        for &step in &steps {
            let u = make_jfa_uniform(&ctx.device, width, height, step, 0);
            let (src, dst) = if read_a { (&seed_a, &seed_b) } else { (&seed_b, &seed_a) };
            let bg = self.make_seed_bg(ctx, "t2a-jfa-step-bg", &u, src, dst);
            dispatch_2d(encoder, "t2a-jfa-step-pass", &self.step_pipeline, &bg, wg_x, wg_y);
            read_a = !read_a;
        }
        let final_seed = if read_a { &seed_a } else { &seed_b };
        let fin_bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("t2a-jfa-finalize-bg"),
            layout: &self.finalize_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: seed_u.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: final_seed.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: buffers.base_color.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: buffers.normal.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: buffers.orm.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: buffers.emissive.as_entire_binding() },
            ],
        });
        dispatch_2d(encoder, "t2a-jfa-fin-pass", &self.finalize_pipeline, &fin_bg, wg_x, wg_y);
        for extra in extras {
            self.encode_finalize_channel(ctx, encoder, (width, height), final_seed, extra, false);
        }
        Ok(steps.len() as u32)
    }

    pub fn dilate_host_buffers(
        &self,
        ctx: &GpuContext,
        width: u32,
        height: u32,
        channels: &mut JfaChannelsMut<'_>,
    ) -> T2aResult<JfaResult> {
        let expected = (width as usize) * (height as usize) * 4;
        if channels.base_color.len() != expected
            || channels.normal.len() != expected
            || channels.orm.len() != expected
            || channels.emissive.len() != expected
            || channels.coverage.len() != expected
        {
            return Err(T2aError::Gpu(format!(
                "JFA channel lengths must equal width*height*4 ({expected})"
            )));
        }

        let start = Instant::now();
        let rw = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let base_buf = upload_f32_buf(&ctx.device, "t2a-jfa-base", channels.base_color, rw);
        let norm_buf = upload_f32_buf(&ctx.device, "t2a-jfa-norm", channels.normal, rw);
        let orm_buf = upload_f32_buf(&ctx.device, "t2a-jfa-orm", channels.orm, rw);
        let emit_buf = upload_f32_buf(&ctx.device, "t2a-jfa-emit", channels.emissive, rw);
        let cov_buf = upload_f32_buf(&ctx.device, "t2a-jfa-cov", channels.coverage, wgpu::BufferUsages::STORAGE);

        let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("t2a-jfa-encoder"),
        });
        let passes = self.encode_dilation(
            ctx,
            &mut encoder,
            width,
            height,
            &JfaGpuBuffers {
                base_color: &base_buf,
                normal: &norm_buf,
                orm: &orm_buf,
                emissive: &emit_buf,
                coverage: &cov_buf,
            },
        )?;
        ctx.queue.submit(std::iter::once(encoder.finish()));

        channels.base_color.copy_from_slice(&ctx.read_buffer_f32(&base_buf, expected)?);
        channels.normal.copy_from_slice(&ctx.read_buffer_f32(&norm_buf, expected)?);
        channels.orm.copy_from_slice(&ctx.read_buffer_f32(&orm_buf, expected)?);
        channels.emissive.copy_from_slice(&ctx.read_buffer_f32(&emit_buf, expected)?);

        Ok(JfaResult {
            passes,
            duration_ms: start.elapsed().as_secs_f64() * 1000.0,
        })
    }
}

#[test]
fn audit_stripes_fit_budget_and_never_overlap() {
    for (width, height) in [(512, 512), (17, 3), (16_384, 128), (3000, 1025), (3001, 1025)] {
        let rows = stripe_height(width, height);
        assert!(rows > 0 && rows <= height);
        assert!(width.next_multiple_of(8) * rows.next_multiple_of(8) <= 524_288);
        assert!(rows == height || rows.is_multiple_of(8));
    }
    assert_eq!(jfa_step_schedule(512, 64), [256, 128, 64, 32, 16, 8, 4, 2, 1]);
    assert!(jfa_step_schedule(1, 1).is_empty());
}
