use std::collections::{HashMap, HashSet};
use std::time::Instant;

use glam::Vec3 as GVec3;
use t2a_geom::{
    apply_pivot_to_point, condition_raw_scene, encode_f32_b64, encode_u32_b64,
    extract_laplacian_curve_skeleton, is_watertight_manifold, normalize_bounds,
    LaplacianSkeletonOptions,
};
use t2a_types::{
    Box3Bounds, ClayTopologyMode, ConversionOptions, DisplacementReadbackStats, ForwardAxis,
    InstanceExpansionStats, Mat4, PivotNormalization, RawSceneExtract, RawScenePart,
    SkeletonExtractionMethod, SkeletonIr, UpAxis, SCHEMA_VERSION,
};

fn id_mat4() -> Mat4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn empty_skeleton() -> SkeletonIr {
    SkeletonIr {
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
    }
}

fn make_part(
    id: &str,
    mat_id: &str,
    world: Mat4,
    pos: &[f32],
    norm: Option<&[f32]>,
    uv: Option<&[f32]>,
    idx: &[u32],
) -> RawScenePart {
    RawScenePart {
        vertex_class_b64: None,
        id: id.to_string(),
        name: id.to_string(),
        source_node_id: format!("node_{id}"),
        material_id: mat_id.to_string(),
        world_matrix: world,
        baked_instance_color: false,
        material_vertex_colors: false,
        material_mutates_vertex_normals: false,
        displaced_vertex_count: 0,
        vertex_count: (pos.len() / 3) as u32,
        triangle_count: (idx.len() / 3) as u32,
        positions_b64: encode_f32_b64(pos),
        normals_b64: norm.map(encode_f32_b64),
        bake_local_positions_b64: None,
        bake_local_normals_b64: None,
        uvs_b64: uv.map(encode_f32_b64),
        colors_b64: None,
        indices_b64: encode_u32_b64(idx),
        skin_joints_b64: None,
        skin_weights_b64: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

fn make_scene(parts: Vec<RawScenePart>) -> RawSceneExtract {
    RawSceneExtract {
        parts,
        materials: Vec::new(),
        instance_stats: InstanceExpansionStats::default(),
        displacement_stats: DisplacementReadbackStats::default(),
        skeleton: empty_skeleton(),
    }
}

fn build_box(cx: f32, cy: f32, cz: f32, hx: f32, hy: f32, hz: f32) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<u32>) {
    let faces = [
        ([1.0, 0.0, 0.0], [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]]),
        ([-1.0, 0.0, 0.0], [[-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]]),
        ([0.0, 1.0, 0.0], [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]]),
        ([0.0, -1.0, 0.0], [[-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]]),
        ([0.0, 0.0, 1.0], [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]]),
        ([0.0, 0.0, -1.0], [[hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]]),
    ];
    let (mut pos, mut norm, mut uvs, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (n, corners) in faces {
        let base = (pos.len() / 3) as u32;
        for (k, c) in corners.iter().enumerate() {
            pos.extend_from_slice(&[cx + c[0], cy + c[1], cz + c[2]]);
            norm.extend_from_slice(&n);
            uvs.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]][k]);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (pos, norm, uvs, idx)
}

