pub mod ao;
pub mod bvh;
pub mod camera;
pub mod color;
pub mod device;
pub mod finalize;
mod finalize_meta;
pub mod glb_loader;
mod glb_textures;
mod hull_normals;
pub mod jfa;
mod scene_pose;
pub use scene_pose::{PoseMotionParams, PreviewPose, PrimitiveSkin, ScenePose};
pub use wgpu;
pub mod skeleton_overlay;
pub mod ssaa;
mod uv_raster;
pub mod viewport;
mod viewport_options;
mod viewport_pipelines;

pub const CRATE_NAME: &str = "t2a-gpu";

pub fn supported_backends() -> wgpu::Backends {
    wgpu::Backends::all()
}

pub use ao::{AoBakeOptions, AoBakeResult, GpuAoBaker};
pub use bvh::{
    build_lbvh_from_submeshes, build_lbvh_from_triangles, rasterize_uv_geometry, BvhNode, BvhTri,
    LinearBvh, UvGeometryBuffers,
};
pub use camera::OrbitCamera;
pub use color::{
    compute_coverage_ratio, compute_max_rgb, encode_linear_rgba_to_u8, encode_rgba8_png,
    float_to_u8, fold_uniform_rgba8_4x4, linear_to_srgb, sha256_hex_bytes, srgb_to_linear,
};
pub use device::{adapter_info_to_t2a, backend_label, probe_wgpu_adapter, GpuContext};
pub use finalize::{
    build_material_bake_ir, FinalizedMaterialOutput, MaterialFinalizeOptions, MaterialFinalizer,
};
pub use glb_loader::{
    load_glb_bytes, load_glb_file, CpuTexture, LoadedGlbScene, LoadedMaterial, LoadedPrimitive,
    MeshVertex,
};
pub use jfa::{jfa_step_schedule, JfaChannelsMut, JfaDilator, JfaGpuBuffers, JfaResult};
pub use skeleton_overlay::{
    build_physics_overlay_for_pose, build_physics_overlay_from_scene, build_physics_overlay_vertices,
    build_posed_skeleton_overlay, build_skeleton_overlay_vertices, OverlayVertex,
};
pub use ssaa::{GpuSsaaDownsampler, SsaaDispatchDesc};
pub use viewport::{render_glb_offscreen_png, LightingPreset, ShadingMode, ViewportRenderParams, ViewportRenderer};
