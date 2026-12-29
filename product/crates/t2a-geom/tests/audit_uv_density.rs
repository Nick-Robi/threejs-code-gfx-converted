use t2a_geom::{compute_tight_bounds, unwrap_and_pack_dual_uv, ConditionedPart, DualUvOptions};

fn islands(material: &str, count: u32) -> ConditionedPart {
    let mut positions = Vec::new();
    for index in 0..count {
        let x = index as f32 * 2.;
        positions.extend([x, 0., 0., x + 1., 0., 0., x, 1., 0.]);
    }
    ConditionedPart {
        id: material.into(),
        name: material.into(),
        source_node_id: material.into(),
        material_id: material.into(),
        bounds: compute_tight_bounds(&positions).unwrap(),
        positions,
        normals: [0., 0., 1.].repeat(3 * count as usize),
        indices: (0..3 * count).collect(),
        source_vertices: vec![],
        source_uvs: None,
        colors: None,
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: vec![],
        skin_inverse_bind_matrices: None,
        negative_scale_repaired: false,
        displaced_vertex_count: 0,
        flipped_triangles: 0,
        recomputed_normals: false,
        stripped_unused_vertex_colors: false,
    }
}

#[test]
fn aggregate_density_requires_a_scale_for_every_material() {
    let options = DualUvOptions {
        atlas_width: 16,
        atlas_height: 16,
        ..Default::default()
    };
    let pack = |parts: &[ConditionedPart]| unwrap_and_pack_dual_uv(parts, &options);
    let normal = pack(&[islands("a", 1), islands("b", 2)]);
    assert!(normal.metadata.texels_per_unit > 0.);
    let grid = pack(&[islands("a", 257)]);
    assert_eq!(grid.metadata.chart_count, 257);
    assert!((grid.metadata.fill_ratio - 0.81 * 257. / 272.).abs() < 1e-5);
    assert_eq!(grid.metadata.texels_per_unit, 0.);
    for (a, b) in [(1, 257), (257, 1)] {
        let mixed = pack(&[islands("a", a), islands("b", b)]);
        assert_eq!(mixed.metadata.chart_count, 258);
        assert_eq!(mixed.metadata.texels_per_unit, 0.);
        assert_eq!(mixed.overlapping_chart_pairs, 0);
    }
}
