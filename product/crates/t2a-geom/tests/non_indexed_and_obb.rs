use std::time::Instant;

use glam::Vec3 as GVec3;
use t2a_geom::{condition_raw_scene, encode_f32_b64, encode_u32_b64};
use t2a_types::{
    Box3Bounds, ConversionOptions, DisplacementReadbackStats, ForwardAxis, InstanceExpansionStats,
    Mat4, PivotNormalization, RawSceneExtract, RawScenePart, SkeletonExtractionMethod, SkeletonIr,
    UpAxis, SCHEMA_VERSION,
};

fn id_mat4() -> Mat4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn make_scene(parts: Vec<RawScenePart>) -> RawSceneExtract {
    RawSceneExtract {
        parts,
        materials: Vec::new(),
        instance_stats: InstanceExpansionStats::default(),
        displacement_stats: DisplacementReadbackStats::default(),
        skeleton: SkeletonIr {
            schema_version: SCHEMA_VERSION.to_string(),
            root_node_id: String::new(),
            extraction_method: SkeletonExtractionMethod::LaplacianContraction,
            pivot_normalization: PivotNormalization {
                original_min_y: 0.0,
                translation_offset: [0.0; 3],
                unit_scale: 1.0,
                up_axis: UpAxis::PlusY,
                forward_axis: ForwardAxis::MinusZ,
                normalized_bounds: Box3Bounds { min: [0.0; 3], max: [0.0; 3] },
            },
            nodes: Vec::new(),
            primitive_spines: Vec::new(),
            curve_skeleton_joints: Vec::new(),
            symmetry_pairs: Vec::new(),
        },
    }
}

