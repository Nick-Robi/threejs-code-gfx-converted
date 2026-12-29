use t2a_geom::nedo_solver::{BodyCollider, NedoClothSolver};
use t2a_geom::{
    compute_crease_normals, is_watertight_manifold, pack_charts_skyline, PackOptions, PackRectInput,
};
use t2a_types::{CharacterPhysicsIr, ConditionedSubmeshData};

fn tet(x: f32, s: f32) -> ConditionedSubmeshData {
    ConditionedSubmeshData {
        id: "tet".into(),
        name: "shell".into(),
        source_node_id: "root".into(),
        material_id: "mat".into(),
        positions: vec![x, 0., 0., x + s, 0., 0., x, s, 0., x, 0., s],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        normals: vec![],
        bake_uvs: vec![],
        source_uvs: None,
        tangents: None,
        colors: None,
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: vec![],
        skin_inverse_bind_matrices: None,
    }
}

#[test]
fn welded_vertices_require_a_single_face_fan() {
    let shell = tet(0., 1.);
    assert!(is_watertight_manifold(std::slice::from_ref(&shell)));
    assert!(is_watertight_manifold(&[shell.clone(), tet(-1., -1.)]));
    let mut reversed = shell.clone();
    reversed.indices.swap(1, 2);
    assert!(!is_watertight_manifold(&[reversed]));
    let mut open = shell.clone();
    open.indices.truncate(9);
    assert!(!is_watertight_manifold(&[open]));
    assert!(!is_watertight_manifold(&[shell, tet(0., -1.)]));
}

#[test]
fn crease_smoothing_respects_both_extremes_in_any_order() {
    let mut positions = vec![0., 0., 0., 1., 0., 0.];
    for degrees in [0.0_f32, 30., -30.] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        positions.extend([0., cos, sin]);
    }
    let mut dense = [0, 1, 2].repeat(48);
    dense.extend([0, 1, 3]);
    let near = compute_crease_normals(&positions, &dense, 40.);
    assert_eq!(near.vertex_remap.len(), 4);
    dense.extend([0, 1, 4]);
    let split = compute_crease_normals(&positions, &dense, 40.);
    assert!(split.vertex_remap.len() > 5);
    for order in [[3, 2, 4], [2, 3, 4], [4, 3, 2]] {
        let indices = order.map(|v| [0, 1, v]).concat();
        let smooth = compute_crease_normals(&positions, &indices, 70.);
        assert_eq!(smooth.vertex_remap.len(), 5);
        let result = compute_crease_normals(&positions, &indices, 40.);
        for (i, v) in order.iter().enumerate() {
            let offset = result.indices[3 * i] as usize * 3;
            let expected = match v {
                3 => -15.0_f32,
                4 => 15.0_f32,
                _ => 0.0_f32,
            };
            assert!((result.normals[offset + 1] - expected.to_radians().sin()).abs() < 1e-5);
        }
    }
}

#[test]
fn fallback_reports_actual_uv_fill_and_no_uniform_scale() {
    let options = PackOptions {
        atlas_width: 16,
        atlas_height: 16,
        ..PackOptions::default()
    };
    let inputs: Vec<_> = (0..257)
        .map(|id| PackRectInput {
            id,
            metric_w: (id + 1) as f32,
            metric_h: 1.,
        })
        .collect();
    assert!(pack_charts_skyline(&inputs[..2], &options).scale_px_per_unit > 0.);
    let grid = pack_charts_skyline(&inputs, &options);
    let area: f64 = grid
        .rects
        .iter()
        .map(|r| f64::from(r.u_max - r.u_min) * f64::from(r.v_max - r.v_min))
        .sum();
    assert_eq!(grid.rects.len(), 257);
    assert_eq!(grid.overlapping_pairs, 0);
    assert!((area - 0.81 * 257. / 272.).abs() < 1e-5);
    assert!((grid.fill_ratio as f64 - area).abs() < 1e-6);
    assert_eq!(grid.scale_px_per_unit, 0.);
}

fn cloth(pins: Vec<u32>) -> NedoClothSolver {
    let mut spec = CharacterPhysicsIr::default_anime_humanoid()
        .cloth_specs
        .remove(0);
    spec.pins = pins;
    NedoClothSolver::new(
        &[[-1., 0., 0.], [1., 0., 0.], [0., 3., 0.]],
        &[0, 1, 2],
        &spec,
        0.,
    )
}

#[test]
fn off_center_contacts_are_measured_even_when_pinned() {
    let mut pinned = cloth(vec![0, 1, 2]);
    let miss = BodyCollider::sphere("clear", [0.5, -0.06, 0.], 0.05);
    assert_eq!(pinned.measure_metrics(&[miss]).penetrating_vertices, 0);
    for body in [
        BodyCollider::sphere("edge", [0.5, 0., 0.], 0.05),
        BodyCollider::sphere("inside", [0.35, 0.3, 0.], 0.05),
        BodyCollider::capsule("edge", [0.5, 0., -0.2], [0.5, 0., 0.2], 0.05),
        BodyCollider::capsule("inside", [0.35, 0.3, -0.2], [0.35, 0.3, 0.2], 0.05),
    ] {
        let result = pinned.step(0.016, [0.; 3], [0.; 3], &[body]);
        assert!(result.penetrating_vertices > 0);
        assert!((result.max_penetration_m - 0.05).abs() < 1e-6);
        assert_eq!(pinned.positions, pinned.rest_positions);
    }
}

#[test]
fn off_center_contacts_project_free_particles() {
    for center in [[0.5, 0., 0.], [0.35, 0.3, 0.]] {
        let mut free = cloth(vec![]);
        let body = [BodyCollider::sphere("crossing", center, 0.05)];
        let result = free.step(0.016, [0.; 3], [0.; 3], &body);
        assert!(result.all_finite);
        assert_ne!(free.positions, free.rest_positions);
        assert!(result.max_penetration_m < 0.05);
    }
}
