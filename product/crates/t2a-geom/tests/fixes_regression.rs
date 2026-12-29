use std::f32::consts::TAU;

use t2a_geom::{
    build_manifold_watertight_parts, compute_crease_normals, compute_tight_bounds,
    extract_laplacian_curve_skeleton, is_watertight_manifold, unwrap_and_pack_dual_uv,
    ConditionedPart, DualUvOptions, LaplacianSkeletonOptions, ManifoldOptions,
};

fn build_box_mesh(cx: f32, cy: f32, cz: f32, sx: f32, sy: f32, sz: f32) -> (Vec<f32>, Vec<u32>) {
    let (hx, hy, hz) = (sx * 0.5, sy * 0.5, sz * 0.5);
    let verts = [
        [cx - hx, cy - hy, cz - hz],
        [cx + hx, cy - hy, cz - hz],
        [cx + hx, cy + hy, cz - hz],
        [cx - hx, cy + hy, cz - hz],
        [cx - hx, cy - hy, cz + hz],
        [cx + hx, cy - hy, cz + hz],
        [cx + hx, cy + hy, cz + hz],
        [cx - hx, cy + hy, cz + hz],
    ];
    let tris: [[u32; 3]; 12] = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    let pos: Vec<f32> = verts.into_iter().flatten().collect();
    let idx: Vec<u32> = tris.into_iter().flatten().collect();
    (pos, idx)
}

fn make_part(id: &str, mat_id: &str, positions: Vec<f32>, indices: Vec<u32>) -> ConditionedPart {
    let vcount = positions.len() / 3;
    let bounds = compute_tight_bounds(&positions).expect("tight bounds");
    ConditionedPart {
        source_vertices: Vec::new(),
        id: id.to_string(),
        name: id.to_string(),
        source_node_id: format!("node_{id}"),
        material_id: mat_id.to_string(),
        positions,
        normals: vec![0.0; vcount * 3],
        source_uvs: None,
        colors: None,
        indices,
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
        bounds,
        negative_scale_repaired: false,
        displaced_vertex_count: 0,
        flipped_triangles: 0,
        recomputed_normals: false,
        stripped_unused_vertex_colors: false,
    }
}

#[test]
fn laplacian_curve_skeleton_stays_inside_aabb_on_disconnected_slivers() {
    let (mut pos, mut idx) = build_box_mesh(-1.2, 0.5, 0.0, 0.8, 1.0, 0.4);
    let base = (pos.len() / 3) as u32;
    let (p2, i2) = build_box_mesh(1.2, 0.5, 0.0, 0.8, 1.0, 0.4);
    pos.extend_from_slice(&p2);
    idx.extend(i2.into_iter().map(|i| i + base));

    let sliver_base = (pos.len() / 3) as u32;
    pos.extend_from_slice(&[
        0.0, 0.1, 0.0,
        2.0, 0.1, 0.0,
        1.0, 0.1 + 2.0e-4, 0.0,
        1.0, 0.1, 2.0e-4,
    ]);
    idx.extend_from_slice(&[
        sliver_base, sliver_base + 1, sliver_base + 2,
        sliver_base, sliver_base + 2, sliver_base + 3,
        sliver_base, sliver_base + 3, sliver_base + 1,
        sliver_base + 1, sliver_base + 3, sliver_base + 2,
    ]);

    let bounds = compute_tight_bounds(&pos).expect("bounds");
    let res = extract_laplacian_curve_skeleton(
        &pos,
        &idx,
        &["hull_a".to_string(), "hull_b".to_string()],
        "sliver_test",
        &LaplacianSkeletonOptions::default(),
    );
    assert!(!res.joints.is_empty(), "expected extracted curve joints");
    for j in &res.joints {
        for axis in 0..3 {
            let v = j.position[axis];
            assert!(v.is_finite(), "non-finite joint {}", j.id);
            assert!(
                v >= bounds.min[axis] - 1.0e-4 && v <= bounds.max[axis] + 1.0e-4,
                "joint {} axis {axis} value {v} escaped [{}, {}]",
                j.id,
                bounds.min[axis],
                bounds.max[axis]
            );
        }
    }
}