fn make_part(id: &str, pos: &[f32], norm: &[f32], idx: &[u32]) -> RawScenePart {
    RawScenePart {
        vertex_class_b64: None,
        id: id.to_string(),
        name: id.to_string(),
        source_node_id: format!("node_{id}"),
        material_id: "mat_hero".to_string(),
        world_matrix: id_mat4(),
        baked_instance_color: false,
        material_vertex_colors: false,
        material_mutates_vertex_normals: false,
        displaced_vertex_count: 0,
        vertex_count: (pos.len() / 3) as u32,
        triangle_count: (idx.len() / 3) as u32,
        positions_b64: encode_f32_b64(pos),
        normals_b64: Some(encode_f32_b64(norm)),
        bake_local_positions_b64: None,
        bake_local_normals_b64: None,
        uvs_b64: None,
        colors_b64: None,
        indices_b64: encode_u32_b64(idx),
        skin_joints_b64: None,
        skin_weights_b64: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

#[test]
fn non_indexed_50k_hero_clusters_into_smooth_charts_without_shattering() {
    let (su, sv) = (160usize, 160usize);
    let mut grid_pos = Vec::with_capacity((su + 1) * (sv + 1));
    let mut grid_norm = Vec::with_capacity((su + 1) * (sv + 1));
    for iv in 0..=sv {
        let phi = (iv as f32 / sv as f32) * std::f32::consts::TAU;
        for iu in 0..=su {
            let theta = (iu as f32 / su as f32) * std::f32::consts::TAU;
            let r = 1.6 + 0.55 * phi.cos();
            grid_pos.push([r * theta.cos(), 0.55 * phi.sin() + 0.6, r * theta.sin()]);
            grid_norm.push([phi.cos() * theta.cos(), phi.sin(), phi.cos() * theta.sin()]);
        }
    }
    let tris = su * sv * 2;
    let mut pos = Vec::with_capacity(tris * 9);
    let mut norm = Vec::with_capacity(tris * 9);
    let mut idx = Vec::with_capacity(tris * 3);
    let s = su + 1;
    let mut v_cursor = 0u32;
    for iv in 0..sv {
        for iu in 0..su {
            let (a, b, c, d) = (iv * s + iu, iv * s + iu + 1, (iv + 1) * s + iu + 1, (iv + 1) * s + iu);
            for tri in [[a, b, c], [a, c, d]] {
                for &g in &tri {
                    pos.extend_from_slice(&grid_pos[g]);
                    norm.extend_from_slice(&grid_norm[g]);
                    idx.push(v_cursor);
                    v_cursor += 1;
                }
            }
        }
    }
    assert_eq!(pos.len() / 3, 153_600);

    let t0 = Instant::now();
    let out = condition_raw_scene(
        &make_scene(vec![make_part("non_idx_50k", &pos, &norm, &idx)]),
        &ConversionOptions::default(),
    )
    .unwrap();
    let elapsed = t0.elapsed();

    assert_eq!(out.clay_mesh.total_triangles, 51_200);
    assert!(
        out.clay_mesh.dual_uv.chart_count <= 64,
        "non-indexed 50k mesh shattered into {} charts",
        out.clay_mesh.dual_uv.chart_count
    );
    assert_eq!(out.clay_mesh.dual_uv.out_of_bounds_uv_count, 0);
    assert_eq!(out.overlapping_chart_pairs, 0);
    assert!(out.clay_mesh.dual_uv.fill_ratio > 0.35);
    assert_eq!(out.clay_mesh.tangent_stats.degenerate_tangent_count, 0);
    assert!(elapsed.as_secs_f64() < 3.0, "non-indexed 50k took {:.3}s", elapsed.as_secs_f64());
}

#[test]
fn non_indexed_double_sided_and_rotated_panel_pack_cleanly() {
    let angle = 30.0f32.to_radians();
    let (ca, sa) = (angle.cos(), angle.sin());
    let rot = |x: f32, y: f32, z: f32| [x * ca - y * sa, x * sa + y * ca, z];
    let q = [rot(0.0, 0.0, 0.0), rot(1.2, 0.0, 0.0), rot(1.2, 0.4, 0.0), rot(0.0, 0.4, 0.0)];

    let mut pos = Vec::new();
    let mut norm = Vec::new();
    let mut idx = Vec::new();
    let mut push_tri = |a: [f32; 3], b: [f32; 3], c: [f32; 3], n: [f32; 3]| {
        let base = (pos.len() / 3) as u32;
        for p in [a, b, c] {
            pos.extend_from_slice(&p);
            norm.extend_from_slice(&n);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2]);
    };
    push_tri(q[0], q[1], q[2], [0.0, 0.0, 1.0]);
    push_tri(q[0], q[2], q[3], [0.0, 0.0, 1.0]);
    push_tri(q[0], q[2], q[1], [0.0, 0.0, -1.0]);
    push_tri(q[0], q[3], q[2], [0.0, 0.0, -1.0]);

    let out = condition_raw_scene(
        &make_scene(vec![make_part("rot_double_panel", &pos, &norm, &idx)]),
        &ConversionOptions::default(),
    )
    .unwrap();
    assert_eq!(out.clay_mesh.dual_uv.chart_count, 2);
    assert_eq!(out.overlapping_chart_pairs, 0);
    assert_eq!(out.clay_mesh.dual_uv.out_of_bounds_uv_count, 0);

    let sub = &out.submeshes[0];
    for tri in sub.indices.as_chunks::<3>().0 {
        let uv = |k: usize| [sub.bake_uvs[tri[k] as usize * 2], sub.bake_uvs[tri[k] as usize * 2 + 1]];
        let edges = [(uv(0), uv(1)), (uv(1), uv(2)), (uv(2), uv(0))];
        let aligned = edges
            .iter()
            .filter(|(a, b)| (a[0] - b[0]).abs() < 1.0e-4 || (a[1] - b[1]).abs() < 1.0e-4)
            .count();
        assert_eq!(aligned, 2, "rotated 30-deg rectangular panel must align to OBB axes");
        let n = GVec3::from_slice(&sub.normals[tri[0] as usize * 3..tri[0] as usize * 3 + 3]);
        let t = GVec3::from_slice(&sub.tangents.as_ref().unwrap()[tri[0] as usize * 4..tri[0] as usize * 4 + 3]);
        assert!((t.length() - 1.0).abs() < 1.0e-4 && t.dot(n).abs() < 1.0e-4);
    }
}
