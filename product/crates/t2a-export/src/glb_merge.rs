use std::collections::HashMap;

use t2a_types::{ConditionedSubmeshData, SkeletonIr};

pub use crate::glb_merge_ops::prune_consolidated_skeleton;
use crate::glb_merge_ops::{
    has_skin_data, prune_scene, sanitize_gl_name, split_submesh_into_chunks, submesh_attr_sig,
    AttrSig, AuthoredSubtrees,
};

fn concat_chunk_batch(
    chunks: &[&ConditionedSubmeshData],
    sig: AttrSig,
    merged_name: String,
    source_node_id: String,
) -> ConditionedSubmeshData {
    let total_floats_3: usize = chunks.iter().map(|c| c.positions.len()).sum();
    let total_vcount = total_floats_3 / 3;
    let total_indices: usize = chunks.iter().map(|c| c.indices.len()).sum();

    let mut positions = Vec::with_capacity(total_vcount * 3);
    let mut normals = Vec::with_capacity(total_vcount * 3);
    let mut bake_uvs = Vec::with_capacity(total_vcount * 2);
    let mut source_uvs = sig
        .has_source_uvs
        .then(|| Vec::with_capacity(total_vcount * 2));
    let mut tangents = sig
        .has_tangents
        .then(|| Vec::with_capacity(total_vcount * 4));
    let mut colors =
        (sig.color_stride > 0).then(|| Vec::with_capacity(total_vcount * sig.color_stride));
    let mut bake_local_positions = sig
        .has_local_pos
        .then(|| Vec::with_capacity(total_vcount * 3));
    let mut bake_local_normals = sig
        .has_local_norm
        .then(|| Vec::with_capacity(total_vcount * 3));
    let mut indices = Vec::with_capacity(total_indices);

    for chunk in chunks {
        let base_v = (positions.len() / 3) as u32;
        positions.extend_from_slice(&chunk.positions);
        normals.extend_from_slice(&chunk.normals);
        bake_uvs.extend_from_slice(&chunk.bake_uvs);
        if let Some(dst) = source_uvs.as_mut() {
            dst.extend_from_slice(chunk.source_uvs.as_ref().expect("source_uvs"));
        }
        if let Some(dst) = tangents.as_mut() {
            dst.extend_from_slice(chunk.tangents.as_ref().expect("tangents"));
        }
        if let Some(dst) = colors.as_mut() {
            dst.extend_from_slice(chunk.colors.as_ref().expect("colors"));
        }
        if let Some(dst) = bake_local_positions.as_mut() {
            dst.extend_from_slice(
                chunk
                    .bake_local_positions
                    .as_ref()
                    .expect("bake_local_positions"),
            );
        }
        if let Some(dst) = bake_local_normals.as_mut() {
            dst.extend_from_slice(
                chunk
                    .bake_local_normals
                    .as_ref()
                    .expect("bake_local_normals"),
            );
        }
        for &idx in &chunk.indices {
            indices.push(base_v + idx);
        }
    }

    ConditionedSubmeshData {
        id: merged_name.clone(),
        name: merged_name,
        source_node_id,
        material_id: chunks[0].material_id.clone(),
        positions,
        normals,
        bake_uvs,
        source_uvs,
        tangents,
        colors,
        indices,
        bake_local_positions,
        bake_local_normals,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

pub fn consolidate_static_submeshes_by_material(
    submeshes: &[ConditionedSubmeshData],
    max_tris_per_part: u32,
) -> Vec<ConditionedSubmeshData> {
    consolidate(submeshes, max_tris_per_part, &AuthoredSubtrees::default())
}

pub fn consolidate_scene(
    skeleton: &SkeletonIr,
    submeshes: &[ConditionedSubmeshData],
    max_tris_per_part: u32,
) -> (Vec<ConditionedSubmeshData>, SkeletonIr) {
    let authored = AuthoredSubtrees::collect(skeleton);
    let parts = consolidate(submeshes, max_tris_per_part, &authored);
    let pruned = prune_scene(skeleton, &parts, authored);
    (parts, pruned)
}

fn consolidate(
    submeshes: &[ConditionedSubmeshData],
    max_tris_per_part: u32,
    authored: &AuthoredSubtrees<'_>,
) -> Vec<ConditionedSubmeshData> {
    if submeshes.is_empty() {
        return Vec::new();
    }
    let tri_cap = (max_tris_per_part as usize).clamp(1000, 19_500);

    #[derive(Clone, PartialEq, Eq, Hash)]
    struct GroupKey {
        material_id: String,
        sig: AttrSig,
    }

    enum EmitSlot<'a> {
        Skinned(usize),
        Authored(usize, &'a str),
        StaticGroup(usize),
    }

    let mut group_map: HashMap<GroupKey, usize> = HashMap::new();
    let mut group_order: Vec<(GroupKey, Vec<usize>)> = Vec::new();
    let mut emit_order: Vec<EmitSlot> = Vec::with_capacity(submeshes.len());

    for (idx, sub) in submeshes.iter().enumerate() {
        if has_skin_data(sub) {
            emit_order.push(EmitSlot::Skinned(idx));
            continue;
        }
        if let Some(owner) = authored.owner(sub) {
            emit_order.push(EmitSlot::Authored(idx, owner));
            continue;
        }
        let key = GroupKey {
            material_id: sub.material_id.clone(),
            sig: submesh_attr_sig(sub),
        };
        if let Some(&g_idx) = group_map.get(&key) {
            group_order[g_idx].1.push(idx);
        } else {
            let g_idx = group_order.len();
            group_map.insert(key.clone(), g_idx);
            group_order.push((key, vec![idx]));
            emit_order.push(EmitSlot::StaticGroup(g_idx));
        }
    }

    let mut out = Vec::with_capacity(emit_order.len());
    let mut material_chunk_counts: HashMap<String, usize> = HashMap::new();

    for slot in emit_order {
        match slot {
            EmitSlot::Skinned(idx) => out.push(submeshes[idx].clone()),
            EmitSlot::Authored(idx, owner) => {
                let sub = &submeshes[idx];
                if sub.indices.len() / 3 <= tri_cap {
                    out.push(sub.clone());
                    continue;
                }
                let chunks = split_submesh_into_chunks(sub, submesh_attr_sig(sub), tri_cap);
                for (i, (mut chunk, _)) in chunks.into_iter().enumerate() {
                    chunk.source_node_id = owner.to_owned();
                    chunk.id = format!("{}_{i:02}", sub.id);
                    chunk.name = format!("{}_{i:02}", sub.name);
                    out.push(chunk);
                }
            }
            EmitSlot::StaticGroup(g_idx) => {
                let (ref key, ref member_indices) = group_order[g_idx];
                if member_indices.len() == 1 {
                    let s = &submeshes[member_indices[0]];
                    if s.indices.len() / 3 <= tri_cap {
                        out.push(s.clone());
                        continue;
                    }
                }

                let mut chunks: Vec<(ConditionedSubmeshData, bool)> = Vec::new();
                for &si in member_indices {
                    chunks.extend(split_submesh_into_chunks(&submeshes[si], key.sig, tri_cap));
                }

                let mut order: Vec<usize> = (0..chunks.len()).collect();
                order.sort_unstable_by(|&a, &b| {
                    (chunks[b].0.indices.len() / 3)
                        .cmp(&(chunks[a].0.indices.len() / 3))
                        .then_with(|| a.cmp(&b))
                });

                let mut bins: Vec<(usize, Vec<usize>)> = Vec::new();
                for ci in order {
                    let tris = chunks[ci].0.indices.len() / 3;
                    if let Some((used, bin_list)) =
                        bins.iter_mut().find(|(used, _)| *used + tris <= tri_cap)
                    {
                        *used += tris;
                        bin_list.push(ci);
                    } else {
                        bins.push((tris, vec![ci]));
                    }
                }

                let mat_slug = sanitize_gl_name(&key.material_id);
                let multi_bin = bins.len() > 1;
                for (_tris, bin_list) in bins {
                    if bin_list.len() == 1 && !chunks[bin_list[0]].1 {
                        out.push(chunks[bin_list[0]].0.clone());
                        continue;
                    }
                    let mat_seq = material_chunk_counts
                        .entry(key.material_id.clone())
                        .or_insert(0);
                    let seq_idx = *mat_seq;
                    *mat_seq += 1;

                    let chunk_name = if !multi_bin && seq_idx == 0 {
                        format!("SM_{mat_slug}")
                    } else {
                        format!("SM_{mat_slug}_{seq_idx:02}")
                    };
                    let source_node_id = format!("merged_static_{mat_slug}_{seq_idx:02}");
                    let refs: Vec<&ConditionedSubmeshData> =
                        bin_list.iter().map(|&ci| &chunks[ci].0).collect();
                    out.push(concat_chunk_batch(
                        &refs,
                        key.sig,
                        chunk_name,
                        source_node_id,
                    ));
                }
            }
        }
    }

    out
}
