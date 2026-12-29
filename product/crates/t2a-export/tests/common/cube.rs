use t2a_types::ConditionedSubmeshData;

type CubeFaceSpec = ([f32; 3], [f32; 4], [[f32; 3]; 4]);

pub fn make_watertight_cube_submesh(id: &str, material_id: &str, with_colors: bool) -> ConditionedSubmeshData {
    let faces: [CubeFaceSpec; 6] = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, 1.0, 0.5], [-0.5, 1.0, 0.5]]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0, 1.0], [[0.5, 0.0, -0.5], [-0.5, 0.0, -0.5], [-0.5, 1.0, -0.5], [0.5, 1.0, -0.5]]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 1.0], [[0.5, 0.0, 0.5], [0.5, 0.0, -0.5], [0.5, 1.0, -0.5], [0.5, 1.0, 0.5]]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 1.0], [[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [-0.5, 1.0, 0.5], [-0.5, 1.0, -0.5]]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 1.0, 0.5], [0.5, 1.0, 0.5], [0.5, 1.0, -0.5], [-0.5, 1.0, -0.5]]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 0.0, -0.5], [0.5, 0.0, -0.5], [0.5, 0.0, 0.5], [-0.5, 0.0, 0.5]]),
    ];

    let mut positions = Vec::with_capacity(24 * 3);
    let mut normals = Vec::with_capacity(24 * 3);
    let mut tangents = Vec::with_capacity(24 * 4);
    let mut bake_uvs = Vec::with_capacity(24 * 2);
    let mut source_uvs = Vec::with_capacity(24 * 2);
    let mut colors = Vec::with_capacity(24 * 4);
    let mut indices = Vec::with_capacity(36);

    for (fi, (nrm, tan, corners)) in faces.iter().enumerate() {
        let base = (fi as u32) * 4;
        let col = (fi % 3) as f32;
        let row = (fi / 3) as f32;
        let u0 = col * (1.0 / 3.0) + 0.03;
        let u1 = (col + 1.0) * (1.0 / 3.0) - 0.03;
        let v0 = row * 0.5 + 0.04;
        let v1 = (row + 1.0) * 0.5 - 0.04;
        let tile = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        let raw_uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for ci in 0..4 {
            positions.extend_from_slice(&corners[ci]);
            normals.extend_from_slice(nrm);
            tangents.extend_from_slice(tan);
            bake_uvs.extend_from_slice(&tile[ci]);
            source_uvs.extend_from_slice(&raw_uv[ci]);
            colors.extend_from_slice(&[0.9, 0.3, 0.2, 1.0]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    ConditionedSubmeshData {
        id: id.to_string(),
        name: format!("SM_{id}"),
        source_node_id: "node_parent".to_string(),
        material_id: material_id.to_string(),
        positions,
        normals,
        bake_uvs,
        source_uvs: Some(source_uvs),
        tangents: Some(tangents),
        colors: if with_colors { Some(colors) } else { None },
        indices,
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}