#[test]
fn non_indexed_crease_normals_weld_shared_positions() {
    let segs = 24usize;
    let mut indexed_pos = Vec::with_capacity(segs * 2 * 3);
    for s in 0..segs {
        let a = (s as f32 / segs as f32) * TAU;
        let (x, z) = (a.cos(), a.sin());
        indexed_pos.extend_from_slice(&[x, 0.0, z, x, 1.0, z]);
    }
    let mut indexed_idx = Vec::with_capacity(segs * 6);
    for s in 0..segs {
        let n = (s + 1) % segs;
        let (b0, t0, b1, t1) = ((s * 2) as u32, (s * 2 + 1) as u32, (n * 2) as u32, (n * 2 + 1) as u32);
        indexed_idx.extend_from_slice(&[b0, b1, t1, b0, t1, t0]);
    }

    let mut flat_pos = Vec::with_capacity(indexed_idx.len() * 3);
    let mut flat_idx = Vec::with_capacity(indexed_idx.len());
    for (k, &vi) in indexed_idx.iter().enumerate() {
        let base = vi as usize * 3;
        flat_pos.extend_from_slice(&indexed_pos[base..base + 3]);
        flat_idx.push(k as u32);
    }

    let smooth_idx = compute_crease_normals(&indexed_pos, &indexed_idx, 60.0);
    let smooth_flat = compute_crease_normals(&flat_pos, &flat_idx, 60.0);

    for tri_i in 0..(flat_idx.len() / 3) {
        for c in 0..3 {
            let vi_flat = smooth_flat.indices[tri_i * 3 + c] as usize;
            let vi_idx = smooth_idx.indices[tri_i * 3 + c] as usize;
            let nf = &smooth_flat.normals[vi_flat * 3..vi_flat * 3 + 3];
            let ni = &smooth_idx.normals[vi_idx * 3..vi_idx * 3 + 3];
            let dot = nf[0] * ni[0] + nf[1] * ni[1] + nf[2] * ni[2];
            assert!(
                dot > 0.999,
                "non-indexed smooth normal {nf:?} diverged from indexed {ni:?} (dot={dot})"
            );
        }
    }
}

#[test]
fn multi_material_manifold_preserves_all_materials_and_watertightness() {
    let (pa, ia) = build_box_mesh(-0.4, 0.5, 0.0, 0.7, 0.9, 0.7);
    let (pb, ib) = build_box_mesh(0.4, 0.5, 0.0, 0.7, 0.9, 0.7);
    let parts = vec![
        make_part("left_block", "mat_iron", pa, ia),
        make_part("right_block", "mat_brass", pb, ib),
    ];

    let manifold_parts = build_manifold_watertight_parts(
        &parts,
        &ManifoldOptions {
            max_resolution: 28,
            ..ManifoldOptions::default()
        },
    )
    .expect("multi-material manifold");

    let mats: Vec<&str> = manifold_parts.iter().map(|p| p.material_id.as_str()).collect();
    assert!(mats.contains(&"mat_iron"), "missing mat_iron in {mats:?}");
    assert!(mats.contains(&"mat_brass"), "missing mat_brass in {mats:?}");

    let uv = unwrap_and_pack_dual_uv(&manifold_parts, &DualUvOptions::default());
    assert!(
        is_watertight_manifold(&uv.submeshes),
        "multi-material manifold output must remain watertight"
    );
}

#[test]
fn tilted_cylinder_uses_pca_cylindrical_unwrap_without_overlap() {
    let segs = 24usize;
    let tilt = 35.0f32.to_radians();
    let (ct, st) = (tilt.cos(), tilt.sin());
    let mut pos = Vec::with_capacity(segs * 2 * 3);
    for s in 0..segs {
        let a = (s as f32 / segs as f32) * TAU;
        let (x, z) = (0.3 * a.cos(), 0.3 * a.sin());
        for y in [-0.7f32, 0.7f32] {
            pos.extend_from_slice(&[x * ct - y * st, x * st + y * ct, z]);
        }
    }
    let mut idx = Vec::with_capacity(segs * 6);
    for s in 0..segs {
        let n = (s + 1) % segs;
        let (b0, t0, b1, t1) = ((s * 2) as u32, (s * 2 + 1) as u32, (n * 2) as u32, (n * 2 + 1) as u32);
        idx.extend_from_slice(&[b0, b1, t1, b0, t1, t0]);
    }
    let parts = vec![make_part("tilted_cyl", "mat_steel", pos, idx)];
    let uv = unwrap_and_pack_dual_uv(&parts, &DualUvOptions::default());
    assert_eq!(uv.overlapping_chart_pairs, 0);
    assert_eq!(uv.metadata.out_of_bounds_uv_count, 0);
    assert_eq!(
        uv.metadata.chart_count, 1,
        "tilted cylinder must unwrap via PCA cylindrical projection into 1 continuous chart, got {} charts",
        uv.metadata.chart_count
    );
    assert!(uv.metadata.fill_ratio > 0.35);
}

