use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use bytemuck::cast_slice;
use glam::{Mat4, Quat};
use gltf::binary::{Glb, Header};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use t2a_types::{ConditionedSubmeshData, T2aError, T2aResult};

use crate::glb_accessors::{
    transform_rigid_normals, transform_rigid_positions, transform_rigid_tangents,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlbInstancingReport {
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub instanced_groups: usize,
    pub collapsed_nodes: usize,
}

#[derive(Clone)]
pub(crate) struct PreparedInstance {
    pub group_id: usize,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub tangents: Option<Vec<f32>>,
}

struct CandidateData {
    sub_idx: usize,
    material_id: String,
    positions: Vec<f32>,
    normals: Vec<f32>,
    tangents: Option<Vec<f32>>,
    hash: u64,
}

type NodeTrs = ([f32; 3], [f32; 4], [f32; 3]);
const ID_TRS: NodeTrs = ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0]);

fn decompose_positive_trs(mat: Mat4) -> Option<(Mat4, NodeTrs)> {
    if !mat.is_finite() || mat.determinant() <= 1e-6 {
        return None;
    }
    let (s, r, t) = mat.to_scale_rotation_translation();
    if s.x.abs() <= 1e-6 || s.y.abs() <= 1e-6 || s.z.abs() <= 1e-6 {
        return None;
    }
    if !Mat4::from_scale_rotation_translation(s, r, t).abs_diff_eq(mat, 1e-3) {
        return None;
    }
    Some((mat.inverse(), (t.to_array(), r.normalize().to_array(), s.to_array())))
}

fn transform_submesh_arrays(
    sub: &ConditionedSubmeshData,
    inv_m: Option<Mat4>,
) -> (Vec<f32>, Vec<f32>, Option<Vec<f32>>) {
    match inv_m {
        Some(m) => (
            transform_rigid_positions(&sub.positions, m),
            transform_rigid_normals(&sub.normals, m),
            sub.tangents.as_deref().map(|tg| transform_rigid_tangents(tg, m)),
        ),
        None => (sub.positions.clone(), sub.normals.clone(), sub.tangents.clone()),
    }
}

fn hash_f32_slice(h: &mut std::collections::hash_map::DefaultHasher, vals: &[f32]) {
    vals.len().hash(h);
    for &v in vals {
        let q = if v.is_finite() { (v * 100.0).round() as i64 } else { i64::MIN };
        q.hash(h);
    }
}

