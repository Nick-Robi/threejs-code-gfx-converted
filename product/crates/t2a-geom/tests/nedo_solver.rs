use std::collections::HashMap;
use std::f32::consts::TAU;

use glam::Vec3;
use t2a_geom::nedo_solver::{weld_seams, BodyCollider, NedoClothSolver, SpringBoneSolver};
use t2a_types::{
    CharacterPhysicsIr, NedoClothSpec, NedoFabricPreset, SpringBoneChain, SpringChainKind,
    SpringJointSpec,
};

struct SkirtMesh {
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    pins: Vec<u32>,
    seams: Vec<[u32; 2]>,
    pleat_edges: Vec<[u32; 2]>,
}

fn build_uv_seamed_pleated_skirt(rings: usize, cols: usize) -> SkirtMesh {
    let stride = cols + 1;
    let mut positions = Vec::with_capacity(rings * stride);
    let mut pins = Vec::new();
    let mut seams = Vec::new();
    let mut pleat_edges = Vec::new();
    for r in 0..rings {
        let t = r as f32 / (rings - 1) as f32;
        let rad = 0.145 + (0.275 - 0.145) * t.powf(1.1);
        let y = 0.96 - t * 0.42;
        for c in 0..stride {
            let ang = TAU * (c % cols) as f32 / cols as f32;
            let pleat = 0.012 * t * (ang * 8.0).sin();
            positions.push([(rad + pleat) * ang.cos(), y, (rad + pleat) * ang.sin()]);
            let idx = (r * stride + c) as u32;
            if r == 0 {
                pins.push(idx);
            }
        }
        seams.push([(r * stride) as u32, (r * stride + cols) as u32]);
    }
    let mut indices = Vec::new();
    for r in 0..(rings - 1) {
        for c in 0..cols {
            let i00 = (r * stride + c) as u32;
            let i01 = (r * stride + c + 1) as u32;
            let i10 = ((r + 1) * stride + c) as u32;
            let i11 = ((r + 1) * stride + c + 1) as u32;
            indices.extend_from_slice(&[i00, i10, i01, i01, i10, i11]);
            if c % 2 == 0 {
                pleat_edges.push([i00, i10]);
            }
        }
    }
    SkirtMesh { positions, indices, pins, seams, pleat_edges }
}

fn body_lower_colliders() -> Vec<BodyCollider> {
    vec![
        BodyCollider::capsule("Col_Pelvis", [0.0, 0.94, 0.0], [0.0, 0.78, 0.0], 0.132),
        BodyCollider::capsule("Col_LeftThigh", [-0.088, 0.82, 0.0], [-0.095, 0.46, 0.01], 0.084),
        BodyCollider::capsule("Col_RightThigh", [0.088, 0.82, 0.0], [0.095, 0.46, 0.01], 0.084),
    ]
}

#[test]
fn nedo_skirt_drape_zero_penetrations_and_unsplit_uv_seams() {
    let skirt = build_uv_seamed_pleated_skirt(10, 24);
    let colliders = body_lower_colliders();
    let spec = NedoClothSpec {
        mesh_name: "Skirt_Pleated".into(),
        fabric: NedoFabricPreset::Pleated,
        pins: skirt.pins.clone(),
        seams: skirt.seams.clone(),
        pleat_edges: skirt.pleat_edges.clone(),
        layer_order: 2,
        clearance_m: 0.004,
        iterations: 8,
    };

    let mut solver = NedoClothSolver::new(&skirt.positions, &skirt.indices, &spec, 1e-5);
    assert!(
        solver.weld.particle_positions.len() < skirt.positions.len(),
        "UV seam column should weld into fewer solver particles"
    );
    assert!(!solver.weld.welded_seams.is_empty());

    let metrics = solver.settle_drape(45, 1.0 / 60.0, [0.0, -9.81, 0.0], [1.8, 0.0, 0.9], &colliders);
    assert!(metrics.all_finite, "all cloth positions and velocities must be finite");
    assert_eq!(metrics.penetrating_vertices, 0, "interleaved truncation must leave zero penetrating vertices");
    assert!(metrics.max_penetration_m <= 1e-5, "max penetration was {}", metrics.max_penetration_m);
    assert!(metrics.mean_stretch_error < 0.05, "stretch error too high: {}", metrics.mean_stretch_error);

    let scattered = solver.scatter_to_mesh();
    assert_eq!(scattered.len(), skirt.positions.len());

    let mut max_disp = 0.0f32;
    for (i, (&orig, &cur)) in skirt.positions.iter().zip(scattered.iter()).enumerate() {
        let p_orig = Vec3::from_array(orig);
        let p_cur = Vec3::from_array(cur);
        assert!(p_cur.is_finite());
        let d = (p_cur - p_orig).length();
        max_disp = max_disp.max(d);
        if skirt.pins.contains(&(i as u32)) {
            assert!(d < 1e-5, "pinned vertex {i} drifted by {d}");
        } else {
            for col in &colliders {
                let (sdf, _) = col.signed_distance_and_normal(p_cur);
                assert!(sdf >= -1e-5, "mesh vertex {i} penetrated collider {} by {}", col.name, -sdf);
            }
        }
    }
    assert!(max_disp > 0.015, "cloth should visibly drape under gravity/wind (max_disp={max_disp})");

    for &[a, b] in &skirt.seams {
        let gap = (Vec3::from_array(scattered[a as usize]) - Vec3::from_array(scattered[b as usize])).length();
        assert!(gap < 1e-6, "welded seam pair ({a}, {b}) split by {gap}");
    }
}

