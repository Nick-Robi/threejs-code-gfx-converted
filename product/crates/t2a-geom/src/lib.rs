pub mod conditioner;
pub mod decode;
pub mod laplacian;
mod laplacian_solver;
mod laplacian_tree;
#[path = "manifold.rs"]
mod voxel;
pub mod manifold {
    use crate::ConditionedPart;
    pub use crate::voxel::{is_watertight_manifold, ManifoldOptions};
    use t2a_types::{T2aError, T2aResult};

    pub fn build_manifold_watertight_parts(
        parts: &[ConditionedPart],
        opts: &ManifoldOptions,
    ) -> T2aResult<Vec<ConditionedPart>> {
        if parts.iter().any(|part| {
            part.skin_joints.is_some() || part.skin_weights.is_some()
                || !part.skin_bone_node_ids.is_empty() || part.skin_inverse_bind_matrices.is_some()
        }) {
            return Err(T2aError::Geometry("voxel remesh would discard skin weights".into()));
        }
        crate::voxel::build_manifold_watertight_parts(parts, opts)
    }
}
mod marching_tets;
pub mod mesh_math;
pub mod nedo_solver;
mod shell_winding;
pub mod skeleton;
mod skin_binding;
pub mod tangents;
mod uv_area_weights;
pub mod uv_atlas;
mod uv_chart_adj;
mod uv_charts;
mod uv_cylindrical;
mod uv_obb;
pub mod uv_overlap;
pub mod uv_pack;
pub mod vertex_weld;

use std::collections::BTreeMap;

use t2a_ir::{validate_clay_mesh_ir, validate_skeleton_ir};
use t2a_types::{
    ClayMeshIr, ClaySubmeshIr, ClayTopologyMode, ConditionedSubmeshData, ConversionOptions,
    PivotNormalization, RawSceneExtract, SkeletonIr, T2aError, T2aResult, SCHEMA_VERSION,
};

pub use conditioner::{
    condition_raw_parts, condition_single_part, ConditionOptions, ConditionedPart,
    ConditionedPartsOutput,
};
pub use decode::{
    decode_f32_b64, decode_opt_f32_b64, decode_opt_u16_b64, decode_u16_b64, decode_u32_b64,
    encode_f32_b64, encode_u16_b64, encode_u32_b64, serialize_bake_submesh,
};
pub use laplacian::{
    detect_joint_symmetry_pairs, extract_laplacian_curve_skeleton, LaplacianSkeletonOptions,
    LaplacianSkeletonResult,
};
pub use manifold::{build_manifold_watertight_parts, is_watertight_manifold, ManifoldOptions};
pub use shell_winding::repair_closed_shell_winding;
pub use mesh_math::{
    apply_pivot_to_point, apply_pivot_to_positions, compute_crease_normals,
    compute_pivot_normalization, compute_tight_bounds, mat4_determinant, merge_bounds,
    normal_matrix_from_mat4, normalize_bounds, orthonormal_basis_from_normal, remap_vec_attribute,
    CreaseNormalResult, MIN_TRIANGLE_AREA,
};
pub use skeleton::build_three_tier_skeleton;
pub use tangents::{generate_mikktspace_tangents, generate_tangents_for_submeshes};
pub use uv_atlas::{unwrap_and_pack_dual_uv, DualUvOptions, DualUvOutput};
pub use uv_pack::{
    count_overlapping_rects, pack_charts_skyline, PackOptions, PackRectInput, PackResult,
    PackedChartRect,
};

pub const CRATE_NAME: &str = "t2a-geom";

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionedGeometryOutput {
    pub clay_mesh: ClayMeshIr,
    pub submeshes: Vec<ConditionedSubmeshData>,
    pub skeleton: SkeletonIr,
    pub pivot_normalization: PivotNormalization,
    pub source_vertices: Vec<Vec<u32>>,
    pub overlapping_chart_pairs: usize,
}

pub fn condition_raw_scene(
    raw: &RawSceneExtract,
    opts: &ConversionOptions,
) -> T2aResult<ConditionedGeometryOutput> {
    condition_raw_scene_with_material_resolutions(raw, opts, &BTreeMap::new())
}

