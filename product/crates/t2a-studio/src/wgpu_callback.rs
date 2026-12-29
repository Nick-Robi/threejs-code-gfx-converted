use std::sync::Arc;

use egui::PaintCallbackInfo;
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use t2a_gpu::{LoadedGlbScene, OrbitCamera, PoseMotionParams, ScenePose, ViewportRenderParams, ViewportRenderer};
use t2a_types::{CharacterPhysicsIr, SkeletonIr};
use crate::StudioState;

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
    last_motion: Option<PoseMotionParams>,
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

    pub fn renderer(&self) -> &ViewportRenderer { &self.renderer }

    pub fn active_pose(&self) -> &ScenePose { self.renderer.active_pose() }
    pub fn physics_overlay_vertex_count(&self) -> u32 { self.renderer.physics_overlay_vertex_count() }
    pub fn skeleton_overlay_vertex_count(&self) -> u32 { self.renderer.skeleton_overlay_vertex_count() }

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
    pub(crate) motion: Option<PoseMotionParams>,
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

fn material_zone(scene: &LoadedGlbScene, index: usize) -> Option<&str> {
    let name = &scene.materials.get(index)?.name;
    let zone = name.split('/').next()?;
    Some(if zone == "Face" { "Body" } else { zone })
}

#[test]
fn audit_studio_pose_allows_missing_materials() {
    let mut scene = LoadedGlbScene::default();
    scene.materials.clear();
    assert_eq!(material_zone(&scene, 0), None);
    let material = |name: &str| t2a_gpu::LoadedMaterial { name: name.to_owned(), ..Default::default() };
    scene.materials.extend([material("Face/skin"), material("Hair/hair")]);
    assert_eq!(material_zone(&scene, 0), Some("Body"));
    assert_eq!(material_zone(&scene, 1), Some("Hair"));
    assert_eq!(material_zone(&scene, 42), None);
}

impl ViewportPaintCallback {
    pub(crate) fn prepare_turnaround(&self, renderer: &mut ViewportRenderer, scene: &LoadedGlbScene) {
        self.apply_pose(renderer, scene);
        renderer.set_physics_overlay(self.physics.as_ref());
    }

    fn apply_pose(&self, renderer: &mut ViewportRenderer, scene: &LoadedGlbScene) {
        let parts = self.motion.map(|motion| {
            let (pose, vertices) = scene.deform_scene(scene, motion);
            renderer.set_active_pose(pose);
            vertices
        });
        if parts.is_none() { renderer.reset_active_pose(); }
        let visible = scene.primitives.iter().enumerate().filter(|(_, p)| !p.indices.is_empty() && !p.vertices.is_empty());
        for (index, (i, part)) in visible.enumerate() {
            if self.motion.is_some() && material_zone(scene, part.material_index)
                .is_some_and(|zone| self.hidden.iter().any(|s| s == zone)) {
                let mut hidden = part.vertices.clone();
                for v in &mut hidden { v.position = [0.; 3]; }
                renderer.update_primitive_vertices(index, &hidden);
            } else {
                let vertices = parts.as_ref().map_or(&part.vertices, |v| &v[i]);
                renderer.update_primitive_vertices(index, vertices);
            }
        }
    }

    pub fn from_state(state: &StudioState, viewport_size_points: [f32; 2]) -> Self {
        let character = state.character_preview();
        Self {
            motion: character.then(|| state.creator.motion()),
            physics: (character && state.render_params.show_physics_overlay).then(|| state.creator.physics_preview_ir.clone()),
            hidden: state.creator.part_visibility.iter().filter(|(_, visible)| !**visible).map(|(name, _)| name.clone()).collect(),
            viewport_size_points,
            camera: state.camera,
            params: state.effective_render_params(),
            scene: state.shared_scene.as_ref().map(Arc::clone),
            scene_revision: state.scene_revision,
            skeleton: state.filtered_skeleton.as_ref().map(Arc::clone),
            skeleton_revision: state.skeleton_revision,
        }
    }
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
        let scene_changed = self.scene_revision != res.uploaded_scene_rev;
        if scene_changed {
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
                self.apply_pose(&mut res.renderer, scene);
            }
            res.last_motion = self.motion;
            res.last_hidden.clone_from(&self.hidden);
        }
        if scene_changed || self.skeleton_revision != res.uploaded_skeleton_rev {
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

#[test]
fn turnaround_freezes_the_active_limb_skin_and_overlays() {
    use crate::{apply_flagship_to_workspace, backend::StudioBackend, creator_pane::preview_scene, CharacterPose, WorkbenchTab};
    use glam::Vec3;
    let (mut state, backend) = (StudioState::new(None), StudioBackend::new_offline());
    assert!(apply_flagship_to_workspace(&mut state));
    let scene = Arc::new(backend.runtime.block_on(preview_scene(&state.creator.spec, false)).unwrap());
    state.install_preview_scene(scene.clone());
    state.active_tab = WorkbenchTab::Turnaround;
    state.render_params.show_physics_overlay = true;
    let gpu = t2a_gpu::GpuContext::new_headless().unwrap();
    let mut renderer = ViewportRenderer::new(gpu.device.clone(), gpu.queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    renderer.load_scene(&scene);
    for (pose, bone) in [(CharacterPose::APose, "LeftLowerArm"), (CharacterPose::Stride, "RightLowerLeg")] {
        state.creator.pose = pose;
        state.creator.anim_phase = std::f32::consts::FRAC_PI_2;
        let frame = ViewportPaintCallback::from_state(&state, [640.; 2]);
        state.creator.pose = CharacterPose::TPose;
        frame.prepare_turnaround(&mut renderer, &scene);
        let joint = Vec3::from(scene.bone_world_positions[bone]);
        let (i, j, bind) = scene.primitives.iter().enumerate()
            .filter(|(_, p)| scene.materials[p.material_index].name.starts_with("Body/"))
            .flat_map(|(i, p)| p.vertices.iter().enumerate().map(move |(j, v)| (i, j, Vec3::from(v.position))))
            .min_by(|a, b| a.2.distance_squared(joint).total_cmp(&b.2.distance_squared(joint))).unwrap();
        assert!(bind.distance(joint) < 0.10);
        let posed = renderer.active_pose();
        let skin = posed.transform(bone).unwrap() * scene.transform(bone).unwrap().inverse();
        let vertex = Vec3::from(renderer.read_primitive_vertices(&gpu, i).unwrap()[j].position);
        println!("TURNAROUND {bone} displacement={:.5}m drift={:.5}mm", vertex.distance(bind), vertex.distance(skin.transform_point3(bind)) * 1000.);
        assert!(vertex.distance(bind) > 0.08 && vertex.distance(skin.transform_point3(bind)) < 1e-5, "{bone}");
        let (bones, physics) = renderer.read_overlays(&gpu).unwrap();
        assert!(bones.iter().any(|v| v.position == posed.bone_world_positions[bone]));
        assert!(!physics.is_empty() && physics == t2a_gpu::build_physics_overlay_for_pose(posed, &state.creator.physics_preview_ir));
    }
}
