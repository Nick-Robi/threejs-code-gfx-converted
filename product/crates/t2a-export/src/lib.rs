pub mod blender;
pub mod blender_plan;
pub mod channel_packer;
pub mod engine_scripts;
pub mod glb_accessors;
pub mod glb_extensions;
pub mod glb_image_opt;
mod glb_image_roles;
pub mod glb_instancing;
pub mod glb_lod_prune;
pub mod glb_materials;
pub mod glb_merge;
mod glb_merge_ops;
pub mod glb_validate;
pub mod glb_writer;
pub mod gltfpack;
mod gltfpack_exec;
pub mod lod_chain;
mod lod_geometry;
mod lod_glb_io;
pub mod lod_plan;
mod lod_proximity;
mod lod_topology;
pub mod native_package;
pub mod native_spirv;
pub mod native_unity;
pub mod packager;
pub mod physics_scripts;
pub mod pixel_ops;
mod preset_material_guard;
pub mod r3f_component;
pub mod r3f_view_rim;
pub mod recipe;
pub mod skeleton_math;
pub mod skeleton_nodes;
pub mod surface_bake;
mod skin_binding;
mod vrm_morphs;
pub mod vrm_writer;

pub const CRATE_NAME: &str = "t2a-export";

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub use blender::{
    discover_blender, parse_blender_json_marker, plan_export_partitions, resolve_blender_script,
    run_blender_asset_audit, run_blender_convert_engines, run_blender_quad_clay_bake,
    BlenderAuditRequest, BlenderBridgeConfig, BlenderConvertReport, BlenderConvertRequest,
    BlenderQuadBakeReport, BlenderQuadBakeRequest, ExportPartitionPlan, GltfpackPartitionJob,
    DEFAULT_WIN_BLENDER_52,
};
pub use channel_packer::{
    downscale_rgba_box_max_res, extract_grayscale_channel, flip_normal_green_dx,
    pack_roblox_textures, pack_ue5_orm_image, pack_ue5_textures, pack_unity_hdrp_mask_map,
    pack_unity_textures, pack_unity_urp_metallic_smoothness, resize_rgba_box,
    verify_roblox_uv0_bounds, RobloxMaterialPacked, RobloxPackedTextures, Ue5PackedTextures,
    UnityPackedTextures, UvBoundsReport, ROBLOX_DEFAULT_MAX_RES,
};
pub use engine_scripts::{
    allocate_unique_material_names, render_ue5_interchange_script,
    render_unity_import_postprocessor, sanitize_material_stem, write_ue5_interchange_script,
    write_unity_import_postprocessor,
};
pub use glb_image_opt::{
    optimize_glb_images, optimize_glb_images_bytes, optimize_glb_images_bytes_with_budget,
    optimize_glb_images_with_budget, GlbImageBudget, GlbImageOptReport,
};
pub use glb_instancing::{apply_ext_mesh_gpu_instancing, GlbInstancingReport};
pub use glb_merge::{consolidate_static_submeshes_by_material, prune_consolidated_skeleton};
pub use glb_validate::validate_canonical_glb;
pub use glb_writer::{
    write_canonical_glb, write_canonical_glb_to_file, CanonicalGlbInput, CanonicalGlbOutput,
};
pub use gltfpack::{
    build_gltfpack_args, build_gltfpack_lod_args, discover_gltfpack, guard_reject_vrm,
    needs_long_path_staging, prune_degenerate_lod_triangles, run_gltfpack_lod,
    run_gltfpack_preset, validate_gltfpack_args, GltfpackOptions, GltfpackRunResult,
    WINDOWS_LONG_PATH_THRESHOLD,
};
pub use lod_chain::{
    audit_lod_glb, build_lod_level, generate_lod_chain, LodChainReport, LodChainRequest,
    LodLevelReport, LodSimplifier,
};
pub use lod_plan::{
    lod_image_budget, qualifies_for_lods, LodLevelSpec, LOD_LEVEL_SPECS, LOD_MIN_SOURCE_TRIANGLES,
};
pub use lod_topology::LodDefectKind;
pub use packager::{
    build_and_write_manifest, collect_allowlisted_bundle_files, is_allowed_bundle_rel_path,
    package_deterministic_zip, BundleManifestInput, CollectedBundleFiles, ZipPackageResult,
    ALLOWED_TOP_LEVEL_DIRS, ALLOWED_TOP_LEVEL_FILES,
};
pub use pixel_ops::resize_rgba_box_srgb;
pub use r3f_component::{
    render_r3f_component_tsx, sanitize_component_name, write_r3f_component_bundle,
    R3fComponentBundle,
};
pub use recipe::{
    build_cli_command, build_headless_recipe, render_reproduce_ps1, render_reproduce_sh,
    write_recipe_bundle, RecipeBuildInput, RecipeBundlePaths,
};
pub use skeleton_nodes::{
    append_skeleton_nodes, append_skeleton_nodes_detailed, compute_parent_relative_trs,
    rigid_inverse_local, spine_sample_frame_quat, trs_to_mat4, SkeletonBuildOutput,
};
pub use vrm_writer::embed_t2a_physics_glb;
