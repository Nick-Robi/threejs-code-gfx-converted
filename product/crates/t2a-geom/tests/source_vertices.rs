use t2a_geom::conditioner::{condition_raw_parts, ConditionOptions, ConditionedPart};
use t2a_geom::{encode_f32_b64, encode_u32_b64, unwrap_and_pack_dual_uv, DualUvOptions};
use t2a_types::RawScenePart;

const QUAD_SOUP: [f32; 18] = [
    0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0,
];

fn quad(classes: Option<Vec<u32>>) -> RawScenePart {
    RawScenePart {
        vertex_class_b64: classes.map(|c| encode_u32_b64(&c)),
        id: "quad".into(),
        name: "quad".into(),
        source_node_id: "node".into(),
        material_id: "mat".into(),
        world_matrix: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        baked_instance_color: false,
        material_vertex_colors: false,
        material_mutates_vertex_normals: false,
        displaced_vertex_count: 0,
        vertex_count: 6,
        triangle_count: 2,
        positions_b64: encode_f32_b64(&QUAD_SOUP),
        normals_b64: Some(encode_f32_b64(&[0.0, 0.0, 1.0].repeat(6))),
        bake_local_positions_b64: None,
        bake_local_normals_b64: None,
        uvs_b64: None,
        colors_b64: None,
        indices_b64: encode_u32_b64(&[0, 1, 2, 3, 4, 5]),
        skin_joints_b64: None,
        skin_weights_b64: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

fn condition(classes: Option<Vec<u32>>) -> ConditionedPart {
    let mut out = condition_raw_parts(&[quad(classes)], &ConditionOptions::default()).unwrap();
    out.parts.remove(0)
}

#[test]
fn coincident_vertices_weld_only_inside_one_class() {
    assert_eq!(condition(None).source_vertices.len(), 4);
    assert_eq!(condition(Some(vec![0, 1, 2, 0, 2, 3])).source_vertices.len(), 4);
    assert_eq!(condition(Some(vec![0, 1, 2, 9, 2, 3])).source_vertices.len(), 5);
}

#[test]
fn a_class_list_of_the_wrong_length_is_rejected() {
    let bad = condition_raw_parts(&[quad(Some(vec![0, 1]))], &ConditionOptions::default());
    assert!(bad.unwrap_err().to_string().contains("vertex classes"));
}

#[test]
fn every_atlas_vertex_points_back_at_its_own_source_position() {
    let part = condition(Some(vec![0, 1, 2, 9, 2, 3]));
    let atlas = unwrap_and_pack_dual_uv(&[part], &DualUvOptions::default());
    let (sub, sources) = (&atlas.submeshes[0], &atlas.source_vertices[0]);
    assert_eq!(sources.len(), sub.positions.len() / 3);
    let offset = [sub.positions[0], sub.positions[1]];
    let first = sources[0] as usize * 3;
    for (v, &src) in sources.iter().enumerate() {
        for axis in 0..2 {
            let moved = sub.positions[v * 3 + axis] - offset[axis];
            let original = QUAD_SOUP[src as usize * 3 + axis] - QUAD_SOUP[first + axis];
            assert!((moved - original).abs() < 1.0e-6, "vertex {v} maps to {src}");
        }
    }
}
