use std::collections::{HashMap, HashSet};

use t2a_types::{ConditionedSubmeshData, SkeletonIr, SkeletonNodeKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct AttrSig {
    pub(crate) has_source_uvs: bool,
    pub(crate) has_tangents: bool,
    pub(crate) color_stride: usize,
    pub(crate) has_local_pos: bool,
    pub(crate) has_local_norm: bool,
}

pub(crate) fn submesh_attr_sig(sub: &ConditionedSubmeshData) -> AttrSig {
    let vcount = sub.positions.len() / 3;
    let color_stride = sub
        .colors
        .as_ref()
        .and_then(|c| {
            if vcount == 0 || c.is_empty() {
                None
            } else if c.len() == vcount * 4 {
                Some(4)
            } else if c.len() == vcount * 3 {
                Some(3)
            } else {
                None
            }
        })
        .unwrap_or(0);
    AttrSig {
        has_source_uvs: sub
            .source_uvs
            .as_ref()
            .is_some_and(|u| vcount > 0 && u.len() == vcount * 2),
        has_tangents: sub
            .tangents
            .as_ref()
            .is_some_and(|t| vcount > 0 && t.len() == vcount * 4),
        color_stride,
        has_local_pos: sub
            .bake_local_positions
            .as_ref()
            .is_some_and(|p| vcount > 0 && p.len() == vcount * 3),
        has_local_norm: sub
            .bake_local_normals
            .as_ref()
            .is_some_and(|n| vcount > 0 && n.len() == vcount * 3),
    }
}

pub(crate) fn has_skin_data(sub: &ConditionedSubmeshData) -> bool {
    sub.skin_joints.is_some()
        || sub.skin_weights.is_some()
        || !sub.skin_bone_node_ids.is_empty()
        || sub.skin_inverse_bind_matrices.is_some()
}

pub(crate) fn sanitize_gl_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_underscore = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "default".to_string()
    } else {
        out
    }
}