pub fn condition_raw_scene_with_material_resolutions(
    raw: &RawSceneExtract,
    opts: &ConversionOptions,
    per_material_resolutions: &BTreeMap<String, u32>,
) -> T2aResult<ConditionedGeometryOutput> {
    skin_binding::check_rig(raw, opts.clay_mode)?;
    let cond_opts = ConditionOptions {
        crease_angle_deg: opts.crease_angle_deg,
        force_recompute_normals: false,
        normalize_pivot: true,
        unit_scale: 1.0,
    };
    let conditioned = condition_raw_parts(&raw.parts, &cond_opts)?;
    let pivot_normalization = conditioned.pivot_normalization;
    let winding_stats = conditioned.winding_stats;

    let topology_parts = match opts.clay_mode {
        ClayTopologyMode::HardSurface | ClayTopologyMode::Quad => conditioned.parts,
        ClayTopologyMode::Manifold => {
            build_manifold_watertight_parts(&conditioned.parts, &ManifoldOptions::default())?
        }
    };

    let res = opts.resolution.pixels();
    let uv_opts = DualUvOptions {
        atlas_width: res,
        atlas_height: res,
        padding_px: (res / 512).clamp(4, 16),
        per_material_resolutions: per_material_resolutions.clone(),
        ..DualUvOptions::default()
    };
    let mut uv_out = unwrap_and_pack_dual_uv(&topology_parts, &uv_opts);
    let tangent_stats = generate_tangents_for_submeshes(&mut uv_out.submeshes);
    let watertight = is_watertight_manifold(&uv_out.submeshes);

    let mut submesh_irs = Vec::with_capacity(uv_out.submeshes.len());
    let mut all_bounds = Vec::with_capacity(uv_out.submeshes.len());
    let mut total_vertices = 0u32;
    let mut total_triangles = 0u32;

    for (i, sub) in uv_out.submeshes.iter().enumerate() {
        let part = &topology_parts[i];
        let vcount = (sub.positions.len() / 3) as u32;
        let tcount = (sub.indices.len() / 3) as u32;
        let bounds = compute_tight_bounds(&sub.positions).unwrap_or(part.bounds);
        all_bounds.push(bounds);
        total_vertices += vcount;
        total_triangles += tcount;
        submesh_irs.push(ClaySubmeshIr {
            id: sub.id.clone(),
            name: sub.name.clone(),
            source_node_id: sub.source_node_id.clone(),
            material_id: sub.material_id.clone(),
            vertex_count: vcount,
            triangle_count: tcount,
            index_count: sub.indices.len() as u32,
            bounds,
            has_source_uv: sub.source_uvs.is_some(),
            has_bake_uv: !sub.bake_uvs.is_empty(),
            has_tangents: sub.tangents.as_ref().is_some_and(|t| !t.is_empty()),
            has_vertex_colors: sub.colors.is_some(),
            negative_scale_repaired: part.negative_scale_repaired,
            displaced_vertex_count: part.displaced_vertex_count,
            xref_summary: uv_out.xref_summaries[i].clone(),
            buffer_layout: None,
        });
    }

    let world_bounds = merge_bounds(&all_bounds);
    let clay_mesh = ClayMeshIr {
        schema_version: SCHEMA_VERSION.to_string(),
        clay_mode: opts.clay_mode,
        total_vertices,
        total_triangles,
        world_bounds,
        is_watertight_manifold: watertight,
        submeshes: submesh_irs,
        displacement_stats: raw.displacement_stats.clone(),
        winding_stats,
        dual_uv: uv_out.metadata,
        tangent_stats,
        instance_stats: raw.instance_stats.clone(),
    };

    let skeleton = build_three_tier_skeleton(&raw.skeleton, &uv_out.submeshes, &pivot_normalization, 24);

    let clay_check = validate_clay_mesh_ir(&clay_mesh);
    if !clay_check.ok {
        return Err(T2aError::Geometry(format!(
            "conditioned ClayMeshIR failed validation: {}",
            clay_check.issues.join("; ")
        )));
    }
    let skel_check = validate_skeleton_ir(&skeleton);
    if !skel_check.ok {
        return Err(T2aError::Geometry(format!(
            "conditioned SkeletonIR failed validation: {}",
            skel_check.issues.join("; ")
        )));
    }

    Ok(ConditionedGeometryOutput {
        clay_mesh,
        submeshes: uv_out.submeshes,
        skeleton,
        pivot_normalization,
        source_vertices: uv_out.source_vertices,
        overlapping_chart_pairs: uv_out.overlapping_chart_pairs,
    })
}
