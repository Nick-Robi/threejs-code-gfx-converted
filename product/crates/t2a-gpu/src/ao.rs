use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use t2a_types::{T2aError, T2aResult};
use wgpu::util::DeviceExt;

use crate::bvh::{BvhNode, BvhTri, LinearBvh, UvGeometryBuffers};
use crate::device::GpuContext;

const BVH_AO_WGSL: &str = include_str!("shaders/bvh_ao.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct AoParamsUniform {
    width: u32,
    height: u32,
    ray_count: u32,
    node_count: u32,
    tri_count: u32,
    seed: u32,
    multiply_existing: u32,
    _pad0: u32,
    max_distance: f32,
    bias: f32,
    _pad1: f32,
    _pad2: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AoBakeOptions {
    pub ray_count: u32,
    pub max_distance: f32,
    pub bias: f32,
    pub seed: u32,
    pub multiply_existing_ao: bool,
}

impl Default for AoBakeOptions {
    fn default() -> Self {
        Self {
            ray_count: 64,
            max_distance: 0.0,
            bias: 0.0,
            seed: 1337,
            multiply_existing_ao: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AoBakeResult {
    pub duration_ms: f64,
    pub ray_count: u32,
    pub triangle_count: u32,
    pub node_count: u32,
}

pub struct GpuAoBaker {
    bgl: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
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

impl GpuAoBaker {
    pub fn new(ctx: &GpuContext) -> Self {
        let module = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("t2a-bvh-ao-wgsl"),
                source: wgpu::ShaderSource::Wgsl(BVH_AO_WGSL.into()),
            });

        let bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("t2a-bvh-ao-bgl"),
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
                    storage_entry(1, true),
                    storage_entry(2, true),
                    storage_entry(3, true),
                    storage_entry(4, true),
                    storage_entry(5, false),
                ],
            });

        let layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("t2a-bvh-ao-pl"),
                bind_group_layouts: &[Some(&bgl)],
                immediate_size: 0,
            });

        let pipeline = ctx
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("t2a-bvh-ao-pipe"),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("bvh_ao_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });

        Self { bgl, pipeline }
    }

    pub fn encode_ao_pass(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        uv_geom: &UvGeometryBuffers,
        bvh: &LinearBvh,
        orm_gpu: &wgpu::Buffer,
        opts: &AoBakeOptions,
    ) -> T2aResult<()> {
        let expected = (uv_geom.width as usize) * (uv_geom.height as usize) * 4;
        if uv_geom.width == 0
            || uv_geom.height == 0
            || uv_geom.world_pos.len() != expected
            || uv_geom.world_normal.len() != expected
        {
            return Err(T2aError::Gpu(
                "UV geometry buffers do not match dimensions".to_string(),
            ));
        }

        let scene_diag = Vec3::from(bvh.scene_bounds.size()).length().max(0.5);
        let max_distance = if opts.max_distance > 0.0 && opts.max_distance.is_finite() {
            opts.max_distance
        } else {
            (scene_diag * 0.6).max(0.75)
        };
        let bias = if opts.bias > 0.0 && opts.bias.is_finite() {
            opts.bias
        } else {
            (scene_diag * 2e-4).clamp(1e-4, 5e-3)
        };

        let uniform_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-bvh-ao-params"),
                contents: bytemuck::bytes_of(&AoParamsUniform {
                    width: uv_geom.width,
                    height: uv_geom.height,
                    ray_count: opts.ray_count.clamp(1, 1024),
                    node_count: bvh.nodes.len() as u32,
                    tri_count: bvh.tris.len() as u32,
                    seed: opts.seed,
                    multiply_existing: u32::from(opts.multiply_existing_ao),
                    _pad0: 0,
                    max_distance,
                    bias,
                    _pad1: 0.0,
                    _pad2: 0.0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });

        let wp_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-bvh-ao-wp"),
                contents: bytemuck::cast_slice(&uv_geom.world_pos),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let wn_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-bvh-ao-wn"),
                contents: bytemuck::cast_slice(&uv_geom.world_normal),
                usage: wgpu::BufferUsages::STORAGE,
            });

        let fallback_nodes = [BvhNode::zeroed()];
        let fallback_tris = [BvhTri::zeroed()];
        let node_slice = if bvh.nodes.is_empty() {
            &fallback_nodes[..]
        } else {
            &bvh.nodes[..]
        };
        let tri_slice = if bvh.tris.is_empty() {
            &fallback_tris[..]
        } else {
            &bvh.tris[..]
        };

        let node_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-bvh-nodes"),
                contents: bytemuck::cast_slice(node_slice),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let tri_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-bvh-tris"),
                contents: bytemuck::cast_slice(tri_slice),
                usage: wgpu::BufferUsages::STORAGE,
            });

        let bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("t2a-bvh-ao-bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wp_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wn_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: node_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: tri_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: orm_gpu.as_entire_binding(),
                },
            ],
        });

        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("t2a-bvh-ao-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(uv_geom.width.div_ceil(8), uv_geom.height.div_ceil(8), 1);
        Ok(())
    }

    pub fn bake_ao_host(
        &self,
        ctx: &GpuContext,
        uv_geom: &UvGeometryBuffers,
        bvh: &LinearBvh,
        orm_rgba: &mut [f32],
        opts: &AoBakeOptions,
    ) -> T2aResult<AoBakeResult> {
        let expected = (uv_geom.width as usize) * (uv_geom.height as usize) * 4;
        if orm_rgba.len() != expected {
            return Err(T2aError::Gpu(format!(
                "ORM buffer length {} != expected {}",
                orm_rgba.len(),
                expected
            )));
        }

        let start = Instant::now();
        let orm_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("t2a-bvh-ao-orm"),
                contents: bytemuck::cast_slice(orm_rgba),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            });
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("t2a-bvh-ao-encoder"),
            });
        self.encode_ao_pass(ctx, &mut encoder, uv_geom, bvh, &orm_buf, opts)?;
        ctx.queue.submit(std::iter::once(encoder.finish()));

        let readback = ctx.read_buffer_f32(&orm_buf, expected)?;
        orm_rgba.copy_from_slice(&readback);
        Ok(AoBakeResult {
            duration_ms: start.elapsed().as_secs_f64() * 1000.0,
            ray_count: opts.ray_count.clamp(1, 1024),
            triangle_count: bvh.tris.len() as u32,
            node_count: bvh.nodes.len() as u32,
        })
    }
}
