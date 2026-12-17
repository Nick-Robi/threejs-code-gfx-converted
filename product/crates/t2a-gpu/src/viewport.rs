use std::sync::Arc;

use t2a_types::{Box3Bounds, CharacterPhysicsIr, MaterialAlphaMode, SkeletonIr, T2aError, T2aResult};
use wgpu::util::DeviceExt;

pub use crate::camera::OrbitCamera;
use crate::color::encode_rgba8_png;
use crate::device::GpuContext;
use crate::glb_loader::{load_glb_bytes, LoadedGlbScene, MeshVertex};
use crate::skeleton_overlay::{build_physics_overlay_for_pose, build_posed_skeleton_overlay, build_skeleton_overlay_vertices, OverlayVertex};
use crate::{hull_normals::HullNormals, ScenePose};
use crate::viewport_pipelines::{GpuMaterial, SceneUniform, ViewportPipelines};

pub use crate::viewport_options::{LightingPreset, ShadingMode, ViewportRenderParams};

struct GpuPrimitive {
    hull: HullNormals,
    vertex_buf: wgpu::Buffer,
    vertex_count: u32,
    index_buf: wgpu::Buffer,
    index_count: u32,
    material_index: usize,
}

struct DepthTarget {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

pub struct ViewportRenderer {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    color_format: wgpu::TextureFormat,
    pipes: ViewportPipelines,
    depth_target: Option<DepthTarget>,
    materials: Vec<GpuMaterial>,
    primitives: Vec<GpuPrimitive>,
    scene_bounds: Option<Box3Bounds>,
    skeleton_buf: Option<wgpu::Buffer>,
    skeleton_vertex_count: u32,
    custom_skeleton: Option<SkeletonIr>,
    rest_pose: Arc<ScenePose>,
    pose: Arc<ScenePose>,
    physics: Option<CharacterPhysicsIr>,
    physics_buf: Option<wgpu::Buffer>,
    physics_vertex_count: u32,
}

fn upload_overlay_buffer(device: &wgpu::Device, label: &str, verts: &[OverlayVertex]) -> (Option<wgpu::Buffer>, u32) {
    if verts.is_empty() {
        return (None, 0);
    }
    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(verts),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_SRC,
    });
    (Some(buf), verts.len() as u32)
}

impl ViewportRenderer {
    pub fn new(device: Arc<wgpu::Device>, queue: Arc<wgpu::Queue>, color_format: wgpu::TextureFormat) -> Self {
        let pipes = ViewportPipelines::new(&device, &queue, color_format);
        Self {
            device, queue, color_format, pipes, depth_target: None,
            materials: Vec::new(), primitives: Vec::new(), scene_bounds: None,
            skeleton_buf: None, skeleton_vertex_count: 0, custom_skeleton: None,
            rest_pose: Arc::default(), pose: Arc::default(), physics: None,
            physics_buf: None, physics_vertex_count: 0,
        }
    }

    pub fn color_format(&self) -> wgpu::TextureFormat { self.color_format }

    pub fn scene_bounds(&self) -> Option<Box3Bounds> { self.scene_bounds }

