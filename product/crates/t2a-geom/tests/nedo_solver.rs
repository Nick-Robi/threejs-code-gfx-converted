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
        let drift: f32 = s.positions.iter().zip(s.rest_positions.iter())
            .map(|(a, b)| (a.x - b.x).abs()).sum::<f32>() / s.positions.len() as f32;
        (drift, s.to_webgpu_payload(&colliders))
    };

    let (silk_drift, payload) = run_preset(NedoFabricPreset::Silk);
    let (leather_drift, _) = run_preset(NedoFabricPreset::Leather);
    assert!(silk_drift > leather_drift, "Silk ({silk_drift}) should deflect more in wind than Leather ({leather_drift})");

    assert_eq!(payload.particle_count as usize, payload.particles.len());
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
