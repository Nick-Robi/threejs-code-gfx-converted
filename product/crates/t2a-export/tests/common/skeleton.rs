use glam::{Mat4, Quat};
use t2a_types::{
    AnalyticalPrimitiveSpine, Box3Bounds, CurveSkeletonJoint, ForwardAxis, PivotNormalization,
    PrimitiveSpineKind, SkeletonExtractionMethod, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind,
    SpineSamplePoint, TransformTrs, UpAxis, SCHEMA_VERSION,
};

pub fn make_test_skeleton() -> SkeletonIr {
    let parent_rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2).to_array();
    let parent_world = TransformTrs {
        position: [2.0, 0.5, -1.0],
        rotation: parent_rot,
        scale: [1.0, 1.0, 1.0],
    };
    let child_world = TransformTrs {
        position: [2.0, 2.5, -1.0],
        rotation: parent_rot,
        scale: [1.0, 1.0, 1.0],
    };
    let id_mat = Mat4::IDENTITY.to_cols_array();
    SkeletonIr {
        schema_version: SCHEMA_VERSION.to_string(),
        root_node_id: "node_parent".to_string(),
        extraction_method: SkeletonExtractionMethod::Hybrid,
        pivot_normalization: PivotNormalization {
            original_min_y: -0.5,
            translation_offset: [0.0, 0.5, 0.0],
            unit_scale: 1.0,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds { min: [-0.5, 0.0, -0.5], max: [0.5, 1.0, 0.5] },
        },
        nodes: vec![
            SkeletonNodeIr {
                id: "node_parent".to_string(),
                name: "HierarchyParent".to_string(),
                parent_id: None,
                child_ids: vec!["node_child".to_string()],
                node_kind: SkeletonNodeKind::Group,
                local_transform: parent_world,
                world_transform: parent_world,
                world_matrix: id_mat,
                local_bounds: None,
                world_bounds: None,
                pivot_origin: [2.0, 0.5, -1.0],
                mesh_ids: vec!["cube_a".to_string()],
                primitive_spine_id: Some("spine_0".to_string()),
                determinant: 1.0,
                negative_scale: false,
            },
            SkeletonNodeIr {
                id: "node_child".to_string(),
                name: "HierarchyChild".to_string(),
                parent_id: Some("node_parent".to_string()),
                child_ids: Vec::new(),
                node_kind: SkeletonNodeKind::Mesh,
                local_transform: child_world,
                world_transform: child_world,
                world_matrix: id_mat,
                local_bounds: None,
                world_bounds: None,
                pivot_origin: [2.0, 2.5, -1.0],
                mesh_ids: Vec::new(),
                primitive_spine_id: None,
                determinant: 1.0,
                negative_scale: false,
            },
        ],
        primitive_spines: vec![AnalyticalPrimitiveSpine {
            id: "spine_0".to_string(),
            kind: PrimitiveSpineKind::Tube,
            source_node_id: "node_parent".to_string(),
            axis: [0.0, 1.0, 0.0],
            length: 1.2,
            closed: false,
            extrude_depth: None,
            profile_radii: vec![0.2, 0.15],
            samples: vec![
                SpineSamplePoint {
                    t: 0.0,
                    position: [2.0, 0.5, -1.0],
                    tangent: [0.0, 1.0, 0.0],
                    normal: [0.70710677, 0.0, 0.70710677],
                    binormal: [0.70710677, 0.0, -0.70710677],
                    radius: 0.2,
                },
                SpineSamplePoint {
                    t: 1.0,
                    position: [2.5, 1.5, -0.5],
                    tangent: [0.0, 0.70710677, 0.70710677],
                    normal: [1.0, 0.0, 0.0],
                    binormal: [0.0, 0.70710677, -0.70710677],
                    radius: 0.15,
                },
            ],
        }],
        curve_skeleton_joints: vec![
            CurveSkeletonJoint {
                id: "j0".to_string(),
                name: "JointRoot".to_string(),
                parent_id: None,
                position: [0.0, 0.2, 0.0],
                radius: 0.1,
                source_mesh_ids: vec!["cube_a".to_string()],
                symmetry_pair_id: None,
            },
            CurveSkeletonJoint {
                id: "j1".to_string(),
                name: "JointMid".to_string(),
                parent_id: Some("j0".to_string()),
                position: [0.0, 1.0, 0.5],
                radius: 0.08,
                source_mesh_ids: vec!["cube_a".to_string()],
                symmetry_pair_id: None,
            },
        ],
        symmetry_pairs: Vec::new(),
    }
}