#[test]
fn negative_scale_cube_repairs_winding_preserves_normals_and_strips_unused_colors() {
    let (pos, norm, uvs, idx) = build_box(0.0, 0.0, 0.0, 0.46, 0.22, 0.35);
    let mut world = id_mat4();
    world[0] = -1.0;
    world[12] = 4.0;
    world[13] = 2.0;
    world[14] = -3.0;
    let mut part = make_part("cube", "mat_0", world, &pos, Some(&norm), Some(&uvs), &idx);
    part.colors_b64 = Some(encode_f32_b64(&vec![0.5f32; pos.len()]));

    let out = condition_raw_scene(&make_scene(vec![part]), &ConversionOptions::default()).unwrap();
    assert_eq!(out.clay_mesh.winding_stats.flipped_mesh_count, 1);
    assert_eq!(out.clay_mesh.winding_stats.flipped_triangle_count, 12);
    assert_eq!(out.clay_mesh.winding_stats.recomputed_normal_mesh_count, 0);
    assert_eq!(out.clay_mesh.winding_stats.stripped_unused_vertex_colors_count, 1);
    assert!(out.submeshes[0].colors.is_none());

    let expected = normalize_bounds(
        &Box3Bounds { min: [3.54, 1.78, -3.35], max: [4.46, 2.22, -2.65] },
        &out.pivot_normalization,
    );
    for a in 0..3 {
        assert!((expected.min[a] - out.clay_mesh.world_bounds.min[a]).abs() < 1.0e-5);
        assert!((expected.max[a] - out.clay_mesh.world_bounds.max[a]).abs() < 1.0e-5);
    }
    assert!(out.clay_mesh.world_bounds.min[1].abs() < 1.0e-5);

    let sub = &out.submeshes[0];
    let center = GVec3::from_array(out.clay_mesh.world_bounds.center());
    for tri in sub.indices.as_chunks::<3>().0 {
        let p0 = GVec3::from_slice(&sub.positions[tri[0] as usize * 3..tri[0] as usize * 3 + 3]);
        let p1 = GVec3::from_slice(&sub.positions[tri[1] as usize * 3..tri[1] as usize * 3 + 3]);
        let p2 = GVec3::from_slice(&sub.positions[tri[2] as usize * 3..tri[2] as usize * 3 + 3]);
        let geo_n = (p1 - p0).cross(p2 - p0).normalize();
        assert!(geo_n.dot((p0 + p1 + p2) / 3.0 - center) > 0.1);
        let vn = GVec3::from_slice(&sub.normals[tri[0] as usize * 3..tri[0] as usize * 3 + 3]);
        assert!(geo_n.dot(vn) > 0.999);
        let uv = |k: usize| [sub.bake_uvs[tri[k] as usize * 2], sub.bake_uvs[tri[k] as usize * 2 + 1]];
        let edges = [(uv(0), uv(1)), (uv(1), uv(2)), (uv(2), uv(0))];
        let aligned = edges.iter().filter(|(a, b)| (a[0] - b[0]).abs() < 1.0e-5 || (a[1] - b[1]).abs() < 1.0e-5).count();
        assert_eq!(aligned, 2, "rectangular chart legs must pack strictly axis-aligned");
    }
    assert!(out.clay_mesh.dual_uv.fill_ratio > 0.55);
}