fn remap_subset_f32(src: &[f32], stride: usize, remap: &[u32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(remap.len() * stride);
    for &old_v in remap {
        let base = old_v as usize * stride;
        out.extend_from_slice(&src[base..base + stride]);
    }
    out
}

fn extract_tri_range_submesh(
    src: &ConditionedSubmeshData,
    sig: AttrSig,
    tri_list: &[usize],
) -> ConditionedSubmeshData {
    let old_vcount = src.positions.len() / 3;
    let mut old_to_new = vec![u32::MAX; old_vcount];
    let mut remap: Vec<u32> = Vec::with_capacity((tri_list.len() * 3).min(old_vcount));
    let mut new_indices = Vec::with_capacity(tri_list.len() * 3);

    for &f in tri_list {
        let base = f * 3;
        for c in 0..3 {
            let ov = src.indices[base + c] as usize;
            let nv = if old_to_new[ov] != u32::MAX {
                old_to_new[ov]
            } else {
                let id = remap.len() as u32;
                old_to_new[ov] = id;
                remap.push(ov as u32);
                id
            };
            new_indices.push(nv);
        }
    }

    ConditionedSubmeshData {
        id: src.id.clone(),
        name: src.name.clone(),
        source_node_id: src.source_node_id.clone(),
        material_id: src.material_id.clone(),
        positions: remap_subset_f32(&src.positions, 3, &remap),
        normals: remap_subset_f32(&src.normals, 3, &remap),
        bake_uvs: remap_subset_f32(&src.bake_uvs, 2, &remap),
        source_uvs: sig
            .has_source_uvs
            .then(|| remap_subset_f32(src.source_uvs.as_ref().expect("source_uvs"), 2, &remap)),
        tangents: sig
            .has_tangents
            .then(|| remap_subset_f32(src.tangents.as_ref().expect("tangents"), 4, &remap)),
        colors: (sig.color_stride > 0).then(|| {
            remap_subset_f32(
                src.colors.as_ref().expect("colors"),
                sig.color_stride,
                &remap,
            )
        }),
        indices: new_indices,
        bake_local_positions: sig.has_local_pos.then(|| {
            remap_subset_f32(
                src.bake_local_positions
                    .as_ref()
                    .expect("bake_local_positions"),
                3,
                &remap,
            )
        }),
        bake_local_normals: sig.has_local_norm.then(|| {
            remap_subset_f32(
                src.bake_local_normals.as_ref().expect("bake_local_normals"),
                3,
                &remap,
            )
        }),
        orig_world_matrix: src.orig_world_matrix,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

pub(crate) fn split_submesh_into_chunks(
    sub: &ConditionedSubmeshData,
    sig: AttrSig,
    tri_cap: usize,
) -> Vec<(ConditionedSubmeshData, bool)> {
    let tri_count = sub.indices.len() / 3;
    if tri_count <= tri_cap {
        return vec![(sub.clone(), false)];
    }

    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for p in sub.positions.as_chunks::<3>().0 {
        for a in 0..3 {
            min_p[a] = min_p[a].min(p[a]);
            max_p[a] = max_p[a].max(p[a]);
        }
    }
    let span = [
        max_p[0] - min_p[0],
        max_p[1] - min_p[1],
        max_p[2] - min_p[2],
    ];
    let axis = if span[0] >= span[1] && span[0] >= span[2] {
        0
    } else if span[1] >= span[2] {
        1
    } else {
        2
    };

    let mut tri_order: Vec<(f32, usize)> = (0..tri_count)
        .map(|f| {
            let b = f * 3;
            let i0 = sub.indices[b] as usize * 3;
            let i1 = sub.indices[b + 1] as usize * 3;
            let i2 = sub.indices[b + 2] as usize * 3;
            let c =
                (sub.positions[i0 + axis] + sub.positions[i1 + axis] + sub.positions[i2 + axis])
                    / 3.0;
            (c, f)
        })
        .collect();
    // WHY(invariant): Sorting `tri_order` along major axis before `extract_tri_range_submesh` preserves spatial locality across chunks.
    tri_order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let sorted_tris: Vec<usize> = tri_order.into_iter().map(|(_, f)| f).collect();
    sorted_tris
        .chunks(tri_cap)
        .map(|slice| (extract_tri_range_submesh(sub, sig, slice), true))
        .collect()
}

#[derive(Default)]
pub(crate) struct AuthoredSubtrees<'a> {
    marked_by_id: HashMap<&'a str, bool>,
    mesh_owners: HashMap<&'a str, &'a str>,
}

impl<'a> AuthoredSubtrees<'a> {
    pub(crate) fn collect(skeleton: &'a SkeletonIr) -> Self {
        let mut pending: Vec<_> = skeleton
            .nodes
            .iter()
            .filter(|n| n.name == "T2A_Assembly" || n.name.starts_with("T2A_Part_"))
            .map(|n| n.id.as_str())
            .collect();
        let mut authored = Self::default();
        if pending.is_empty() {
            return authored;
        }
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for node in &skeleton.nodes {
            authored.marked_by_id.insert(&node.id, false);
            for mesh in &node.mesh_ids {
                authored.mesh_owners.entry(mesh).or_insert(&node.id);
            }
            if let Some(parent) = node.parent_id.as_deref() {
                children.entry(parent).or_default().push(&node.id);
            }
        }
        while let Some(id) = pending.pop() {
            authored.marked_by_id.insert(id, true);
            pending.extend(children.remove(id).unwrap_or_default());
        }
        authored
    }

    pub(crate) fn owner(&self, sub: &ConditionedSubmeshData) -> Option<&'a str> {
        let source = sub.source_node_id.as_str();
        if let Some((&id, &marked)) = self.marked_by_id.get_key_value(source) {
            return marked.then_some(id);
        }
        let owner = *self
            .mesh_owners
            .get(source)
            .or_else(|| self.mesh_owners.get(sub.id.as_str()))?;
        self.marked_by_id[owner].then_some(owner)
    }
}

pub fn prune_consolidated_skeleton(
    skeleton: &SkeletonIr,
    consolidated: &[ConditionedSubmeshData],
) -> SkeletonIr {
    prune_scene(skeleton, consolidated, AuthoredSubtrees::collect(skeleton))
}

pub(crate) fn prune_scene<'a>(
    skeleton: &'a SkeletonIr,
    consolidated: &'a [ConditionedSubmeshData],
    authored: AuthoredSubtrees<'a>,
) -> SkeletonIr {
    let mut active_mesh_refs: HashSet<&str> = HashSet::with_capacity(consolidated.len() * 2);
    let mut seed_ids: HashSet<_> = authored
        .marked_by_id
        .into_iter()
        .filter_map(|(id, marked)| marked.then_some(id))
        .collect();
    seed_ids.insert(skeleton.root_node_id.as_str());
    for sub in consolidated {
        seed_ids.insert(sub.source_node_id.as_str());
        seed_ids.insert(sub.id.as_str());
        active_mesh_refs.insert(sub.source_node_id.as_str());
        active_mesh_refs.insert(sub.id.as_str());
        for bone in &sub.skin_bone_node_ids {
            seed_ids.insert(bone.as_str());
        }
    }
    for spine in &skeleton.primitive_spines {
        seed_ids.insert(spine.source_node_id.as_str());
    }
    for node in &skeleton.nodes {
        if matches!(
            node.node_kind,
            SkeletonNodeKind::Pivot | SkeletonNodeKind::BoneHint
        ) || node
            .mesh_ids
            .iter()
            .any(|mid| active_mesh_refs.contains(mid.as_str()))
        {
            seed_ids.insert(node.id.as_str());
        }
    }

    let parent_by_id: HashMap<&str, Option<&str>> = skeleton
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent_id.as_deref()))
        .collect();

    let mut kept_ids: HashSet<&str> = HashSet::with_capacity(skeleton.nodes.len());
    for id in seed_ids {
        let mut cur = Some(id);
        let mut steps = 0usize;
        while let Some(nid) = cur {
            if !kept_ids.insert(nid) || steps > skeleton.nodes.len() {
                break;
            }
            steps += 1;
            cur = parent_by_id.get(nid).copied().flatten();
        }
    }

    let nodes = skeleton
        .nodes
        .iter()
        .filter(|n| kept_ids.contains(n.id.as_str()))
        .cloned()
        .map(|mut n| {
            n.child_ids.retain(|cid| kept_ids.contains(cid.as_str()));
            n
        })
        .collect();

    SkeletonIr {
        schema_version: skeleton.schema_version.clone(),
        root_node_id: skeleton.root_node_id.clone(),
        extraction_method: skeleton.extraction_method,
        pivot_normalization: skeleton.pivot_normalization.clone(),
        nodes,
        primitive_spines: skeleton.primitive_spines.clone(),
        curve_skeleton_joints: skeleton.curve_skeleton_joints.clone(),
        symmetry_pairs: skeleton.symmetry_pairs.clone(),
    }
}
