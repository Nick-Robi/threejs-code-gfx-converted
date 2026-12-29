use t2a_export::{consolidate_static_submeshes_by_material, prune_consolidated_skeleton};
use t2a_types::{
    Box3Bounds, ConditionedSubmeshData, ForwardAxis, PivotNormalization,
    SkeletonExtractionMethod, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind, TransformTrs, UpAxis,
};

fn build_dummy_submesh(
    id: &str,
    mat: &str,
    tri_count: usize,
    skinned: bool,
) -> ConditionedSubmeshData {
    let mut positions = Vec::with_capacity(tri_count * 9);
    let mut normals = Vec::with_capacity(tri_count * 9);
    let mut bake_uvs = Vec::with_capacity(tri_count * 6);
    let mut tangents = Vec::with_capacity(tri_count * 12);
    let mut indices = Vec::with_capacity(tri_count * 3);
    for t in 0..tri_count {
        let base_v = (t * 3) as u32;
        let x = t as f32 * 0.01;
        positions.extend_from_slice(&[x, 0.0, 0.0, x + 0.005, 0.0, 0.0, x, 0.005, 0.0]);
        normals.extend_from_slice(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
        bake_uvs.extend_from_slice(&[0.1, 0.1, 0.2, 0.1, 0.1, 0.2]);
        tangents.extend_from_slice(&[1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0]);
        indices.extend_from_slice(&[base_v, base_v + 1, base_v + 2]);
    }
    let vcount = tri_count * 3;
    ConditionedSubmeshData {
        id: id.to_string(),
        name: id.to_string(),
        source_node_id: format!("node_{id}"),
        material_id: mat.to_string(),
        positions,
        normals,
        bake_uvs,
        source_uvs: None,
        tangents: Some(tangents),
        colors: None,
        indices,
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: skinned.then(|| vec![0u16; vcount * 4]),
        skin_weights: skinned.then(|| {
            let mut w = Vec::with_capacity(vcount * 4);
            for _ in 0..vcount {
                w.extend_from_slice(&[1.0, 0.0, 0.0, 0.0]);
            }
            w
        }),
        skin_bone_node_ids: if skinned { vec!["bone_0".to_string()] } else { Vec::new() },
        skin_inverse_bind_matrices: None,
    }
}

#[test]
fn consolidate_static_submeshes_collapses_draw_calls_and_enforces_tri_cap() {
    let mut input = Vec::new();
    for i in 0..60 {
        input.push(build_dummy_submesh(&format!("bolt_{i}"), "brass", 400, false));
    }
    input.push(build_dummy_submesh("hero_shell", "steel", 42_000, false));

    let merged = consolidate_static_submeshes_by_material(&input, 20_000);
    assert!(merged.len() <= 5, "expected <=5 consolidated meshes, got {}", merged.len());
    let total_tris: usize = merged.iter().map(|s| s.indices.len() / 3).sum();
    assert_eq!(total_tris, 60 * 400 + 42_000);
    for sm in &merged {
        let tris = sm.indices.len() / 3;
        assert!(tris <= 19_500, "submesh {} exceeded 19500 cap: {}", sm.name, tris);
        assert!(sm.name.starts_with("SM_"), "expected canonical SM_ prefix on {}", sm.name);
    }
}

#[test]
fn consolidate_static_submeshes_preserves_skinned_meshes_unmerged() {
    let input = vec![
        build_dummy_submesh("wing_l", "brass", 500, true),
        build_dummy_submesh("wing_r", "brass", 500, true),
        build_dummy_submesh("plate_a", "brass", 500, false),
        build_dummy_submesh("plate_b", "brass", 500, false),
    ];
    let merged = consolidate_static_submeshes_by_material(&input, 20_000);
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0].id, "wing_l");
    assert_eq!(merged[1].id, "wing_r");
    assert_eq!(merged[2].indices.len() / 3, 1000);
}

#[test]
fn prune_consolidated_skeleton_drops_merged_static_leaf_meshes() {
    let ident = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let make_node = |id: &str, parent: Option<&str>, kind: SkeletonNodeKind, children: &[&str]| SkeletonNodeIr {
        id: id.to_string(),
        name: id.to_string(),
        parent_id: parent.map(str::to_string),
        child_ids: children.iter().map(|s| (*s).to_string()).collect(),
        node_kind: kind,
        local_transform: TransformTrs::default(),
        world_transform: TransformTrs::default(),
        world_matrix: ident,
        local_bounds: None,
        world_bounds: None,
        pivot_origin: [0.0, 0.0, 0.0],
        mesh_ids: Vec::new(),
        primitive_spine_id: None,
        determinant: 1.0,
        negative_scale: false,
    };

    let skeleton = SkeletonIr {
        schema_version: "1.0.0".to_string(),
        root_node_id: "root".to_string(),
        extraction_method: SkeletonExtractionMethod::Analytical,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0,
            translation_offset: [0.0, 0.0, 0.0],
            unit_scale: 1.0,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds { min: [-1.0, 0.0, -1.0], max: [1.0, 1.0, 1.0] },
        },
        nodes: vec![
            make_node("root", None, SkeletonNodeKind::Group, &["merged_grp", "rig_grp"]),
            make_node("merged_grp", Some("root"), SkeletonNodeKind::Group, &["bolt_0", "bolt_1"]),
            make_node("bolt_0", Some("merged_grp"), SkeletonNodeKind::Mesh, &[]),
            make_node("bolt_1", Some("merged_grp"), SkeletonNodeKind::Mesh, &[]),
            make_node("rig_grp", Some("root"), SkeletonNodeKind::Group, &["bone_0", "wing_l"]),
            make_node("bone_0", Some("rig_grp"), SkeletonNodeKind::BoneHint, &[]),
            make_node("wing_l", Some("rig_grp"), SkeletonNodeKind::Mesh, &[]),
        ],
        primitive_spines: Vec::new(),
        curve_skeleton_joints: Vec::new(),
        symmetry_pairs: Vec::new(),
    };

    let mut consolidated = vec![
        build_dummy_submesh("wing_l", "brass", 50, true),
        build_dummy_submesh("SM_brass", "brass", 100, false),
    ];
    consolidated[0].source_node_id = "wing_l".to_string();
    consolidated[1].source_node_id = "merged_static_brass_00".to_string();

    let pruned = prune_consolidated_skeleton(&skeleton, &consolidated);
    let kept: Vec<&str> = pruned.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(!kept.contains(&"bolt_0"));
    assert!(!kept.contains(&"bolt_1"));
    assert!(!kept.contains(&"merged_grp"));
    assert!(kept.contains(&"root"));
    assert!(kept.contains(&"rig_grp"));
    assert!(kept.contains(&"bone_0"));
    assert!(kept.contains(&"wing_l"));
    let root_node = pruned.nodes.iter().find(|n| n.id == "root").expect("root");
    assert_eq!(root_node.child_ids, vec!["rig_grp".to_string()]);
}