#[test]
fn steep_cliff_splits_from_horizontal_plateau_without_grazing_squash() {
    let (nx, nz) = (8usize, 8usize);
    let mut pos = Vec::new();
    for iz in 0..=nz {
        let z = (iz as f32 / nz as f32) * 2.0 - 1.0;
        let y = if iz <= 4 { 1.0 } else { 0.05 };
        for ix in 0..=nx {
            let x = (ix as f32 / nx as f32) * 2.0 - 1.0;
            pos.extend_from_slice(&[x, y, z]);
        }
    }
    let mut idx = Vec::new();
    let stride = nx + 1;
    for iz in 0..nz {
        for ix in 0..nx {
            let (a, b, c, d) = (
                (iz * stride + ix) as u32,
                (iz * stride + ix + 1) as u32,
                ((iz + 1) * stride + ix + 1) as u32,
                ((iz + 1) * stride + ix) as u32,
            );
            idx.extend_from_slice(&[a, c, b, a, d, c]);
        }
    }
    let parts = vec![make_part("steep_cliff", "mat_rock", pos, idx)];
    let uv = unwrap_and_pack_dual_uv(&parts, &DualUvOptions::default());
    assert_eq!(uv.overlapping_chart_pairs, 0);
    assert_eq!(uv.metadata.out_of_bounds_uv_count, 0);
    assert!(
        uv.metadata.chart_count >= 2,
        "vertical cliff must split from horizontal plateau, got {} charts",
        uv.metadata.chart_count
    );
}

#[test]
fn thin_chamfered_slab_stays_planar_not_cylindrical() {
    let mut pos = Vec::new();
    let mut idx = Vec::new();
    let ring = [
        (0.04f32, 0.22f32),
        (0.036, 0.235),
        (0.0, 0.24),
        (-0.036, 0.235),
        (-0.04, 0.22),
        (-0.04, -0.22),
        (-0.036, -0.235),
        (0.0, -0.24),
        (0.036, -0.235),
        (0.04, -0.22),
    ];
    let segs = ring.len();
    for &(y, z) in &ring {
        pos.extend_from_slice(&[-1.1, y, z, 1.1, y, z]);
    }
    for s in 0..segs {
        let n = (s + 1) % segs;
        let (l0, r0, l1, r1) = ((s * 2) as u32, (s * 2 + 1) as u32, (n * 2) as u32, (n * 2 + 1) as u32);
        idx.extend_from_slice(&[l0, r0, r1, l0, r1, l1]);
    }
    let parts = vec![make_part("chamfered_wing", "mat_wing", pos, idx)];
    let uv = unwrap_and_pack_dual_uv(&parts, &DualUvOptions::default());
    assert_eq!(uv.overlapping_chart_pairs, 0);
    assert_eq!(uv.metadata.out_of_bounds_uv_count, 0);
    assert!(
        uv.metadata.chart_count >= 2,
        "flat chamfered wing must split into planar charts instead of cylindrical wrap, got {} chart(s)",
        uv.metadata.chart_count
    );
}

#[test]
fn two_triangle_opposing_fold_splits_without_zero_area_uv_faces() {
    let pos = vec![
        0.0, 0.0, 0.0,
        1.0, 0.0, 0.0,
        0.0, 1.0, 0.0,
        0.0, -1.0, 0.01,
    ];
    let idx = vec![0, 1, 2, 0, 1, 3];
    let parts = vec![make_part("folded_pair", "mat_foil", pos, idx)];
    let uv = unwrap_and_pack_dual_uv(
        &parts,
        &DualUvOptions {
            chart_angle_deg: 179.0,
            max_chart_deviation_deg: 85.0,
            ..DualUvOptions::default()
        },
    );
    let sub = &uv.submeshes[0];
    for tri in sub.indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0] as usize * 2, tri[1] as usize * 2, tri[2] as usize * 2);
        let area2 = (sub.bake_uvs[b] - sub.bake_uvs[a]) * (sub.bake_uvs[c + 1] - sub.bake_uvs[a + 1])
            - (sub.bake_uvs[b + 1] - sub.bake_uvs[a + 1]) * (sub.bake_uvs[c] - sub.bake_uvs[a]);
        assert!(area2 > 1.0e-7, "expected positive UV area on both folded triangles, got {area2}");
    }
}