    pub fn load_scene(&mut self, scene: &LoadedGlbScene) -> Box3Bounds {
        self.materials = scene.materials.iter().map(|m| self.pipes.upload_material(&self.device, &self.queue, m)).collect();
        self.primitives = scene
            .primitives
            .iter()
            .filter(|p| !p.vertices.is_empty() && !p.indices.is_empty())
            .map(|p| GpuPrimitive {
                hull: HullNormals::new(&self.device, &p.vertices),
                vertex_buf: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("t2a-vp-vbuf"),
                    contents: bytemuck::cast_slice(&p.vertices),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                }),
                vertex_count: p.vertices.len() as u32,
                index_buf: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("t2a-vp-ibuf"),
                    contents: bytemuck::cast_slice(&p.indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                index_count: p.indices.len() as u32,
                material_index: p.material_index.min(self.materials.len().saturating_sub(1)),
            })
            .collect();
        self.rest_pose = scene.materials.first().and_then(|m| m.scene_pose.clone()).unwrap_or_default();
        self.pose = Arc::clone(&self.rest_pose);
        self.custom_skeleton = None;
        self.refresh_skeleton_overlay();
        self.refresh_physics_overlay();
        self.scene_bounds = Some(scene.bounds);
        scene.bounds
    }

    pub fn load_glb(&mut self, glb_bytes: &[u8]) -> T2aResult<Box3Bounds> {
        Ok(self.load_scene(&load_glb_bytes(glb_bytes)?))
    }

    pub fn update_primitive_vertices(&self, prim_index: usize, vertices: &[MeshVertex]) {
        let Some(prim) = self.primitives.get(prim_index) else { return; };
        let count = vertices.len().min(prim.vertex_count as usize);
        if count > 0 {
            prim.hull.update(&self.queue, &vertices[..count]);
            self.queue.write_buffer(&prim.vertex_buf, 0, bytemuck::cast_slice(&vertices[..count]));
        }
    }

    pub fn read_primitive_vertices(&self, gpu: &GpuContext, index: usize) -> T2aResult<Vec<MeshVertex>> {
        let prim = self.primitives.get(index).ok_or_else(|| T2aError::Gpu("Unknown primitive".into()))?;
        let data = gpu.read_buffer_bytes(&prim.vertex_buf, prim.vertex_buf.size())?;
        Ok(data.as_chunks::<{ size_of::<MeshVertex>() }>().0.iter().map(|v| bytemuck::pod_read_unaligned(v)).collect())
    }

    pub fn read_overlays(&self, gpu: &GpuContext) -> T2aResult<(Vec<OverlayVertex>, Vec<OverlayVertex>)> {
        let read = |buf: &Option<wgpu::Buffer>| -> T2aResult<Vec<OverlayVertex>> {
            let Some(buf) = buf else { return Ok(vec![]) };
            let data = gpu.read_buffer_bytes(buf, buf.size())?;
            Ok(data.as_chunks::<{ size_of::<OverlayVertex>() }>().0.iter().map(|v| bytemuck::pod_read_unaligned(v)).collect())
        };
        Ok((read(&self.skeleton_buf)?, read(&self.physics_buf)?))
    }

    pub fn rest_pose(&self) -> &ScenePose { &self.rest_pose }

    pub fn active_pose(&self) -> &ScenePose { &self.pose }

    pub fn skeleton_overlay_vertex_count(&self) -> u32 { self.skeleton_vertex_count }

    pub fn physics_overlay_vertex_count(&self) -> u32 { self.physics_vertex_count }

    pub fn set_active_pose(&mut self, pose: ScenePose) {
        self.pose = Arc::new(pose);
        self.refresh_skeleton_overlay();
        self.refresh_physics_overlay();
    }

    pub fn reset_active_pose(&mut self) {
        self.pose = Arc::clone(&self.rest_pose);
        self.refresh_skeleton_overlay();
        self.refresh_physics_overlay();
    }

    pub fn set_skeleton(&mut self, skeleton: Option<&SkeletonIr>) {
        self.custom_skeleton = skeleton.cloned();
        self.refresh_skeleton_overlay();
    }

    fn refresh_skeleton_overlay(&mut self) {
        let custom = self.custom_skeleton.as_ref().filter(|_| Arc::ptr_eq(&self.pose, &self.rest_pose) || self.pose.bone_edges.is_empty());
        let verts = custom.map(build_skeleton_overlay_vertices)
            .unwrap_or_else(|| build_posed_skeleton_overlay(&self.pose));
        let (buf, count) = upload_overlay_buffer(&self.device, "t2a-vp-xray-vbuf", &verts);
        self.skeleton_buf = buf;
        self.skeleton_vertex_count = count;
    }

    pub fn set_physics_overlay(&mut self, physics: Option<&CharacterPhysicsIr>) {
        self.physics = physics.cloned();
        self.refresh_physics_overlay();
    }

    fn refresh_physics_overlay(&mut self) {
        let verts = self.physics.as_ref().map(|p| build_physics_overlay_for_pose(&self.pose, p)).unwrap_or_default();
        let (buf, count) = upload_overlay_buffer(&self.device, "t2a-vp-phys-vbuf", &verts);
        self.physics_buf = buf;
        self.physics_vertex_count = count;
    }

    fn ensure_depth(&mut self, width: u32, height: u32) {
        if self.depth_target.as_ref().is_some_and(|d| d.width == width && d.height == height) { return; }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("t2a-vp-depth"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.depth_target = Some(DepthTarget { width, height, _texture: texture, view });
    }

    fn draw_primitive<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, prim: &'a GpuPrimitive, pipe: &'a wgpu::RenderPipeline, mat_bg: &'a wgpu::BindGroup) {
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &self.pipes.scene_bg, &[]);
        pass.set_bind_group(1, mat_bg, &[]);
        pass.set_vertex_buffer(0, prim.vertex_buf.slice(..));
        pass.set_index_buffer(prim.index_buf.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..prim.index_count, 0, 0..1);
    }

    pub fn render_to_view(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        camera: &OrbitCamera,
        params: &ViewportRenderParams,
    ) {
        let (w, h) = (width.max(1), height.max(1));
        self.ensure_depth(w, h);
        let depth_ref = &self.depth_target.as_ref().expect("depth target initialized").view;
        let eye = camera.eye_position();
        let view_direction = (eye - glam::Vec3::from(camera.target)).normalize_or_zero();
        let width_m = if params.outline_width_mm > 0. {
            params.outline_width_mm * 0.001
        } else {
            params.outline_strength.max(0.) / 700.
        };
        let grid_cell = if camera.distance > 18.0 { 4.0 } else if camera.distance > 6.0 { 1.0 } else { 0.5 };
        let uniform = SceneUniform {
            view_proj: camera.view_proj(w as f32 / h as f32).to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, grid_cell],
            flags: [
                params.shading_mode as u32,
                u32::from(!self.color_format.is_srgb()),
                u32::from(self.pipes.wireframe_pipe.is_none()),
                params.lighting_preset as u32,
            ],
            overlay_params: [params.xray_opacity.clamp(0.0, 1.0), 0.0, (camera.distance * 12.0).max(24.0), params.exposure.max(0.05)],
            shading_params: [params.rim_strength.max(0.0), width_m, 0.0, 0.0],
            ortho_view: view_direction.extend(f32::from(camera.orthographic)).to_array(),
        };
        self.queue.write_buffer(&self.pipes.scene_uniform_buf, 0, bytemuck::bytes_of(&uniform));

        let clear = wgpu::Color { r: params.clear_color[0], g: params.clear_color[1], b: params.clear_color[2], a: params.clear_color[3] };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("t2a-vp-render-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_ref,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        for prim in &self.primitives {
            let mat = &self.materials[prim.material_index];
            if mat.alpha_mode == MaterialAlphaMode::Blend { continue; }
            let pipe = if params.shading_mode == ShadingMode::Wireframe {
                self.pipes.wireframe_pipe.as_ref().unwrap_or(&self.pipes.double_sided_pipe)
            } else if mat.double_sided {
                &self.pipes.double_sided_pipe
            } else {
                &self.pipes.opaque_pipe
            };
            self.draw_primitive(&mut pass, prim, pipe, &mat.bind_group);
        }

        if params.shading_mode == ShadingMode::MToonCel {
            for prim in &self.primitives {
                let mat = &self.materials[prim.material_index];
                if width_m > 0. || mat.outline_width_m > 0. {
                    pass.set_vertex_buffer(1, prim.hull.buffer.slice(..));
                    self.draw_primitive(&mut pass, prim, &self.pipes.outline_pipe, &mat.bind_group);
                }
            }
        }

        if params.show_grid {
            pass.set_pipeline(&self.pipes.grid_pipe);
            pass.set_bind_group(0, &self.pipes.scene_bg, &[]);
            pass.draw(0..6, 0..1);
        }

        for prim in &self.primitives {
            let mat = &self.materials[prim.material_index];
            if mat.alpha_mode != MaterialAlphaMode::Blend { continue; }
            let pipe = if params.shading_mode == ShadingMode::Wireframe {
                self.pipes.wireframe_pipe.as_ref().unwrap_or(&self.pipes.blend_pipe)
            } else {
                &self.pipes.blend_pipe
            };
            self.draw_primitive(&mut pass, prim, pipe, &mat.bind_group);
        }

        for (enabled, buf_opt, count) in [
            (params.show_skeleton_xray, &self.skeleton_buf, self.skeleton_vertex_count),
            (params.show_physics_overlay, &self.physics_buf, self.physics_vertex_count),
        ] {
            if enabled && count > 0 {
                if let Some(buf) = buf_opt {
                    pass.set_pipeline(&self.pipes.xray_pipe);
                    pass.set_bind_group(0, &self.pipes.scene_bg, &[]);
                    pass.set_vertex_buffer(0, buf.slice(..));
                    pass.draw(0..count, 0..1);
                }
            }
        }
    }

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
        let mut rgba = vec![0u8; (unpadded_bpr as usize) * (height as usize)];
        for y in 0..(height as usize) {
            let (src, dst) = (y * (padded_bpr as usize), y * (unpadded_bpr as usize));
            rgba[dst..dst + (unpadded_bpr as usize)].copy_from_slice(&padded[src..src + (unpadded_bpr as usize)]);
        }
        Ok(rgba)
    }
}

pub fn render_glb_offscreen_png(
    ctx: &GpuContext,
    glb_bytes: &[u8],
    skeleton: Option<&SkeletonIr>,
    width: u32,
    height: u32,
    camera: Option<&OrbitCamera>,
    params: &ViewportRenderParams,
) -> T2aResult<Vec<u8>> {
    let mut renderer = ViewportRenderer::new(Arc::clone(&ctx.device), Arc::clone(&ctx.queue), wgpu::TextureFormat::Rgba8Unorm);
    let bounds = renderer.load_glb(glb_bytes)?;
    renderer.set_skeleton(skeleton);
    let cam = camera.copied().unwrap_or_else(|| OrbitCamera::fit_bounds(&bounds));
    let rgba = renderer.render_offscreen_rgba8(ctx, width, height, &cam, params)?;
    encode_rgba8_png(&rgba, width, height)
}
