use glam::Vec3 as GVec3;
use rayon::prelude::*;
use t2a_types::{
    Box3Bounds, Mat4, PivotNormalization, RawScenePart, T2aError, T2aResult, WindingRepairStats,
};

use crate::decode::{decode_f32_b64, decode_opt_f32_b64, decode_u32_b64, decode_vertex_classes};
use crate::mesh_math::{
    apply_pivot_to_positions, compose_remap, compute_crease_normals, compute_pivot_normalization,
    compute_tight_bounds, dmat4_from_mat4, mat4_determinant, merge_bounds, normal_matrix_from_mat4,
    normalize_bounds, remap_vec_attribute, transform_normal, transform_point, MIN_TRIANGLE_AREA,
};
use crate::shell_winding::repair_closed_shell_winding;
use crate::skin_binding::{apply_skin_pivot, Skin};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConditionOptions {
    pub crease_angle_deg: f32,
    pub force_recompute_normals: bool,
    pub normalize_pivot: bool,
    pub unit_scale: f32,
}

impl Default for ConditionOptions {
    fn default() -> Self {
        Self {
            crease_angle_deg: 40.0,
            force_recompute_normals: false,
            normalize_pivot: true,
            unit_scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionedPart {
    pub id: String,
    pub name: String,
    pub source_node_id: String,
    pub material_id: String,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub source_uvs: Option<Vec<f32>>,
    pub colors: Option<Vec<f32>>,
    pub indices: Vec<u32>,
    pub source_vertices: Vec<u32>,
    pub bake_local_positions: Option<Vec<f32>>,
    pub bake_local_normals: Option<Vec<f32>>,
    pub orig_world_matrix: Option<Mat4>,
    pub skin_joints: Option<Vec<u16>>,
    pub skin_weights: Option<Vec<f32>>,
    pub skin_bone_node_ids: Vec<String>,
    pub skin_inverse_bind_matrices: Option<Vec<Mat4>>,
    pub bounds: Box3Bounds,
    pub negative_scale_repaired: bool,
    pub displaced_vertex_count: u32,
    pub flipped_triangles: u32,
    pub recomputed_normals: bool,
    pub stripped_unused_vertex_colors: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionedPartsOutput {
    pub parts: Vec<ConditionedPart>,
    pub world_bounds: Box3Bounds,
    pub pivot_normalization: PivotNormalization,
    pub winding_stats: WindingRepairStats,
}

fn normalize_color_buffer(raw_colors: Option<Vec<f32>>, vcount: usize) -> Option<Vec<f32>> {
    let buf = raw_colors?;
    if buf.len() == vcount * 3 {
        Some(buf)
    } else if buf.len() == vcount * 4 {
        let mut rgb = Vec::with_capacity(vcount * 3);
        for chunk in buf.as_chunks::<4>().0 {
            rgb.extend_from_slice(&chunk[0..3]);
        }
        Some(rgb)
    } else {
        None
    }
}

fn validate_attr(buf: Option<Vec<f32>>, expected_len: usize) -> Option<Vec<f32>> {
    buf.filter(|v| v.len() == expected_len)
}

fn transform_analytical_normals(
    normals: &[f32],
    world_matrix: &Mat4,
) -> Option<Vec<f32>> {
    let normal_mat = normal_matrix_from_mat4(world_matrix)?;
    let mut out = Vec::with_capacity(normals.len());
    for chunk in normals.as_chunks::<3>().0 {
        if !chunk[0].is_finite() || !chunk[1].is_finite() || !chunk[2].is_finite() {
            return None;
        }
        let unit = transform_normal(&normal_mat, [chunk[0], chunk[1], chunk[2]])?;
        out.extend_from_slice(&unit);
    }
    Some(out)
}

pub fn condition_single_part(
    part: &RawScenePart,
    opts: &ConditionOptions,
) -> T2aResult<Option<ConditionedPart>> {
    let raw_positions = decode_f32_b64(&part.positions_b64, "positions")?;
    if raw_positions.len() % 3 != 0 {
        return Err(T2aError::Geometry(format!(
            "part '{}' positions length {} is not divisible by 3",
            part.id,
            raw_positions.len()
        )));
    }
    let raw_vcount = raw_positions.len() / 3;
    let raw_indices = decode_u32_b64(&part.indices_b64, "indices")?;
    let mut skin = Skin::decode(part, &raw_positions, &raw_indices)?;
    let raw_classes = decode_vertex_classes(part, raw_vcount)?;
    if raw_vcount == 0 || raw_indices.len() < 3 {
        return Ok(None);
    }

    let decode = |data: &Option<String>, label: &str| -> T2aResult<_> {
        let values = decode_opt_f32_b64(data.as_deref(), label)?;
        if skin.is_some() && values.iter().flatten().any(|v| !v.is_finite()) {
            return Err(T2aError::Geometry(format!("nonfinite skin attribute '{label}'")));
        }
        Ok(values)
    };
    let raw_normals = validate_attr(decode(&part.normals_b64, "normals")?, raw_vcount * 3);
    let raw_source_uvs = validate_attr(decode(&part.uvs_b64, "uvs")?, raw_vcount * 2);
    let raw_bake_local_pos = validate_attr(
        decode(&part.bake_local_positions_b64, "bake_local_positions")?,
        raw_vcount * 3,
    );
    let raw_bake_local_norm = validate_attr(
        decode(&part.bake_local_normals_b64, "bake_local_normals")?,
        raw_vcount * 3,
    );
    let decoded_colors = normalize_color_buffer(decode(&part.colors_b64, "colors")?, raw_vcount);
    let keep_colors = part.baked_instance_color || part.material_vertex_colors;
    // WHY(spec): glTF 2.0 multiplies COLOR_0 by baseColorTexture so unused vertex colors cause darkening.
    let stripped_unused_vertex_colors = !keep_colors && decoded_colors.is_some();
    let raw_colors = if keep_colors { decoded_colors } else { None };

    let world_mat = dmat4_from_mat4(&part.world_matrix);
    let det = mat4_determinant(&part.world_matrix);
    let negative_scale = det.is_finite() && det < 0.0;

    let mut world_positions = Vec::with_capacity(raw_positions.len());
    for chunk in raw_positions.as_chunks::<3>().0 {
        let p = transform_point(&world_mat, [chunk[0], chunk[1], chunk[2]]);
        if skin.is_some() && !p.iter().all(|v| v.is_finite()) {
            return Err(T2aError::Geometry("nonfinite world skin position".into()));
        }
        world_positions.extend_from_slice(&p);
    }

    let mut filtered_indices = Vec::with_capacity(raw_indices.len());
    let mut flipped_triangles = 0u32;
    for tri in raw_indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= raw_vcount || i1 >= raw_vcount || i2 >= raw_vcount {
            continue;
        }
        if i0 == i1 || i1 == i2 || i2 == i0 {
            continue;
        }
        let p0 = GVec3::from_slice(&world_positions[i0 * 3..i0 * 3 + 3]);
        let p1 = GVec3::from_slice(&world_positions[i1 * 3..i1 * 3 + 3]);
        let p2 = GVec3::from_slice(&world_positions[i2 * 3..i2 * 3 + 3]);
        if !p0.is_finite() || !p1.is_finite() || !p2.is_finite() {
            continue;
        }
        let area = 0.5 * (p1 - p0).cross(p2 - p0).length();
        if !area.is_finite() || area <= MIN_TRIANGLE_AREA {
            continue;
        }
        if negative_scale {
            filtered_indices.push(tri[0]);
            filtered_indices.push(tri[2]);
            filtered_indices.push(tri[1]);
            flipped_triangles += 1;
        } else {
            filtered_indices.push(tri[0]);
            filtered_indices.push(tri[1]);
            filtered_indices.push(tri[2]);
        }
    }

    if filtered_indices.is_empty() {
        if skin.is_some() {
            return Err(T2aError::Geometry(format!("empty skin geometry '{}'", part.id)));
        }
        return Ok(None);
    }

    let mut old_to_new = vec![u32::MAX; raw_vcount];
    let mut new_to_old = Vec::with_capacity(raw_vcount);
    for idx in &mut filtered_indices {
        let old = *idx as usize;
        if old_to_new[old] == u32::MAX {
            old_to_new[old] = new_to_old.len() as u32;
            new_to_old.push(*idx);
        }
        *idx = old_to_new[old];
    }

    let mut positions = remap_vec_attribute(&world_positions, 3, &new_to_old);
    let compacted_normals = raw_normals
        .as_deref()
        .map(|n| remap_vec_attribute(n, 3, &new_to_old));
    let mut source_uvs = raw_source_uvs
        .as_deref()
        .map(|u| remap_vec_attribute(u, 2, &new_to_old));
    let mut colors = raw_colors
        .as_deref()
        .map(|c| remap_vec_attribute(c, 3, &new_to_old));
    let mut bake_local_positions = raw_bake_local_pos
        .as_deref()
        .map(|p| remap_vec_attribute(p, 3, &new_to_old));
    let mut bake_local_normals = raw_bake_local_norm
        .as_deref()
        .map(|n| remap_vec_attribute(n, 3, &new_to_old));
    if let Some(skin) = &mut skin {
        skin.remap(&new_to_old);
    }
    let mut source_vertices = new_to_old;

    let allow_preserve = (part.displaced_vertex_count == 0 || !part.material_mutates_vertex_normals)
        && !opts.force_recompute_normals;

    let preserved = if allow_preserve {
        compacted_normals
            .as_deref()
            .and_then(|n| transform_analytical_normals(n, &part.world_matrix))
    } else {
        None
    };

    let (mut normals, mut indices, recomputed_normals) = if let Some(valid_normals) = preserved {
        (valid_normals, filtered_indices, false)
    } else {
        let crease = compute_crease_normals(&positions, &filtered_indices, opts.crease_angle_deg);
        let unchanged = crease.vertex_remap.len() == positions.len() / 3
            && crease
                .vertex_remap
                .iter()
                .enumerate()
                .all(|(i, &v)| v as usize == i);
        if !unchanged {
            positions = remap_vec_attribute(&positions, 3, &crease.vertex_remap);
            source_uvs = source_uvs
                .as_deref()
                .map(|u| remap_vec_attribute(u, 2, &crease.vertex_remap));
            colors = colors
                .as_deref()
                .map(|c| remap_vec_attribute(c, 3, &crease.vertex_remap));
            bake_local_positions = bake_local_positions
                .as_deref()
                .map(|p| remap_vec_attribute(p, 3, &crease.vertex_remap));
            bake_local_normals = bake_local_normals
                .as_deref()
                .map(|n| remap_vec_attribute(n, 3, &crease.vertex_remap));
            if let Some(skin) = &mut skin {
                skin.remap(&crease.vertex_remap);
            }
            source_vertices = compose_remap(&source_vertices, &crease.vertex_remap);
        }
        (crease.normals, crease.indices, true)
    };

    let shell_flipped = repair_closed_shell_winding(&positions, &mut indices, Some(&mut normals));
    flipped_triangles += shell_flipped;

    let classes = raw_classes.map(|c| compose_remap(&c, &source_vertices));
    let welded = crate::vertex_weld::weld_identical_part_vertices(
        &crate::vertex_weld::VertexWeldBuffers {
            positions: &positions,
            normals: &normals,
            indices: &indices,
            source_uvs: source_uvs.as_deref(),
            colors: colors.as_deref(),
            bake_local_positions: bake_local_positions.as_deref(),
            bake_local_normals: bake_local_normals.as_deref(),
            skin_joints: skin.as_ref().map(|s| s.joints.as_slice()),
            skin_weights: skin.as_ref().map(|s| s.weights.as_slice()),
            vertex_classes: classes.as_deref(),
        },
    );
    let positions = welded.positions;
    let normals = welded.normals;
    let indices = welded.indices;
    let source_uvs = welded.source_uvs;
    let colors = welded.colors;
    let bake_local_positions = welded.bake_local_positions;
    let bake_local_normals = welded.bake_local_normals;
    let skin_joints = welded.skin_joints;
    let skin_weights = welded.skin_weights;

    let bounds = compute_tight_bounds(&positions).ok_or_else(|| {
        T2aError::Geometry(format!("part '{}' produced empty finite bounds", part.id))
    })?;

    Ok(Some(ConditionedPart {
        id: part.id.clone(),
        name: part.name.clone(),
        source_node_id: part.source_node_id.clone(),
        material_id: part.material_id.clone(),
        positions,
        normals,
        source_uvs,
        colors,
        indices,
        source_vertices: compose_remap(&source_vertices, &welded.vertex_remap),
        bake_local_positions,
        bake_local_normals,
        orig_world_matrix: Some(part.world_matrix),
        skin_joints,
        skin_weights,
        skin_bone_node_ids: part.skin_bone_node_ids.clone(),
        skin_inverse_bind_matrices: skin.map(|s| s.matrices),
        bounds,
        negative_scale_repaired: (negative_scale && flipped_triangles > 0) || shell_flipped > 0,
        displaced_vertex_count: part.displaced_vertex_count,
        flipped_triangles,
        recomputed_normals,
        stripped_unused_vertex_colors,
    }))
}

pub fn condition_raw_parts(
    raw_parts: &[RawScenePart],
    opts: &ConditionOptions,
) -> T2aResult<ConditionedPartsOutput> {
    let results: T2aResult<Vec<Option<ConditionedPart>>> = raw_parts
        .par_iter()
        .map(|part| condition_single_part(part, opts))
        .collect();
    let mut parts: Vec<ConditionedPart> = results?.into_iter().flatten().collect();
    if parts.is_empty() {
        return Err(T2aError::Geometry(
            "no valid non-degenerate geometry parts remained after conditioning".to_string(),
        ));
    }

    let part_bounds: Vec<Box3Bounds> = parts.iter().map(|p| p.bounds).collect();
    let raw_world_bounds = merge_bounds(&part_bounds);
    let pivot_normalization =
        compute_pivot_normalization(&raw_world_bounds, opts.unit_scale, opts.normalize_pivot);

    parts.par_iter_mut().try_for_each(|part| {
        apply_pivot_to_positions(&mut part.positions, &pivot_normalization);
        part.bounds = normalize_bounds(&part.bounds, &pivot_normalization);
        apply_skin_pivot(part, &pivot_normalization)
    })?;

    let mut flipped_mesh_count = 0u32;
    let mut flipped_triangle_count = 0u32;
    let mut recomputed_normal_mesh_count = 0u32;
    let mut stripped_unused_vertex_colors_count = 0u32;
    for part in &parts {
        if part.negative_scale_repaired {
            flipped_mesh_count += 1;
            flipped_triangle_count += part.flipped_triangles;
        }
        if part.recomputed_normals {
            recomputed_normal_mesh_count += 1;
        }
        if part.stripped_unused_vertex_colors {
            stripped_unused_vertex_colors_count += 1;
        }
    }

    let world_bounds = pivot_normalization.normalized_bounds;
    Ok(ConditionedPartsOutput {
        parts,
        world_bounds,
        pivot_normalization,
        winding_stats: WindingRepairStats {
            inspected_mesh_count: raw_parts.len() as u32,
            flipped_mesh_count,
            flipped_triangle_count,
            recomputed_normal_mesh_count,
            crease_angle_deg: opts.crease_angle_deg,
            stripped_unused_vertex_colors_count,
        },
    })
}
