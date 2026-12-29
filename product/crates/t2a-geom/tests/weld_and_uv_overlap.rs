use t2a_geom::conditioner::{condition_raw_parts, ConditionOptions};
use t2a_geom::{encode_f32_b64, encode_u32_b64, unwrap_and_pack_dual_uv, DualUvOptions};
use t2a_types::RawScenePart;

#[test]
fn condition_single_part_welds_non_indexed_smooth_soup_preserving_creases_and_uv_seams() {
    let raw_positions = vec![
        0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0,
        0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0,
        0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0,
    ];
    let raw_normals = vec![
        0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
        0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
    ];
    let raw_uvs = vec![
        0.0, 0.0, 1.0, 0.0, 1.0, 1.0,
        0.0, 0.0, 1.0, 1.0, 0.0, 1.0,
        0.0, 0.5, 1.0, 0.5, 1.0, 1.0,
    ];
    let part = RawScenePart {
        vertex_class_b64: None,
        id: "weld_seam_test".to_string(),
        name: "weld_seam_test".to_string(),
        source_node_id: "node_weld".to_string(),
        material_id: "mat".to_string(),
        world_matrix: [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ],
        baked_instance_color: false,
        material_vertex_colors: false,
        material_mutates_vertex_normals: false,
        displaced_vertex_count: 0,
        vertex_count: 9,
        triangle_count: 3,
        positions_b64: encode_f32_b64(&raw_positions),
        normals_b64: Some(encode_f32_b64(&raw_normals)),
        bake_local_positions_b64: None,
        bake_local_normals_b64: None,
        uvs_b64: Some(encode_f32_b64(&raw_uvs)),
        colors_b64: None,
        indices_b64: encode_u32_b64(&[0, 1, 2, 3, 4, 5, 6, 7, 8]),
        skin_joints_b64: None,
        skin_weights_b64: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    };
    let conditioned = condition_raw_parts(&[part], &ConditionOptions::default()).expect("condition");
    assert_eq!(conditioned.parts.len(), 1);
    let p = &conditioned.parts[0];
    let vcount = p.positions.len() / 3;
    assert_eq!(vcount, 7, "expected 4 shared smooth top verts + 3 crease front verts");
    assert_eq!(p.indices.len(), 9);
}

#[test]
fn overlapping_overhang_chart_splits_to_zero_2d_uv_overlap() {
    let raw_positions = vec![
        0.0, 0.2, 0.0, 1.0, 0.2, 0.0, 1.0, 0.2, 1.0,
        0.0, 0.2, 0.0, 1.0, 0.2, 1.0, 0.0, 0.2, 1.0,
        0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0,
        0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0,
    ];
    let raw_normals = vec![
        0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
        0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
        0.0, 0.96, 0.28, 0.0, 0.96, 0.28, 0.0, 0.96, 0.28,
        0.0, 0.96, 0.28, 0.0, 0.96, 0.28, 0.0, 0.96, 0.28,
    ];
    let raw = RawScenePart {
        vertex_class_b64: None,
        id: "overhang".to_string(),
        name: "overhang".to_string(),
        source_node_id: "node_overhang".to_string(),
        material_id: "mat".to_string(),
        world_matrix: [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ],
        baked_instance_color: false,
        material_vertex_colors: false,
        material_mutates_vertex_normals: false,
        displaced_vertex_count: 0,
        vertex_count: 12,
        triangle_count: 4,
        positions_b64: encode_f32_b64(&raw_positions),
        normals_b64: Some(encode_f32_b64(&raw_normals)),
        bake_local_positions_b64: None,
        bake_local_normals_b64: None,
        uvs_b64: None,
        colors_b64: None,
        indices_b64: encode_u32_b64(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
        skin_joints_b64: None,
        skin_weights_b64: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    };
    let conditioned = condition_raw_parts(&[raw], &ConditionOptions::default()).expect("condition");
    let res = unwrap_and_pack_dual_uv(&conditioned.parts, &DualUvOptions::default());
    assert_eq!(res.submeshes.len(), 1);
    let sm = &res.submeshes[0];
    let mut tri_uvs = Vec::new();
    for tri in sm.indices.as_chunks::<3>().0 {
        let a = tri[0] as usize * 2;
        let b = tri[1] as usize * 2;
        let c = tri[2] as usize * 2;
        tri_uvs.push([
            sm.bake_uvs[a], sm.bake_uvs[a + 1],
            sm.bake_uvs[b], sm.bake_uvs[b + 1],
            sm.bake_uvs[c], sm.bake_uvs[c + 1],
        ]);
    }
    assert!(
        t2a_geom::uv_overlap::find_2d_overlap_stats(&tri_uvs).is_none(),
        "UV0 triangles must have strictly zero 2D interior overlap"
    );
}
