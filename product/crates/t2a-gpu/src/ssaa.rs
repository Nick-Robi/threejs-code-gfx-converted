use bytemuck::{Pod, Zeroable};
use t2a_types::{T2aError, T2aResult};
use wgpu::util::DeviceExt;

use crate::device::GpuContext;

const SSAA_WGSL: &str = include_str!("shaders/ssaa.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SsaaParamsUniform {
    in_width: u32,
    in_height: u32,
    out_width: u32,
    out_height: u32,
    factor: u32,
    mode: u32,
    flip_y: u32,
    _pad: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SsaaDispatchDesc {
    pub in_width: u32,
    pub in_height: u32,
    pub factor: u32,
    pub is_normal: bool,
    pub flip_y: bool,
}

pub struct GpuSsaaDownsampler {
    bgl: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl GpuSsaaDownsampler {
    pub fn new(ctx: &GpuContext) -> Self {
        let module = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("t2a-ssaa-wgsl"),
                source: wgpu::ShaderSource::Wgsl(SSAA_WGSL.into()),
            });
        let bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("t2a-ssaa-bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: false },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("t2a-ssaa-pl"),
                bind_group_layouts: &[Some(&bgl)],
                immediate_size: 0,
            });
        let pipeline = ctx
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("t2a-ssaa-pipe"),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("ssaa_downsample"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
        Self { bgl, pipeline }
    }

    pub fn encode_downsample(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Buffer,
        dst: &wgpu::Buffer,
        desc: SsaaDispatchDesc,
    ) -> T2aResult<(u32, u32)> {
        let factor = desc.factor.max(1);
        if desc.in_width == 0
            || desc.in_height == 0
            || !desc.in_width.is_multiple_of(factor)
            || !desc.in_height.is_multiple_of(factor)
        {
            return Err(T2aError::Gpu(format!(
                "SSAA input {}x{} not divisible by factor {factor}",
                desc.in_width, desc.in_height
            )));
        }
        let out_width = desc.in_width / factor;
        let out_height = desc.in_height / factor;
        let uniform_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-ssaa-params"),
                contents: bytemuck::bytes_of(&SsaaParamsUniform {
                    in_width: desc.in_width,
                    in_height: desc.in_height,
                    out_width,
                    out_height,
                    factor,
                    mode: u32::from(desc.is_normal),
                    flip_y: u32::from(desc.flip_y),
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("t2a-ssaa-bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: src.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: dst.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("t2a-ssaa-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(out_width.div_ceil(8), out_height.div_ceil(8), 1);
        Ok((out_width, out_height))
    }

    pub fn downsample_host_buffer(
        &self,
        ctx: &GpuContext,
        src_rgba: &[f32],
        desc: SsaaDispatchDesc,
    ) -> T2aResult<Vec<f32>> {
        let expected = (desc.in_width as usize) * (desc.in_height as usize) * 4;
        if src_rgba.len() != expected {
            return Err(T2aError::Gpu(format!(
                "SSAA source length {} != expected {expected}",
                src_rgba.len()
            )));
        }
        let factor = desc.factor.max(1);
        let out_w = desc.in_width / factor;
        let out_h = desc.in_height / factor;
        let out_floats = (out_w as usize) * (out_h as usize) * 4;
        let src_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-ssaa-src"),
                contents: bytemuck::cast_slice(src_rgba),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let dst_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("t2a-ssaa-dst"),
            size: (out_floats * std::mem::size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("t2a-ssaa-enc"),
            });
        self.encode_downsample(ctx, &mut encoder, &src_buf, &dst_buf, desc)?;
        ctx.queue.submit(std::iter::once(encoder.finish()));
        ctx.read_buffer_f32(&dst_buf, out_floats)
    }
}