#[test]
fn nedo_fabric_presets_and_webgpu_payload_roundtrip() {
    let silk = NedoFabricPreset::Silk.params();
    let leather = NedoFabricPreset::Leather.params();
    assert!(silk[0] < leather[0] && silk[1] < leather[1], "Silk must be lighter and softer than Leather");

    let skirt = build_uv_seamed_pleated_skirt(8, 16);
    let colliders = body_lower_colliders();
    let run_preset = |fabric: NedoFabricPreset| {
        let spec = NedoClothSpec {
            mesh_name: format!("Skirt_{fabric:?}"),
            fabric,
            pins: skirt.pins.clone(),
            seams: skirt.seams.clone(),
            pleat_edges: skirt.pleat_edges.clone(),
            layer_order: 2,
            clearance_m: 0.004,
            iterations: 8,
        };
        let mut s = NedoClothSolver::new(&skirt.positions, &skirt.indices, &spec, 1e-5);
        let m = s.settle_drape(30, 1.0 / 60.0, [0.0, -9.81, 0.0], [2.4, 0.0, 0.0], &colliders);
        assert_eq!(m.penetrating_vertices, 0);
        let (mean, max) = s.relative_stretch();
        assert!(mean < 0.025 && max < 0.06, "{fabric:?} mean={mean} peak={max}");
        let drift: f32 = s.positions.iter().zip(s.rest_positions.iter())
            .map(|(a, b)| (a.x - b.x).abs()).sum::<f32>() / s.positions.len() as f32;
        (drift, s.to_webgpu_payload(&colliders))
    };

    for fabric in [NedoFabricPreset::Denim, NedoFabricPreset::Tailored, NedoFabricPreset::Pleated] { run_preset(fabric); }
    let (silk_drift, payload) = run_preset(NedoFabricPreset::Silk);
    let (leather_drift, _) = run_preset(NedoFabricPreset::Leather);
    assert!(silk_drift > leather_drift, "Silk ({silk_drift}) should deflect more in wind than Leather ({leather_drift})");

    assert_eq!(payload.particle_count as usize, payload.particles.len());
    assert_eq!(payload.garment_meshes, ["Skirt_Silk"]);
    assert_eq!(payload.rest_particles.len(),payload.particles.len());
    for (p, &i) in skirt.positions.iter().zip(&payload.vertex_to_particle) { assert_eq!(*p, payload.rest_particles[i as usize]); }
    assert!(!payload.stretch_edges.is_empty());
    assert_eq!(payload.stretch_edges.len(), payload.rest_edge_lengths.len());
    assert!(payload.bend_pairs.iter().any(|b| b.is_pleat));
    assert_eq!(payload.colliders.len(), colliders.len());
    let json = payload.to_json().expect("TinyNedoWebGpuPayload JSON serialization");
    assert!(json.contains("\"stretchEdges\"") && json.contains("\"bendPairs\"") && json.contains("\"weldedSeams\""));
}

#[test]
fn seam_weld_merges_coincident_and_explicit_pairs() {
    let pos = [[0.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.2, 1.0, 0.0], [0.2, 0.8, 0.0], [0.0, 0.8, 0.0]];
    let idx = [0, 2, 3, 1, 3, 4];
    let map = weld_seams(&pos, &idx, &[[0, 1]], 1e-5);
    assert_eq!(map.vertex_to_particle[0], map.vertex_to_particle[1]);
    assert_eq!(map.particle_positions.len(), 4);
    assert_eq!(map.particle_triangles.len(), 2);
}

