use bytemuck::{Pod, Zeroable};
use t2a_types::MaterialAlphaMode;
use wgpu::util::DeviceExt;

use crate::glb_loader::{CpuTexture, LoadedMaterial, MeshVertex};
use crate::skeleton_overlay::OverlayVertex;

const PBR_WGSL: &str = concat!(
    include_str!("shaders/pbr_viewport.wgsl"),
    include_str!("shaders/viewport_lighting.wgsl"),
    include_str!("shaders/viewport_color.wgsl"),
);
const OVERLAY_WGSL: &str = concat!(include_str!("shaders/overlay.wgsl"), include_str!("shaders/viewport_color.wgsl"));

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SceneUniform {
    pub view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    pub flags: [u32; 4],
    pub overlay_params: [f32; 4],
    pub shading_params: [f32; 4],
    pub ortho_view: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MaterialUniform {
    pub base_color_factor: [f32; 4],
    pub emissive_factor_strength: [f32; 4],
    pub pbr_params: [f32; 4],
    pub optical_params: [f32; 4],
    pub mat_flags: [u32; 4],
    pub shade_toony: [f32; 4],
    pub outline_color_width: [f32; 4],
}

pub struct GpuMaterial {
    pub bind_group: wgpu::BindGroup,
    pub alpha_mode: MaterialAlphaMode,
    pub double_sided: bool,
    pub outline_width_m: f32,
}

pub struct ViewportPipelines {
    pub scene_uniform_buf: wgpu::Buffer,
    pub scene_bg: wgpu::BindGroup,
    pub mat_bgl: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub default_white_srgb: wgpu::TextureView,
    pub default_linear_white: wgpu::TextureView,
    pub default_flat_normal: wgpu::TextureView,
    pub opaque_pipe: wgpu::RenderPipeline,
    pub outline_pipe: wgpu::RenderPipeline,
    pub double_sided_pipe: wgpu::RenderPipeline,
    pub blend_pipe: wgpu::RenderPipeline,
    pub single_sided_blend_pipe: wgpu::RenderPipeline,
    pub wireframe_pipe: Option<wgpu::RenderPipeline>,
    pub grid_pipe: wgpu::RenderPipeline,
    pub xray_pipe: wgpu::RenderPipeline,
}

struct PbrPipeSpec {
    cull_mode: Option<wgpu::Face>,
    blend: Option<wgpu::BlendState>,
    depth_write: bool,
    polygon_mode: wgpu::PolygonMode,
}

pub fn upload_rgba8_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    tex: &CpuTexture,
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let (w, h) = (tex.width.max(1), tex.height.max(1));
    let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let gpu_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &gpu_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &tex.rgba8,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        size,
    );
    gpu_tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn make_1x1(device: &wgpu::Device, queue: &wgpu::Queue, lbl: &str, rgba: [u8; 4], fmt: wgpu::TextureFormat) -> wgpu::TextureView {
    upload_rgba8_texture(device, queue, lbl, &CpuTexture { width: 1, height: 1, rgba8: rgba.to_vec() }, fmt)
}

