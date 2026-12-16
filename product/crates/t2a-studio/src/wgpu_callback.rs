use std::sync::Arc;

use egui::PaintCallbackInfo;
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use t2a_gpu::{LoadedGlbScene, OrbitCamera, ViewportRenderParams, ViewportRenderer};
use t2a_types::{CharacterPhysicsIr, SkeletonIr};
use crate::creator_state::{deform, Motion};

const BLIT_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 2.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(2.0, 0.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(positions[idx], 0.0, 1.0);
    out.uv = uvs[idx];
    return out;
}

@group(0) @binding(0)
var viewport_tex: texture_2d<f32>;

@group(0) @binding(1)
var viewport_sampler: sampler;

@fragment
fn fs_main(inp: VsOut) -> @location(0) vec4<f32> {
    return textureSample(viewport_tex, viewport_sampler, inp.uv);
}
"#;

struct OffscreenViewportTarget {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    blit_bg: wgpu::BindGroup,
}

pub struct ViewportGpuResources {
    renderer: ViewportRenderer,
    offscreen_format: wgpu::TextureFormat,
    blit_pipeline: wgpu::RenderPipeline,
    blit_bgl: wgpu::BindGroupLayout,
    blit_sampler: wgpu::Sampler,
    offscreen: Option<OffscreenViewportTarget>,
    uploaded_scene_rev: u64,
    uploaded_skeleton_rev: u64,
    last_motion: Option<Motion>,
    last_hidden: Vec<String>,
    physics: Option<CharacterPhysicsIr>,
}

impl ViewportGpuResources {
    pub fn new(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        egui_target_format: wgpu::TextureFormat,
    ) -> Self {
        let offscreen_format = if egui_target_format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let renderer = ViewportRenderer::new(Arc::clone(&device), Arc::clone(&queue), offscreen_format);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("t2a-studio-viewport-blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT_WGSL.into()),
        });
        let blit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("t2a-studio-blit-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("t2a-studio-blit-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("t2a-studio-blit-pl"),
            bind_group_layouts: &[Some(&blit_bgl)],
            immediate_size: 0,
        });
        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("t2a-studio-blit-pipe"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: egui_target_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        Self {
            renderer,
            offscreen_format,
            blit_pipeline,
            blit_bgl,
            blit_sampler,
            offscreen: None,
            uploaded_scene_rev: 0,
            uploaded_skeleton_rev: 0,
            last_motion: None,
            last_hidden: vec![],
            physics: None,
        }
    }

    fn ensure_offscreen(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if self.offscreen.as_ref().is_some_and(|t| t.width == width && t.height == height) {
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("t2a-studio-vp-offscreen"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.offscreen_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let blit_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("t2a-studio-blit-bg"),
            layout: &self.blit_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.blit_sampler) },
            ],
        });
        self.offscreen = Some(OffscreenViewportTarget {
            width,
            height,
            _texture: texture,
            view,
            blit_bg,
        });
    }
}

pub struct ViewportPaintCallback {
    pub(crate) motion: Option<Motion>,
    pub(crate) physics: Option<CharacterPhysicsIr>,
    pub(crate) hidden: Vec<String>,
    pub viewport_size_points: [f32; 2],
    pub camera: OrbitCamera,
    pub params: ViewportRenderParams,
    pub scene: Option<Arc<LoadedGlbScene>>,
    pub scene_revision: u64,
    pub skeleton: Option<Arc<SkeletonIr>>,
    pub skeleton_revision: u64,
}

impl CallbackTrait for ViewportPaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        screen_descriptor: &ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = callback_resources.get_mut::<ViewportGpuResources>() else {
            return Vec::new();
        };
        if self.scene_revision != res.uploaded_scene_rev {
            if let Some(ref scene) = self.scene {
                res.renderer.load_scene(scene);
                res.last_motion = None;
            }
            res.uploaded_scene_rev = self.scene_revision;
        }
        if self.physics != res.physics {
            res.renderer.set_physics_overlay(self.physics.as_ref());
            res.physics.clone_from(&self.physics);
        }
        if self.motion != res.last_motion || self.hidden != res.last_hidden {
            if let Some(scene) = &self.scene {
                let animated = self.motion.map(|m| deform(scene, m));
                let mut index = 0;
                for (i, part) in scene.primitives.iter().enumerate() {
                    if part.indices.is_empty() || part.vertices.is_empty() { continue; }
                    let name = &scene.materials[part.material_index].name;
                    let zone = name.split('/').next().unwrap_or_default();
                    let zone = if zone == "Face" { "Body" } else { zone };
                    if self.motion.is_some() && self.hidden.iter().any(|s| s == zone) {
                        let mut hidden = part.vertices.clone();
                        for v in &mut hidden { v.position = [0.; 3]; }
                        res.renderer.update_primitive_vertices(index, &hidden);
                    } else {
                        let vertices = animated.as_ref().map_or(&part.vertices, |v| &v[i]);
                        res.renderer.update_primitive_vertices(index, vertices);
                    }
                    index += 1;
                }
            }
            res.last_motion = self.motion;
            res.last_hidden.clone_from(&self.hidden);
        }
        if self.skeleton_revision != res.uploaded_skeleton_rev {
            res.renderer.set_skeleton(self.skeleton.as_deref());
            res.uploaded_skeleton_rev = self.skeleton_revision;
        }
        let ppp = screen_descriptor.pixels_per_point.max(0.5);
        let max_dim = device.limits().max_texture_dimension_2d.min(4096);
        let width = ((self.viewport_size_points[0] * ppp).round() as u32).clamp(1, max_dim);
        let height = ((self.viewport_size_points[1] * ppp).round() as u32).clamp(1, max_dim);
        res.ensure_offscreen(device, width, height);
        if let Some(ref target) = res.offscreen {
            let mut params = self.params;
            if res.offscreen_format.is_srgb() {
                // WHY(spec): sRGB render targets encode linear clear values to sRGB on store.
                let srgb_to_linear = |c: f64| -> f64 {
                    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
                };
                params.clear_color = [
                    srgb_to_linear(params.clear_color[0]),
                    srgb_to_linear(params.clear_color[1]),
                    srgb_to_linear(params.clear_color[2]),
                    params.clear_color[3],
                ];
            }
            res.renderer.render_to_view(
                egui_encoder,
                &target.view,
                width,
                height,
                &self.camera,
                &params,
            );
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(res) = callback_resources.get::<ViewportGpuResources>() else {
            return;
        };
        let Some(ref target) = res.offscreen else {
            return;
        };
        render_pass.set_pipeline(&res.blit_pipeline);
        render_pass.set_bind_group(0, &target.blit_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }
}