#[test]
fn spring_bone_hair_and_jiggle_oscillate_damp_and_respect_colliders() {
    let ir = CharacterPhysicsIr::default_anime_humanoid();
    let chain = SpringBoneChain {
        name: "HairTest".into(),
        kind: SpringChainKind::Hair,
        joints: vec![
            SpringJointSpec { bone_name: "Hair_0".into(), stiffness: 0.55, drag: 0.25, gravity_power: 0.25, gravity_dir: [0.0, -1.0, 0.0], hit_radius: 0.025 },
            SpringJointSpec { bone_name: "Hair_1".into(), stiffness: 0.45, drag: 0.28, gravity_power: 0.35, gravity_dir: [0.0, -1.0, 0.0], hit_radius: 0.022 },
        ],
        collider_groups: vec!["head".into()],
        wind_scale: 1.0,
    };
    let init = HashMap::from([
        ("Hair_0".into(), [0.0, 1.56, -0.11]),
        ("Hair_1".into(), [0.0, 1.42, -0.12]),
        ("ChestJiggle_L".into(), [-0.07, 1.25, 0.09]),
        ("ChestJiggle_R".into(), [0.07, 1.25, 0.09]),
    ]);
    let head_col = vec![BodyCollider::sphere("Head", [0.0, 1.54, 0.0], 0.10)];
    let mut solver = SpringBoneSolver::new(&[chain], &init, &ir.jiggle_zones);
    let rest_tip = solver.chains[0].joints[1].current_tail;

    let mut max_wind_deflect = 0.0f32;
    for _ in 0..25 {
        solver.step(1.0 / 60.0, [2.5, 0.0, 1.5], &head_col);
        let tip = solver.chains[0].joints[1].current_tail;
        assert!(tip.is_finite());
        max_wind_deflect = max_wind_deflect.max((tip - rest_tip).length());
        let (sdf, _) = head_col[0].signed_distance_and_normal(tip);
        assert!(sdf >= -1e-3, "hair tip penetrated head sphere: sdf={sdf}");
    }
    assert!(max_wind_deflect > 0.02, "hair must deflect under wind (max={max_wind_deflect})");

    for _ in 0..90 {
        solver.step(1.0 / 60.0, [0.0, 0.0, 0.0], &head_col);
    }
    let settled_tip = solver.chains[0].joints[1].current_tail;
    let settled_speed = (settled_tip - solver.chains[0].joints[1].prev_tail).length();
    assert!(settled_speed < 0.003, "hair velocity should damp smoothly (speed={settled_speed})");

    for z in &solver.jiggle_zones {
        assert!(z.offset.is_finite() && z.velocity.is_finite());
        assert!(z.offset.length() <= z.spec.squash_limit + 1e-4, "jiggle exceeded squash_limit");
    }
    assert_eq!(solver.joint_tail_positions().len(), 4);
}

fn triangle(points: [[f32; 3]; 3], pins: Vec<u32>) -> NedoClothSolver {
    let mut spec = CharacterPhysicsIr::default_anime_humanoid().cloth_specs.remove(0);
    spec.pins = pins;
    NedoClothSolver::new(&points, &[0, 1, 2], &spec, 0.0)
}

#[test]
fn pinned_body_overlap_is_reported_without_moving_the_pin() {
    let mut cloth = triangle([[0.; 3], [1., 0., 0.], [0., 1., 0.]], vec![0]);
    let body = [BodyCollider::sphere("head", [0.; 3], 0.1)];
    let m = cloth.step(0.016, [0.; 3], [0.; 3], &body);
    assert_eq!(m.penetrating_vertices, 1);
    assert!((m.max_penetration_m - 0.1).abs() < 1e-6);
    assert_eq!(cloth.positions[0], Vec3::ZERO);
}

#[test]
fn clear_vertices_do_not_hide_edge_or_face_crossings() {
    let mut cloth = triangle([[-1., 0., 0.], [1., 0., 0.], [0., 3., 0.]], vec![0, 1, 2]);
    for y in [0., 1.] {
        let body = [BodyCollider::sphere("crossing", [0., y, 0.], 0.05)];
        let m = cloth.step(0.016, [0.; 3], [0.; 3], &body);
        assert!(m.penetrating_vertices > 0);
        assert!((m.max_penetration_m - 0.05).abs() < 1e-6);
    }
}

#[test]
fn settle_keeps_a_transient_mid_frame_crossing() {
    let mut cloth = triangle([[-1., 0., 0.], [1., 0., 0.], [0., 3., 0.]], vec![]);
    cloth.velocities.fill(Vec3::Z);
    let body = [BodyCollider::sphere("passing", [0., 0., 0.1], 0.05)];
    assert_eq!(cloth.measure_metrics(&body).penetrating_vertices, 0);
    let m = cloth.settle_drape(5, 0.1, [0.; 3], [0., 0., 1.], &body);
    assert_eq!(cloth.measure_metrics(&body).penetrating_vertices, 0);
    assert!(m.max_penetration_m > 0.04 && m.max_penetrating_vertices == 1 && m.penetrating_vertices == 1);
}