fn approx_slice_eq(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

fn same_local_geom(a: &CandidateData, b: &CandidateData, subs: &[ConditionedSubmeshData]) -> bool {
    let (sa, sb) = (&subs[a.sub_idx], &subs[b.sub_idx]);
    let tan_eq = a.tangents.as_deref().zip(b.tangents.as_deref()).map_or(
        a.tangents.is_none() && b.tangents.is_none(),
        |(ta, tb)| approx_slice_eq(ta, tb),
    );
    a.material_id == b.material_id
        && sa.indices == sb.indices
        && approx_slice_eq(&a.positions, &b.positions)
        && approx_slice_eq(&a.normals, &b.normals)
        && tan_eq
        && sa.bake_uvs == sb.bake_uvs
        && sa.source_uvs == sb.source_uvs
        && sa.colors == sb.colors
}

pub(crate) struct SharedMeshPlanner {
    by_sub_idx: HashMap<usize, PreparedInstance>,
}

impl SharedMeshPlanner {
    pub fn build(
        submeshes: &[ConditionedSubmeshData],
        mat_uses_world_space: &HashMap<String, bool>,
        parent_inv_matrices: &[Option<Mat4>],
    ) -> Self {
        let mut candidates = Vec::new();
        let mut trs_by_sub: HashMap<usize, NodeTrs> = HashMap::new();
        for (sub_idx, sub) in submeshes.iter().enumerate() {
            if mat_uses_world_space.get(&sub.material_id).copied().unwrap_or(false)
                || (!sub.skin_bone_node_ids.is_empty() && sub.skin_joints.is_some() && sub.skin_weights.is_some())
            {
                continue;
            }
            let parent_inv = parent_inv_matrices.get(sub_idx).copied().flatten();
            let (inv_geom, node_trs) = match (sub.orig_world_matrix.map(|w| Mat4::from_cols_array(&w)), parent_inv) {
                (Some(wm), Some(p_inv)) => {
                    let (Some((wm_inv, _)), Some((_, rel_trs))) = (decompose_positive_trs(wm), decompose_positive_trs(p_inv * wm)) else {
                        continue;
                    };
                    (Some(wm_inv), rel_trs)
                }
                (Some(wm), None) => decompose_positive_trs(wm).map_or((None, ID_TRS), |(wm_inv, trs)| (Some(wm_inv), trs)),
                (None, Some(p_inv)) => (Some(p_inv), ID_TRS),
                (None, None) => (None, ID_TRS),
            };
            let (positions, normals, tangents) = transform_submesh_arrays(sub, inv_geom);
            trs_by_sub.insert(sub_idx, node_trs);
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            sub.material_id.hash(&mut hasher);
            sub.indices.hash(&mut hasher);
            hash_f32_slice(&mut hasher, &positions);
            hash_f32_slice(&mut hasher, &normals);
            hash_f32_slice(&mut hasher, &sub.bake_uvs);
            if let Some(tg) = &tangents {
                hash_f32_slice(&mut hasher, tg);
            }
            candidates.push(CandidateData { sub_idx, material_id: sub.material_id.clone(), positions, normals, tangents, hash: hasher.finish() });
        }

        let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
        for (ci, c) in candidates.iter().enumerate() {
            buckets.entry(c.hash).or_default().push(ci);
        }

        let mut by_sub_idx = HashMap::new();
        let mut next_group = 0usize;
        for indices in buckets.into_values().filter(|v| v.len() >= 2) {
            let mut visited = vec![false; indices.len()];
            for i in 0..indices.len() {
                if visited[i] {
                    continue;
                }
                visited[i] = true;
                let base_ci = indices[i];
                let mut group = vec![base_ci];
                for j in (i + 1)..indices.len() {
                    if !visited[j] && same_local_geom(&candidates[base_ci], &candidates[indices[j]], submeshes) {
                        visited[j] = true;
                        group.push(indices[j]);
                    }
                }
                if group.len() < 2 {
                    continue;
                }
                let gid = next_group;
                next_group += 1;
                for ci in group {
                    let c = &candidates[ci];
                    let (t, r, s) = trs_by_sub[&c.sub_idx];
                    by_sub_idx.insert(
                        c.sub_idx,
                        PreparedInstance {
                            group_id: gid,
                            translation: t,
                            rotation: r,
                            scale: s,
                            positions: c.positions.clone(),
                            normals: c.normals.clone(),
                            tangents: c.tangents.clone(),
                        },
                    );
                }
            }
        }
        Self { by_sub_idx }
    }

    pub fn get(&self, sub_idx: usize) -> Option<&PreparedInstance> {
        self.by_sub_idx.get(&sub_idx)
    }
}

fn node_trs_from_json(node: &Value) -> NodeTrs {
    if let Some(arr) = node.get("matrix").and_then(Value::as_array).filter(|a| a.len() == 16) {
        let m_arr: [f32; 16] = std::array::from_fn(|k| arr[k].as_f64().unwrap_or(0.0) as f32);
        let (s, r, t) = Mat4::from_cols_array(&m_arr).to_scale_rotation_translation();
        return (t.to_array(), r.normalize().to_array(), s.to_array());
    }
    let read3 = |key: &str, def: [f32; 3]| -> [f32; 3] {
        node.get(key)
            .and_then(Value::as_array)
            .filter(|a| a.len() == 3)
            .map(|a| std::array::from_fn(|k| a[k].as_f64().unwrap_or(def[k] as f64) as f32))
            .unwrap_or(def)
    };
    let rot = node
        .get("rotation")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 4)
        .map(|a| {
            Quat::from_xyzw(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
                a[3].as_f64().unwrap_or(1.0) as f32,
            )
            .normalize()
            .to_array()
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    (read3("translation", [0.0; 3]), rot, read3("scale", [1.0; 3]))
}

fn push_instance_accessor(
    root: &mut Value,
    bin: &mut Vec<u8>,
    name: &str,
    data: &[f32],
    acc_type: &str,
    count: usize,
) -> usize {
    let pad = (4 - (bin.len() % 4)) % 4;
    bin.resize(bin.len() + pad, 0);
    let offset = bin.len();
    let raw: &[u8] = cast_slice(data);
    bin.extend_from_slice(raw);
    let bv_idx = root["bufferViews"].as_array().map_or(0, Vec::len);
    root["bufferViews"].as_array_mut().unwrap().push(json!({
        "buffer": 0, "byteOffset": offset, "byteLength": raw.len(), "name": format!("BV_{name}"),
    }));
    let acc_idx = root["accessors"].as_array().map_or(0, Vec::len);
    root["accessors"].as_array_mut().unwrap().push(json!({
        "bufferView": bv_idx, "byteOffset": 0, "componentType": 5126,
        "count": count, "type": acc_type, "name": name,
    }));
    acc_idx
}

pub fn apply_ext_mesh_gpu_instancing(
    glb_bytes: &[u8],
    excluded_material_indices: &BTreeSet<usize>,
) -> T2aResult<(Vec<u8>, GlbInstancingReport)> {
    let glb = Glb::from_slice(glb_bytes)
        .map_err(|err| T2aError::Export(format!("invalid GLB for instancing: {err}")))?;
    let mut root: Value = serde_json::from_slice(&glb.json)?;
    let mut bin = glb.bin.as_deref().unwrap_or(&[]).to_vec();

    let eligible_meshes: BTreeSet<usize> = root
        .get("meshes")
        .and_then(Value::as_array)
        .map(|meshes| {
            meshes
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    m.get("primitives").and_then(Value::as_array).is_some_and(|prims| {
                        prims.iter().all(|p| {
                            p.get("material")
                                .and_then(Value::as_u64)
                                .is_none_or(|mi| !excluded_material_indices.contains(&(mi as usize)))
                        })
                    })
                })
                .map(|(idx, _)| idx)
                .collect()
        })
        .unwrap_or_default();

    let parent_lists: Vec<Vec<usize>> = root
        .get("nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|n| n.get("children").and_then(Value::as_array))
                .map(|ch| ch.iter().filter_map(|v| v.as_u64().map(|x| x as usize)).collect())
                .collect()
        })
        .unwrap_or_default();

    let (mut instanced_groups, mut collapsed_nodes, mut remove_nodes) = (0usize, 0usize, BTreeSet::new());
    for children in parent_lists {
        let mut by_mesh: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let nodes = root.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        for &ni in &children {
            let Some(node) = nodes.get(ni) else { continue };
            let is_leaf = node.get("children").and_then(Value::as_array).is_none_or(Vec::is_empty)
                && node.get("skin").is_none()
                && node.get("extensions").is_none();
            if let (true, Some(mi)) = (is_leaf, node.get("mesh").and_then(Value::as_u64).map(|x| x as usize)) {
                if eligible_meshes.contains(&mi) {
                    by_mesh.entry(mi).or_default().push(ni);
                }
            }
        }
        for (mesh_idx, group) in by_mesh.into_iter().filter(|(_, g)| g.len() >= 2) {
            let count = group.len();
            let (mut ts, mut rs, mut ss) = (Vec::with_capacity(count * 3), Vec::with_capacity(count * 4), Vec::with_capacity(count * 3));
            {
                let nodes_ref = root.get("nodes").and_then(Value::as_array).unwrap();
                for &ni in &group {
                    let (t, r, s) = node_trs_from_json(&nodes_ref[ni]);
                    ts.extend_from_slice(&t);
                    rs.extend_from_slice(&r);
                    ss.extend_from_slice(&s);
                }
            }
            let t_acc = push_instance_accessor(&mut root, &mut bin, &format!("INST_T_{mesh_idx}"), &ts, "VEC3", count);
            let r_acc = push_instance_accessor(&mut root, &mut bin, &format!("INST_R_{mesh_idx}"), &rs, "VEC4", count);
            let s_acc = push_instance_accessor(&mut root, &mut bin, &format!("INST_S_{mesh_idx}"), &ss, "VEC3", count);

            let keep_node = root["nodes"][group[0]].as_object_mut().unwrap();
            for key in ["translation", "rotation", "scale", "matrix"] {
                keep_node.remove(key);
            }
            keep_node.insert(
                "extensions".to_string(),
                json!({ "EXT_mesh_gpu_instancing": { "attributes": { "TRANSLATION": t_acc, "ROTATION": r_acc, "SCALE": s_acc } } }),
            );
            for &drop_idx in &group[1..] {
                remove_nodes.insert(drop_idx);
                collapsed_nodes += 1;
            }
            instanced_groups += 1;
        }
    }

    if instanced_groups == 0 {
        return Ok((glb_bytes.to_vec(), GlbInstancingReport {
            input_bytes: glb_bytes.len() as u64, output_bytes: glb_bytes.len() as u64,
            instanced_groups: 0, collapsed_nodes: 0,
        }));
    }

    if let Some(nodes) = root.get_mut("nodes").and_then(Value::as_array_mut) {
        for n in nodes.iter_mut() {
            if let Some(ch) = n.get_mut("children").and_then(Value::as_array_mut) {
                ch.retain(|v| v.as_u64().is_none_or(|x| !remove_nodes.contains(&(x as usize))));
            }
        }
    }
    let ext_used = root.as_object_mut().unwrap().entry("extensionsUsed").or_insert_with(|| json!([])).as_array_mut().unwrap();
    if !ext_used.iter().any(|v| v.as_str() == Some("EXT_mesh_gpu_instancing")) {
        ext_used.push(json!("EXT_mesh_gpu_instancing"));
    }
    let pad = (4 - (bin.len() % 4)) % 4;
    bin.resize(bin.len() + pad, 0);
    if let Some(bufs) = root.get_mut("buffers").and_then(Value::as_array_mut) {
        if let Some(first) = bufs.first_mut() {
            first["byteLength"] = json!(bin.len());
        }
    }
    let json_bytes = serde_json::to_vec(&root)?;
    let out_bytes = Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: Cow::Owned(json_bytes),
        bin: Some(Cow::Owned(bin)),
    }
    .to_vec()
    .map_err(|err| T2aError::Export(format!("instanced GLB assembly failed: {err}")))?;

    Ok((out_bytes.clone(), GlbInstancingReport {
        input_bytes: glb_bytes.len() as u64, output_bytes: out_bytes.len() as u64,
        instanced_groups, collapsed_nodes,
    }))
}