#[test]
fn bake_local_attributes_survive_degenerate_cleanup_and_xref_seam_splits() {
    let pos: Vec<f32> = vec![
        -1.0, -1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0,
        -1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0,
        f32::NAN, 0.0, 0.0,
    ];
    let mut bake_norm = Vec::with_capacity(pos.len());
    let mut src_uv = Vec::with_capacity((pos.len() / 3) * 2);
    for v in 0..pos.len() / 3 {
        let g = GVec3::new(pos[v * 3], pos[v * 3 + 1], pos[v * 3 + 2]);
        bake_norm.extend_from_slice(&(if g.is_finite() { g.normalize() } else { GVec3::Y }).to_array());
        src_uv.extend_from_slice(&[v as f32 * 0.1, v as f32 * 0.05]);
    }
    let idx: Vec<u32> = vec![
        4, 5, 6, 4, 6, 7, 1, 0, 3, 1, 3, 2, 3, 7, 6, 3, 6, 2,
        0, 1, 5, 0, 5, 4, 5, 1, 2, 5, 2, 6, 0, 4, 7, 0, 7, 3,
        0, 0, 1, 0, 1, 8,
    ];
    let mut world = id_mat4();
    world[12] = 2.5;
    world[13] = 1.5;
    let mut part = make_part("shared", "mat_0", world, &pos, None, Some(&src_uv), &idx);
    part.bake_local_positions_b64 = Some(encode_f32_b64(&pos));
    part.bake_local_normals_b64 = Some(encode_f32_b64(&bake_norm));

    let out = condition_raw_scene(&make_scene(vec![part]), &ConversionOptions::default()).unwrap();
    let sub = &out.submeshes[0];
    assert_eq!(sub.indices.len() / 3, 12);
    let blp = sub.bake_local_positions.as_ref().unwrap();
    let bln = sub.bake_local_normals.as_ref().unwrap();
    let suv = sub.source_uvs.as_ref().unwrap();
    let vcount = sub.positions.len() / 3;
    assert_eq!((blp.len(), bln.len(), suv.len()), (vcount * 3, vcount * 3, vcount * 2));

    for v in 0..vcount {
        let wp = [blp[v * 3] + 2.5, blp[v * 3 + 1] + 1.5, blp[v * 3 + 2]];
        let expected = apply_pivot_to_point(wp, &out.pivot_normalization);
        for a in 0..3 {
            assert!((expected[a] - sub.positions[v * 3 + a]).abs() < 1.0e-5);
        }
        assert!((GVec3::from_slice(&bln[v * 3..v * 3 + 3]).length() - 1.0).abs() < 1.0e-4);
    }

    let tangents = sub.tangents.as_ref().unwrap();
    assert_eq!(out.clay_mesh.tangent_stats.algorithm, "mikktspace");
    assert_eq!(out.clay_mesh.tangent_stats.component_count, 4);
    assert_eq!(out.clay_mesh.tangent_stats.degenerate_tangent_count, 0);
    for v in 0..vcount {
        let t = GVec3::from_slice(&tangents[v * 4..v * 4 + 3]);
        let n = GVec3::from_slice(&sub.normals[v * 3..v * 3 + 3]);
        assert!((t.length() - 1.0).abs() < 1.0e-4 && t.dot(n).abs() < 1.0e-4);
        assert!((tangents[v * 4 + 3].abs() - 1.0).abs() < 1.0e-6);
    }
}

fn append_box_grid(pos: &mut Vec<f32>, idx: &mut Vec<u32>, c: [f32; 3], h: [f32; 3], segs: usize) {
    let faces = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    for (n, u, v) in faces {
        let base = (pos.len() / 3) as u32;
        for j in 0..=segs {
            let tv = (j as f32 / segs as f32) * 2.0 - 1.0;
            for i in 0..=segs {
                let tu = (i as f32 / segs as f32) * 2.0 - 1.0;
                pos.extend_from_slice(&[
                    c[0] + (n[0] + u[0] * tu + v[0] * tv) * h[0],
                    c[1] + (n[1] + u[1] * tu + v[1] * tv) * h[1],
                    c[2] + (n[2] + u[2] * tu + v[2] * tv) * h[2],
                ]);
            }
        }
        let s = (segs + 1) as u32;
        for j in 0..segs as u32 {
            for i in 0..segs as u32 {
                let a = base + j * s + i;
                idx.extend_from_slice(&[a, a + 1, a + s + 1, a, a + s + 1, a + s]);
            }
        }
    }
}

#[test]
fn laplacian_curve_skeleton_extracts_tree_and_symmetry_pairs() {
    let (mut pos, mut idx) = (Vec::new(), Vec::new());
    append_box_grid(&mut pos, &mut idx, [0.0, 1.0, 0.0], [0.22, 1.0, 0.22], 5);
    append_box_grid(&mut pos, &mut idx, [-0.85, 1.55, 0.0], [0.75, 0.18, 0.18], 5);
    append_box_grid(&mut pos, &mut idx, [0.85, 1.55, 0.0], [0.75, 0.18, 0.18], 5);
    pos.extend_from_slice(&[f32::NAN, f32::INFINITY, 0.0]);

    let opts = LaplacianSkeletonOptions { max_joints: 14, ..LaplacianSkeletonOptions::default() };
    let res = extract_laplacian_curve_skeleton(&pos, &idx, &["mesh_t".to_string()], "lap", &opts);
    assert!((4..=14).contains(&res.joints.len()));

    let ids: HashSet<&str> = res.joints.iter().map(|j| j.id.as_str()).collect();
    assert_eq!(res.joints.iter().filter(|j| j.parent_id.is_none()).count(), 1);
    let pmap: HashMap<&str, Option<&str>> =
        res.joints.iter().map(|j| (j.id.as_str(), j.parent_id.as_deref())).collect();
    for j in &res.joints {
        assert!(j.position.iter().all(|c| c.is_finite()) && j.radius.is_finite() && j.radius > 0.0);
        if let Some(pid) = j.parent_id.as_deref() {
            assert!(ids.contains(pid));
        }
        let (mut cur, mut steps) = (j.id.as_str(), 0usize);
        while let Some(p) = pmap[cur] {
            cur = p;
            steps += 1;
            assert!(steps <= res.joints.len());
        }
    }
    assert!(!res.symmetry_pairs.is_empty());
}