#[test]
fn overlapping_capsules_resolve_even_on_the_line_between_axes() {
    let mut cloth = triangle([[0.; 3], [0., 0.05, 0.], [0., 0., 0.05]], vec![]);
    let body = [-0.06, 0.06].map(|x| BodyCollider::capsule("leg", [x, -1., 0.], [x, 1., 0.], 0.1));
    let m = cloth.settle_drape(6, 0.016, [0.; 3], [0.; 3], &body);
    assert_eq!(m.penetrating_vertices, 0);
    for p in cloth.positions {
        for c in &body {
            assert!(c.signed_distance_and_normal(p).0 >= cloth.clearance_m - 1e-6);
        }
    }
}

#[test]
fn post_length_spring_tail_respects_radius_and_all_colliders() {
    let mut chain = CharacterPhysicsIr::default_anime_humanoid().springs.remove(0);
    chain.joints.truncate(1);
    let init = HashMap::from([(chain.joints[0].bone_name.clone(), [0.; 3])]);
    let mut solver = SpringBoneSolver::new(&[chain], &init, &[]);
    let body = [
        BodyCollider::capsule("bar", [-0.2, -0.14, 0.], [0.2, -0.14, 0.], 0.05),
        BodyCollider::sphere("neck", [0., -0.10, 0.07], 0.04),
    ];
    for _ in 0..10 {
        solver.step(0.016, [0.; 3], &body);
        let j = &solver.chains[0].joints[0];
        for c in &body {
            assert!(c.signed_distance_and_normal(j.current_tail).0 >= j.spec.hit_radius - 1e-6);
        }
        assert!((j.current_tail.distance(j.head_pos) - j.bone_length).abs() < 1e-5);
    }
}

#[test]
fn layer_clearance_detects_crossings_and_close_parallel_faces() {
    let lower = triangle([[0.; 3], [1., 0., 0.], [0., 1., 0.]], vec![]);
    let upper = triangle([[0.1, 0.1, 0.005], [0.2, 0.1, 0.005], [0.1, 0.2, 0.005]], vec![]);
    assert!(lower.check_layer_clearance(&upper, 0.004));
    assert!(!upper.check_layer_clearance(&lower, 0.006));
    let crossing = triangle([[0.1, 0.1, -1.], [0.1, 0.1, 1.], [3., 3., 1.]], vec![]);
    assert!(!lower.check_layer_clearance(&crossing, 0.001));
    assert!(!lower.check_layer_clearance(&upper, f32::NAN));
}

#[test]
fn welded_pin_reports_every_original_mesh_vertex() {
    let mut spec = CharacterPhysicsIr::default_anime_humanoid().cloth_specs.remove(0);
    spec.pins = vec![1];
    let mut cloth = NedoClothSolver::new(&[[0.; 3]; 2], &[], &spec, 1e-5);
    assert_eq!(cloth.positions.len(), 1);
    let body = [BodyCollider::sphere("pin", [0.; 3], 0.02)];
    let metrics = cloth.settle_drape(3, 0.016, [0.; 3], [0.; 3], &body);
    assert_eq!(metrics.max_penetrating_vertices, 2);
}

#[test]
fn closed_body_catches_buried_garments_and_off_center_crossings() {
    use t2a_geom::nedo_solver::ObstacleSurface;
    let mut body = ObstacleSurface::default();
    let tet = [[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
    for face in [[0,2,1],[0,1,3],[0,3,2],[1,2,3]] { body.push(face.map(|i| tet[i])); }
    let inside = triangle([[0.1,0.1,0.1],[0.2,0.1,0.1],[0.1,0.2,0.1]], vec![0,1,2]);
    assert!(inside.check_inter_layer_clearance(&body,0.0025) > 0);
    let through = triangle([[-0.2,0.04,0.05],[3.,0.04,0.05],[-0.2,0.04,3.]],vec![]);
    assert!(through.check_inter_layer_clearance(&body,0.0025)>0);
    let mut brushing = triangle([[0.1,0.1,-0.001],[0.2,0.1,-0.001],[0.1,0.2,-0.001]],vec![]);
    assert!(brushing.check_inter_layer_clearance(&body,0.0025)>0);
    brushing.fit_surfaces(&body,&ObstacleSurface::default(),4,false);
    assert_eq!(brushing.check_inter_layer_clearance(&body,0.0025),0);
    assert!(brushing.positions.iter().all(|p|p.z<=-0.0025));
}

#[test]
fn xpbd_compliance_accumulates_across_iterations() {
    let run = |iterations| {
        let mut cloth=triangle([[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![0,1]);
        cloth.iterations=iterations;
        cloth.step(0.016,[0.,-9.81,0.],[0.;3],&[]);
        cloth.positions[2]
    };
    let (a,b)=(run(32),run(64));
    assert!(a.distance(b)<1e-6 && b.y<1.);
}