fn uniform_bgl_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn tex_bgl_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn depth_state(depth_write: bool, compare: wgpu::CompareFunction) -> Option<wgpu::DepthStencilState> {
    Some(wgpu::DepthStencilState {
        format: wgpu::TextureFormat::Depth32Float,
        depth_write_enabled: Some(depth_write),
        depth_compare: Some(compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    })
}

fn make_pbr_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    spec: PbrPipeSpec,
) -> wgpu::RenderPipeline {
    let outline = spec.cull_mode == Some(wgpu::Face::Front);
    let mesh = [Some(MeshVertex::layout())];
    let hull = [Some(MeshVertex::layout()), Some(crate::hull_normals::HullNormals::layout())];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("t2a-vp-pbr-pipe"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(if outline { "vs_outline" } else { "vs_main" }),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: if outline { &hull } else { &mesh },
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: spec.cull_mode,
            polygon_mode: spec.polygon_mode,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: depth_state(spec.depth_write, wgpu::CompareFunction::LessEqual),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(if outline { "fs_outline" } else { "fs_main" }),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: spec.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn make_overlay_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    is_xray: bool,
) -> wgpu::RenderPipeline {
    let (vs, fs, topo, cmp, bufs) = if is_xray {
        ("xray_vs", "xray_fs", wgpu::PrimitiveTopology::LineList, wgpu::CompareFunction::Always, vec![Some(OverlayVertex::layout())])
    } else {
        ("grid_vs", "grid_fs", wgpu::PrimitiveTopology::TriangleList, wgpu::CompareFunction::LessEqual, Vec::new())
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if is_xray { "t2a-vp-xray-pipe" } else { "t2a-vp-grid-pipe" }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &bufs,
        },
        primitive: wgpu::PrimitiveState { topology: topo, ..wgpu::PrimitiveState::default() },
        depth_stencil: depth_state(false, cmp),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl ViewportPipelines {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, color_format: wgpu::TextureFormat) -> Self {
        let pbr_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("t2a-vp-pbr-wgsl"),
            source: wgpu::ShaderSource::Wgsl(PBR_WGSL.into()),
        });
        let ov_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("t2a-vp-overlay-wgsl"),
            source: wgpu::ShaderSource::Wgsl(OVERLAY_WGSL.into()),
        });
        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("t2a-vp-scene-bgl"),
            entries: &[uniform_bgl_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let mat_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("t2a-vp-mat-bgl"),
            entries: &[
                uniform_bgl_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                tex_bgl_entry(2),
                tex_bgl_entry(3),
                tex_bgl_entry(4),
                tex_bgl_entry(5),
            ],
        });
        let scene_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("t2a-vp-scene-u"),
            contents: bytemuck::bytes_of(&SceneUniform::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let scene_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("t2a-vp-scene-bg"),
            layout: &scene_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: scene_uniform_buf.as_entire_binding() }],
        });
        let pbr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("t2a-vp-pbr-pl"),
            bind_group_layouts: &[Some(&scene_bgl), Some(&mat_bgl)],
            immediate_size: 0,
        });
        let ov_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("t2a-vp-ov-pl"),
            bind_group_layouts: &[Some(&scene_bgl)],
            immediate_size: 0,
        });

        let opaque_pipe = make_pbr_pipeline(device, &pbr_layout, &pbr_mod, color_format, PbrPipeSpec {
            cull_mode: Some(wgpu::Face::Back),
            blend: None,
            depth_write: true,
            polygon_mode: wgpu::PolygonMode::Fill,
        });
        let double_sided_pipe = make_pbr_pipeline(device, &pbr_layout, &pbr_mod, color_format, PbrPipeSpec {
            cull_mode: None,
            blend: None,
            depth_write: true,
            polygon_mode: wgpu::PolygonMode::Fill,
        });
        let blend_pipe = |cull_mode| make_pbr_pipeline(device, &pbr_layout, &pbr_mod, color_format, PbrPipeSpec {
            cull_mode,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            depth_write: false,
            polygon_mode: wgpu::PolygonMode::Fill,
        });
        let wireframe_pipe = device.features().contains(wgpu::Features::POLYGON_MODE_LINE).then(|| {
            make_pbr_pipeline(device, &pbr_layout, &pbr_mod, color_format, PbrPipeSpec {
                cull_mode: None,
                blend: None,
                depth_write: true,
                polygon_mode: wgpu::PolygonMode::Line,
            })
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("t2a-vp-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        Self {
            scene_uniform_buf,
            scene_bg,
            mat_bgl,
            sampler,
            default_white_srgb: make_1x1(device, queue, "t2a-vp-ws", [255; 4], wgpu::TextureFormat::Rgba8UnormSrgb),
            default_linear_white: make_1x1(device, queue, "t2a-vp-wl", [255; 4], wgpu::TextureFormat::Rgba8Unorm),
            default_flat_normal: make_1x1(device, queue, "t2a-vp-nf", [128, 128, 255, 255], wgpu::TextureFormat::Rgba8Unorm),
            opaque_pipe,
            outline_pipe: make_pbr_pipeline(device, &pbr_layout, &pbr_mod, color_format, PbrPipeSpec {
                cull_mode: Some(wgpu::Face::Front), blend: None, depth_write: true,
                polygon_mode: wgpu::PolygonMode::Fill,
            }),
            double_sided_pipe,
            blend_pipe: blend_pipe(None),
            single_sided_blend_pipe: blend_pipe(Some(wgpu::Face::Back)),
            wireframe_pipe,
            grid_pipe: make_overlay_pipeline(device, &ov_layout, &ov_mod, color_format, false),
            xray_pipe: make_overlay_pipeline(device, &ov_layout, &ov_mod, color_format, true),
        }
    }

    pub fn upload_material(&self, device: &wgpu::Device, queue: &wgpu::Queue, mat: &LoadedMaterial) -> GpuMaterial {
        let srgb = wgpu::TextureFormat::Rgba8UnormSrgb;
        let lin = wgpu::TextureFormat::Rgba8Unorm;
        let base_v = mat.base_color_tex.as_ref().map(|t| upload_rgba8_texture(device, queue, "t2a-vp-b", t, srgb));
        let norm_v = mat.normal_tex.as_ref().map(|t| upload_rgba8_texture(device, queue, "t2a-vp-n", t, lin));
        let orm_v = mat.orm_tex.as_ref().map(|t| upload_rgba8_texture(device, queue, "t2a-vp-o", t, lin));
        let emit_v = mat.emissive_tex.as_ref().map(|t| upload_rgba8_texture(device, queue, "t2a-vp-e", t, srgb));
        let alpha_code = match mat.alpha_mode {
            MaterialAlphaMode::Opaque => 0u32,
            MaterialAlphaMode::Mask => 1u32,
            MaterialAlphaMode::Blend => 2u32,
        };
        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("t2a-vp-mat-u"),
            contents: bytemuck::bytes_of(&MaterialUniform {
                base_color_factor: mat.base_color_factor,
                emissive_factor_strength: [mat.emissive_factor[0], mat.emissive_factor[1], mat.emissive_factor[2], mat.emissive_strength],
                pbr_params: [mat.metallic_factor, mat.roughness_factor, mat.normal_scale, mat.occlusion_strength],
                optical_params: [mat.ior, mat.alpha_cutoff, mat.shading_shift, 0.0],
                shade_toony: glam::Vec3::from(mat.shade_color.unwrap_or_default()).extend(mat.shading_toony).to_array(),
                outline_color_width: glam::Vec3::from(mat.outline_color).extend(mat.outline_width_m).to_array(),
                mat_flags: [alpha_code, u32::from(mat.unlit), u32::from(mat.normal_tex.is_some()), u32::from(mat.shade_color.is_some())],
            }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("t2a-vp-mat-bg"),
            layout: &self.mat_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(base_v.as_ref().unwrap_or(&self.default_white_srgb)) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(norm_v.as_ref().unwrap_or(&self.default_flat_normal)) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(orm_v.as_ref().unwrap_or(&self.default_linear_white)) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(emit_v.as_ref().unwrap_or(&self.default_white_srgb)) },
            ],
        });
        GpuMaterial { bind_group, alpha_mode: mat.alpha_mode, double_sided: mat.double_sided, outline_width_m: mat.outline_width_m }
    }
}
