use std::collections::BTreeMap;

use t2a_geom::{
    compute_tight_bounds, condition_single_part, encode_f32_b64, encode_u32_b64,
    repair_closed_shell_winding, unwrap_and_pack_dual_uv, ConditionOptions, ConditionedPart,
    DualUvOptions,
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
    (verts.into_iter().flatten().collect(), tris.into_iter().flatten().collect())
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
fn per_material_resolution_preserves_minimum_gutter_at_512px() {
    let (pa, ia) = build_box_mesh(-0.5, 0.5, 0.0, 0.8, 0.8, 0.8);
    let (pb, ib) = build_box_mesh(0.5, 0.5, 0.0, 0.8, 0.8, 0.8);
    let parts = vec![
        make_part("hero", "mat_hero", pa, ia),
        make_part("screw", "mat_small", pb, ib),
    ];
    let mut per_mat = BTreeMap::new();
    per_mat.insert("mat_hero".to_string(), 4096);
    per_mat.insert("mat_small".to_string(), 512);
    let uv = unwrap_and_pack_dual_uv(
        &parts,
        &DualUvOptions {
            atlas_width: 4096,
            atlas_height: 4096,
            padding_px: 8,
            per_material_resolutions: per_mat,
            ..DualUvOptions::default()
        },
    );
    assert_eq!(uv.overlapping_chart_pairs, 0);
    assert_eq!(uv.metadata.padding_px, 4);
    let small_rects = &uv.packed_charts_by_material["mat_small"];
    for i in 0..small_rects.len() {
        for j in (i + 1)..small_rects.len() {
            let a = small_rects[i];
            let b = small_rects[j];
            let gap_u = (b.u_min - a.u_max).max(a.u_min - b.u_max);
            let gap_v = (b.v_min - a.v_max).max(a.v_min - b.v_max);
            assert!(
                gap_u.max(gap_v) * 512.0 >= 3.5,
                "512px material gutter collapsed below 4px: ({gap_u}, {gap_v})"
            );
        }
    }
}

#[test]
fn area_weighted_atlas_protects_hero_from_instanced_starvation() {
    let (ph, ih) = build_box_mesh(0.0, 1.0, 0.0, 2.0, 2.0, 2.0);
    let mut parts = vec![make_part("dorsal_hide", "mat_shared", ph, ih)];
    for k in 0..200 {
        let x = (k % 20) as f32 * 0.25;
        let z = (k / 20) as f32 * 0.25;
        let (ps, is) = build_box_mesh(x, 0.05, z, 0.05, 0.05, 0.05);
        parts.push(make_part(&format!("scale_{k}"), "mat_shared", ps, is));
    }
    let uv = unwrap_and_pack_dual_uv(&parts, &DualUvOptions::default());
    assert_eq!(uv.overlapping_chart_pairs, 0);
    let rects = &uv.packed_charts_by_material["mat_shared"];
    let hero_uv_area: f32 = rects[..6]
        .iter()
        .map(|r| (r.u_max - r.u_min) * (r.v_max - r.v_min))
        .sum();
    let total_uv_area: f32 = rects
        .iter()
        .map(|r| (r.u_max - r.u_min) * (r.v_max - r.v_min))
        .sum();
    assert!(
        hero_uv_area / total_uv_area >= 0.40,
        "hero starved by 200 tiny instances: {hero_uv_area}/{total_uv_area}"
    );
}

#[test]
fn closed_inside_out_shell_repairs_winding_and_normals() {
    let (pos, mut idx) = build_box_mesh(0.0, 0.5, 0.0, 1.0, 1.0, 1.0);
    for tri in idx.as_chunks_mut::<3>().0 {
        tri.swap(1, 2);
    }
    let raw = t2a_types::RawScenePart {
        vertex_class_b64: None,
        id: "inv_dish".to_string(),
        name: "inv_dish".to_string(),
        source_node_id: "n0".to_string(),
        material_id: "m0".to_string(),
        world_matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        baked_instance_color: false,
        material_vertex_colors: false,
        material_mutates_vertex_normals: false,
        displaced_vertex_count: 0,
        vertex_count: (pos.len() / 3) as u32,
        triangle_count: (idx.len() / 3) as u32,
        positions_b64: encode_f32_b64(&pos),
        normals_b64: None,
        bake_local_positions_b64: None,
        bake_local_normals_b64: None,
        uvs_b64: None,
        colors_b64: None,
        indices_b64: encode_u32_b64(&idx),
        skin_joints_b64: None,
        skin_weights_b64: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    };
    let cond = condition_single_part(&raw, &ConditionOptions::default())
        .expect("condition")
        .expect("non-empty");
    assert!(cond.flipped_triangles >= 12);
    let center = glam::Vec3::new(0.0, 0.5, 0.0);
    for tri in cond.indices.as_chunks::<3>().0 {
        let p0 = glam::Vec3::from_slice(&cond.positions[tri[0] as usize * 3..tri[0] as usize * 3 + 3]);
        let p1 = glam::Vec3::from_slice(&cond.positions[tri[1] as usize * 3..tri[1] as usize * 3 + 3]);
        let p2 = glam::Vec3::from_slice(&cond.positions[tri[2] as usize * 3..tri[2] as usize * 3 + 3]);
        let fn_out = (p1 - p0).cross(p2 - p0);
        assert!(fn_out.dot((p0 + p1 + p2) / 3.0 - center) > 0.0);
    }
}

fn build_open_negative_cone_frustum(rings: usize, segs: usize, base_r: f32, height: f32) -> (Vec<f32>, Vec<u32>, Vec<f32>) {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=rings {
        let t = r as f32 / rings as f32;
        let rad = base_r * (1.0 - 0.85 * t);
        let y = t * height;
        for s in 0..segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            positions.extend_from_slice(&[cs * rad, y, sn * rad]);
            normals.extend_from_slice(&[-cs, 0.0, -sn]);
        }
    }
    for r in 0..rings {
        let row0 = (r * segs) as u32;
        let row1 = ((r + 1) * segs) as u32;
        for s in 0..segs {
            let s1 = ((s + 1) % segs) as u32;
            let s0 = s as u32;
            indices.extend_from_slice(&[row0 + s0, row1 + s0, row1 + s1]);
            indices.extend_from_slice(&[row0 + s0, row1 + s1, row0 + s1]);
        }
    }
    (positions, indices, normals)
}

