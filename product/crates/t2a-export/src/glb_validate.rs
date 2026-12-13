use t2a_types::{CanonicalGlbValidation, T2aResult};

fn count_non_finite_accessor_floats(accessor: &gltf::Accessor<'_>, bin: &[u8]) -> u32 {
    if accessor.data_type() != gltf::accessor::DataType::F32 {
        return 0;
    }
    let Some(view) = accessor.view() else {
        return 0;
    };
    let comp_count = accessor.dimensions().multiplicity();
    let stride = view.stride().unwrap_or(comp_count * 4);
    let base = view.offset() + accessor.offset();
    let mut bad = 0u32;
    for item in 0..accessor.count() {
        let start = base + item * stride;
        for c in 0..comp_count {
            let pos = start + c * 4;
            if pos + 4 > bin.len() {
                bad = bad.saturating_add(1);
                continue;
            }
            let val = f32::from_le_bytes([bin[pos], bin[pos + 1], bin[pos + 2], bin[pos + 3]]);
            if !val.is_finite() {
                bad = bad.saturating_add(1);
            }
        }
    }
    bad
}

pub fn validate_canonical_glb(bytes: &[u8]) -> T2aResult<CanonicalGlbValidation> {
    let has_glb_magic = bytes.len() >= 12 && &bytes[0..4] == b"glTF";
    let gltf_version = if bytes.len() >= 8 {
        u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
    } else {
        0
    };
    let mut issues = Vec::new();
    if !has_glb_magic {
        issues.push("missing glTF binary magic header".to_string());
    }
    if gltf_version != 2 {
        issues.push(format!("expected glTF version 2, got {gltf_version}"));
    }

    let parsed = match gltf::Gltf::from_slice(bytes) {
        Ok(doc) => doc,
        Err(err) => {
            issues.push(format!("gltf::Gltf::from_slice failed: {err}"));
            return Ok(CanonicalGlbValidation {
                valid: false,
                has_glb_magic,
                gltf_version,
                byte_length: bytes.len() as u64,
                extensions_used: Vec::new(),
                extensions_required: Vec::new(),
                mesh_count: 0,
                primitive_count: 0,
                node_count: 0,
                vertex_count: 0,
                triangle_count: 0,
                has_tangents_on_all_primitives: false,
                has_skeleton_extras: false,
                nan_count: 0,
                issues,
            });
        }
    };

    let bin = parsed.blob.as_deref().unwrap_or(&[]);
    let mut mesh_count = 0u32;
    let mut primitive_count = 0u32;
    let mut vertex_count = 0u32;
    let mut triangle_count = 0u32;
    let mut has_tangents_on_all = true;
    let mut nan_count = 0u32;

    for mesh in parsed.meshes() {
        mesh_count += 1;
        for prim in mesh.primitives() {
            primitive_count += 1;
            if prim.get(&gltf::Semantic::Tangents).is_none() {
                has_tangents_on_all = false;
            }
            if let Some(pos) = prim.get(&gltf::Semantic::Positions) {
                vertex_count = vertex_count.saturating_add(pos.count() as u32);
            } else {
                issues.push(format!("mesh {} primitive missing POSITION", mesh.index()));
            }
            if let Some(idx) = prim.indices() {
                triangle_count = triangle_count.saturating_add((idx.count() / 3) as u32);
            }
            for (_, acc) in prim.attributes() {
                nan_count = nan_count.saturating_add(count_non_finite_accessor_floats(&acc, bin));
            }
        }
    }
    if primitive_count == 0 {
        has_tangents_on_all = false;
        issues.push("GLB contains zero mesh primitives".to_string());
    }
    if nan_count > 0 {
        issues.push(format!("GLB contains {nan_count} non-finite attribute floats"));
    }

    let has_skeleton_extras = parsed.nodes().any(|n| {
        n.extras()
            .as_ref()
            .is_some_and(|raw| raw.get().contains("three2assetSkeleton"))
    });
    let extensions_used: Vec<String> = parsed.extensions_used().map(str::to_string).collect();
    let extensions_required: Vec<String> =
        parsed.extensions_required().map(str::to_string).collect();
    let node_count = parsed.nodes().count() as u32;

    Ok(CanonicalGlbValidation {
        valid: issues.is_empty(),
        has_glb_magic,
        gltf_version,
        byte_length: bytes.len() as u64,
        extensions_used,
        extensions_required,
        mesh_count,
        primitive_count,
        node_count,
        vertex_count,
        triangle_count,
        has_tangents_on_all_primitives: has_tangents_on_all,
        has_skeleton_extras,
        nan_count,
        issues,
    })
}