#[test]
fn manifold_mode_produces_guaranteed_watertight_mesh() {
    let (p1, n1, u1, i1) = build_box(-0.4, 0.5, 0.0, 0.6, 0.5, 0.5);
    let (p2, n2, u2, i2) = build_box(0.4, 0.7, 0.0, 0.6, 0.5, 0.5);
    let parts = vec![
        make_part("b0", "mat_0", id_mat4(), &p1, Some(&n1), Some(&u1), &i1),
        make_part("b1", "mat_0", id_mat4(), &p2, Some(&n2), Some(&u2), &i2),
    ];
    let opts = ConversionOptions { clay_mode: ClayTopologyMode::Manifold, ..ConversionOptions::default() };
    let out = condition_raw_scene(&make_scene(parts), &opts).unwrap();
    assert!(out.clay_mesh.is_watertight_manifold && is_watertight_manifold(&out.submeshes));
    assert_eq!(out.overlapping_chart_pairs, 0);
}

#[test]
fn stress_50k_triangles_conditions_unwraps_and_tangents_under_3s() {
    let (su, sv) = (160usize, 160usize);
    let mut pos = Vec::with_capacity((su + 1) * (sv + 1) * 3);
    let mut norm = Vec::with_capacity((su + 1) * (sv + 1) * 3);
    let mut uvs = Vec::with_capacity((su + 1) * (sv + 1) * 2);
    let mut idx = Vec::with_capacity(su * sv * 6);
    for iv in 0..=sv {
        let (v, phi) = (iv as f32 / sv as f32, (iv as f32 / sv as f32) * std::f32::consts::TAU);
        for iu in 0..=su {
            let (u, theta) = (iu as f32 / su as f32, (iu as f32 / su as f32) * std::f32::consts::TAU);
            let r = 1.6 + 0.55 * phi.cos();
            pos.extend_from_slice(&[r * theta.cos(), 0.55 * phi.sin() + 0.6, r * theta.sin()]);
            norm.extend_from_slice(&[phi.cos() * theta.cos(), phi.sin(), phi.cos() * theta.sin()]);
            uvs.extend_from_slice(&[u, v]);
        }
    }
    let s = (su + 1) as u32;
    for iv in 0..sv as u32 {
        for iu in 0..su as u32 {
            let a = iv * s + iu;
            idx.extend_from_slice(&[a, a + 1, a + s + 1, a, a + s + 1, a + s]);
        }
    }
    let part = make_part("torus50k", "mat_hero", id_mat4(), &pos, Some(&norm), Some(&uvs), &idx);

    let t0 = Instant::now();
    let out = condition_raw_scene(&make_scene(vec![part]), &ConversionOptions::default()).unwrap();
    let elapsed = t0.elapsed();
    assert!(out.clay_mesh.total_triangles >= 50_000);
    assert_eq!(out.clay_mesh.dual_uv.out_of_bounds_uv_count, 0);
    assert_eq!(out.overlapping_chart_pairs, 0);
    assert!(elapsed.as_secs_f64() < 3.0, "50k pipeline took {:.3}s", elapsed.as_secs_f64());
    for &c in &out.submeshes[0].bake_uvs {
        assert!(c.is_finite() && (0.0..=1.0).contains(&c));
    }
}