fn compute_face_normals_per_vertex(positions: &[f32], indices: &[u32]) -> Vec<f32> {
    let mut norms = vec![0.0f32; positions.len()];
    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize * 3, tri[1] as usize * 3, tri[2] as usize * 3);
        let p0 = glam::Vec3::from_slice(&positions[i0..i0 + 3]);
        let p1 = glam::Vec3::from_slice(&positions[i1..i1 + 3]);
        let p2 = glam::Vec3::from_slice(&positions[i2..i2 + 3]);
        let fn_v = (p1 - p0).cross(p2 - p0);
        for &idx in tri {
            let b = idx as usize * 3;
            norms[b] += fn_v.x;
            norms[b + 1] += fn_v.y;
            norms[b + 2] += fn_v.z;
        }
    }
    for n in norms.as_chunks_mut::<3>().0 {
        let v = glam::Vec3::from_slice(n).normalize_or_zero();
        n[0] = v.x;
        n[1] = v.y;
        n[2] = v.z;
    }
    norms
}

fn combine_open_cone_and_box(invert_box: bool) -> (Vec<f32>, Vec<u32>, Vec<f32>, usize) {
    let (mut pos, mut idx, mut norms) = build_open_negative_cone_frustum(16, 16, 3.0, 6.0);
    let cone_idx_len = idx.len();
    let v_offset = (pos.len() / 3) as u32;
    let (bpos, mut bidx) = build_box_mesh(0.0, 8.0, 0.0, 0.4, 0.4, 0.4);
    if invert_box {
        for tri in bidx.as_chunks_mut::<3>().0 {
            tri.swap(1, 2);
        }
    }
    let bnorms = compute_face_normals_per_vertex(&bpos, &bidx);
    pos.extend_from_slice(&bpos);
    norms.extend_from_slice(&bnorms);
    idx.extend(bidx.into_iter().map(|i| i + v_offset));
    (pos, idx, norms, cone_idx_len)
}

#[test]
fn open_negative_cone_does_not_flip_closed_positive_box() {
    let (pos, mut idx, mut norms, _) = combine_open_cone_and_box(false);
    let orig_idx = idx.clone();
    let orig_norms = norms.clone();
    let flipped = repair_closed_shell_winding(&pos, &mut idx, Some(&mut norms));
    assert_eq!(flipped, 0);
    assert_eq!(idx, orig_idx);
    assert_eq!(norms, orig_norms);
}

#[test]
fn open_negative_cone_plus_closed_inside_out_box_flips_only_box() {
    let (pos, mut idx, mut norms, cone_idx_len) = combine_open_cone_and_box(true);
    let cone_norm_len = pos.len() - 24;
    let orig_cone_idx = idx[..cone_idx_len].to_vec();
    let orig_cone_norms = norms[..cone_norm_len].to_vec();
    let flipped = repair_closed_shell_winding(&pos, &mut idx, Some(&mut norms));
    assert_eq!(flipped, 12);
    assert_eq!(&idx[..cone_idx_len], orig_cone_idx.as_slice());
    assert_eq!(&norms[..cone_norm_len], orig_cone_norms.as_slice());
    let box_center = glam::Vec3::new(0.0, 8.0, 0.0);
    for tri in idx[cone_idx_len..].as_chunks::<3>().0 {
        let p0 = glam::Vec3::from_slice(&pos[tri[0] as usize * 3..tri[0] as usize * 3 + 3]);
        let p1 = glam::Vec3::from_slice(&pos[tri[1] as usize * 3..tri[1] as usize * 3 + 3]);
        let p2 = glam::Vec3::from_slice(&pos[tri[2] as usize * 3..tri[2] as usize * 3 + 3]);
        let fn_out = (p1 - p0).cross(p2 - p0);
        assert!(fn_out.dot((p0 + p1 + p2) / 3.0 - box_center) > 0.0);
        for &v in tri {
            let pv = glam::Vec3::from_slice(&pos[v as usize * 3..v as usize * 3 + 3]);
            let n = glam::Vec3::from_slice(&norms[v as usize * 3..v as usize * 3 + 3]);
            assert!(n.dot(pv - box_center) > 0.0);
            assert!(n.dot(fn_out) > 0.0);
        }
    }
}
