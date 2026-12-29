use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

use glam::Mat4;
use gltf::binary::{Glb, Header};
use gltf_json as json;
use gltf_json::accessor::Type as AccessorType;
use gltf_json::mesh::{Mode, Primitive, Semantic};
use gltf_json::scene::UnitQuaternion;
use gltf_json::validation::{Checked, USize64};
use serde_json::json as json_val;
use serde_json::value::RawValue;
use t2a_ir::sha256_hex;
use t2a_types::{
    CanonicalGlbValidation, ConditionedSubmeshData, EncodedMaterialTextures, SkeletonIr,
    SkeletonNodeIr, T2aError, T2aResult, TransformTrs, COMPILER_VERSION,
};

use crate::glb_accessors::{
    claim_unique_node_name, compute_position_bounds, push_f32_accessor, push_index_accessor,
    push_u16_vec4_accessor, transform_rigid_normals, transform_rigid_positions,
    transform_rigid_tangents,
};
use crate::glb_instancing::SharedMeshPlanner;
use crate::glb_materials::append_materials;
use crate::glb_merge_ops::AuthoredSubtrees;
pub use crate::glb_validate::validate_canonical_glb;
use crate::skeleton_math::{apply_trs, trs_to_mat4};
use crate::skeleton_nodes::{append_skeleton_nodes_detailed, SkeletonBuildOutput};
use crate::skin_binding::build_skins;

#[path = "glb_color.rs"]
mod glb_color;
#[path = "glb_motion.rs"]
mod glb_motion;

pub struct CanonicalGlbInput<'a> {
    pub asset_name: &'a str,
    pub submeshes: &'a [ConditionedSubmeshData],
    pub materials: &'a [EncodedMaterialTextures],
    pub skeleton: &'a SkeletonIr,
    pub generator: Option<&'a str>,
    pub include_source_uv: bool,
}

#[derive(Debug, Clone)]
pub struct CanonicalGlbOutput {
    pub bytes: Vec<u8>,
    pub validation: CanonicalGlbValidation,
    pub sha256: String,
}

fn resolve_target_skeleton_node<'a>(
    sub: &ConditionedSubmeshData,
    skel: &'a SkeletonBuildOutput,
    part_by_name: &HashMap<&'a str, &'a str>,
) -> Option<&'a str> {
    if let Some((k, _)) = skel.node_indices.get_key_value(&sub.source_node_id) {
        return Some(k.as_str());
    }
    skel.mesh_id_to_node_id
        .get(&sub.source_node_id)
        .or_else(|| skel.mesh_id_to_node_id.get(&sub.id))
        .map(String::as_str)
        .or_else(|| part_by_name.get(sub.source_node_id.as_str()).copied())
}

fn decompose_exact_trs(m: Mat4) -> Option<TransformTrs> {
    let det = m.determinant();
    if !m.is_finite() || !det.is_finite() || det <= 1e-8 { return None; }
    let (scale, rotation, position) = m.to_scale_rotation_translation();
    if !scale.is_finite() || !rotation.is_finite() || !position.is_finite() || scale.min_element() <= 1e-6 {
        return None;
    }
    let rot = rotation.normalize();
    if !Mat4::from_scale_rotation_translation(scale, rot, position).abs_diff_eq(m, 1e-4) {
        return None;
    }
    Some(TransformTrs { position: position.to_array(), rotation: rot.to_array(), scale: scale.to_array() })
}

fn resolve_skinned_part_parent<'a>(
    sub: &ConditionedSubmeshData,
    desired_world: Mat4,
    skel_by_id: &HashMap<&'a str, &'a SkeletonNodeIr>,
    part_by_name: &HashMap<&'a str, &'a str>,
    skel_out: &'a SkeletonBuildOutput,
    authored: &AuthoredSubtrees<'a>,
    skin_joints: &HashSet<&str>,
) -> Option<(json::Index<json::Node>, TransformTrs)> {
    let start_id = authored.owner(sub).or_else(|| resolve_target_skeleton_node(sub, skel_out, part_by_name))?;
    let mut chain = Vec::new();
    let mut cur = Some(start_id);
    let mut has_part_ancestor = false;
    while let Some(id) = cur {
        if chain.len() > skel_by_id.len() { break; }
        let node = skel_by_id.get(id)?;
        if skin_joints.contains(id) { return None; }
        if node.name.starts_with("T2A_Part_") { has_part_ancestor = true; }
        chain.push(id);
        cur = node.parent_id.as_deref();
    }
    if !has_part_ancestor { return None; }
    for cid in chain {
        let (&idx, &pw) = (skel_out.node_indices.get(cid)?, skel_out.node_world_matrices.get(cid)?);
        if pw.is_finite() && pw.determinant() > 1e-8 {
            if let Some(trs) = decompose_exact_trs(pw.inverse() * desired_world) { return Some((idx, trs)); }
        }
        if skel_by_id[cid].name.starts_with("T2A_Part_") { break; }
    }
    None
}

fn push_node_child(
    root: &mut json::Root,
    parent: json::Index<json::Node>,
    child: json::Index<json::Node>,
) {
    let list = root.nodes[parent.value()].children.get_or_insert_with(Vec::new);
    if !list.contains(&child) { list.push(child); }
}

pub fn write_canonical_glb(input: &CanonicalGlbInput<'_>) -> T2aResult<CanonicalGlbOutput> {
    write_glb(input, None)
}

fn write_glb(input: &CanonicalGlbInput<'_>, motion: Option<&t2a_types::MotionClip>) -> T2aResult<CanonicalGlbOutput> {
    if input.submeshes.is_empty() {
        return Err(T2aError::Export(
            "cannot write canonical GLB with zero submeshes".to_string(),
        ));
    }

    let generator = input
        .generator
        .map(str::to_string)
        .unwrap_or_else(|| format!("Three2Asset/{COMPILER_VERSION}"));

    let mut root = json::Root {
        asset: json::Asset {
            generator: Some(generator),
            version: "2.0".to_string(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bin: Vec<u8> = Vec::new();
    let mut extensions_used = BTreeSet::new();

    let mat_res = append_materials(&mut root, &mut bin, input.materials, &mut extensions_used);
    let mut fallback_mat: Option<json::Index<json::Material>> = None;

    let asset_root_idx = root.push(json::Node {
        name: Some(if input.asset_name.is_empty() {
            "T2A_AssetRoot".to_string()
        } else {
            input.asset_name.to_string()
        }),
        ..Default::default()
    });
    let mut skel_out = append_skeleton_nodes_detailed(&mut root, input.skeleton, asset_root_idx)?;
    let skins = build_skins(&mut root, &mut bin, input, &mut skel_out)?;
    let mut used_node_names: BTreeSet<String> = root.nodes.iter().filter_map(|n| n.name.clone()).collect();
    let authored = AuthoredSubtrees::collect(input.skeleton);
    let skel_by_id: HashMap<&str, &SkeletonNodeIr> = input.skeleton.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let part_by_name: HashMap<&str, &str> = input.skeleton.nodes.iter()
        .filter(|n| n.name.starts_with("T2A_Part_"))
        .map(|n| (n.name.as_str(), n.id.as_str()))
        .collect();
    let skin_joints: HashSet<&str> = input.submeshes.iter()
        .flat_map(|s| s.skin_bone_node_ids.iter().map(String::as_str))
        .collect();
    let moving = |sub: &ConditionedSubmeshData| motion.is_some_and(|clip| clip.parts.contains_key(&sub.id));
    let mut motion_nodes = HashMap::new();
    let rigid_parents: Vec<Option<(json::Index<json::Node>, Mat4)>> = input
        .submeshes
        .iter()
        .zip(&skins)
        .map(|(sub, skin)| {
            if skin.is_some() || moving(sub) { return None; }
            let nid = resolve_target_skeleton_node(sub, &skel_out, &part_by_name)?;
            let world = *skel_out.node_world_matrices.get(nid)?;
            if !skel_out.node_rigid_unit.get(nid).copied().unwrap_or(false) {
                let det = world.determinant();
                if authored.owner(sub) != Some(nid) || !world.is_finite() || !det.is_finite() || det <= 0. { return None; }
            }
            let inverse = world.inverse();
            inverse.is_finite().then_some((*skel_out.node_indices.get(nid)?, inverse))
        })
        .collect();
    let parent_invs: Vec<Option<Mat4>> = rigid_parents.iter().map(|rp| rp.map(|(_, inv)| inv)).collect();
    let shared_planner = SharedMeshPlanner::build(input.submeshes, &mat_res.material_uses_world_space, &parent_invs);
    let mut shared_meshes: HashMap<usize, json::Index<json::Mesh>> = HashMap::new();

    for (sub_i, sub) in input.submeshes.iter().enumerate() {
        let vcount = sub.positions.len() / 3;
        if vcount == 0 || !sub.positions.len().is_multiple_of(3) || sub.indices.is_empty() {
            return Err(T2aError::Export(format!("submesh '{}' has invalid vertex/index counts", sub.id)));
        }
        if sub.normals.len() != vcount * 3 {
            return Err(T2aError::Export(format!("submesh '{}' normals len {} != {}", sub.id, sub.normals.len(), vcount * 3)));
        }
        if sub.bake_uvs.len() != vcount * 2 {
            return Err(T2aError::Export(format!("submesh '{}' bake_uvs len {} != {}", sub.id, sub.bake_uvs.len(), vcount * 2)));
        }

        let skin = skins[sub_i].as_ref();
        let skin_idx = skin.map(|s| s.index);
        if moving(sub) && skin_idx.is_some() {
            return Err(T2aError::Export(format!("world-space motion cannot target skinned submesh '{}'", sub.id)));
        }
        let bound_node_id = resolve_target_skeleton_node(sub, &skel_out, &part_by_name).map(str::to_string);
        let rigid_parent = if skin_idx.is_none() { rigid_parents[sub_i] } else { None };
        let frame = skin.and_then(|s| s.frame);
        let skinned_parent = if skin_idx.is_some() {
            let desired_world = frame.map(|t| trs_to_mat4(&t)).unwrap_or(Mat4::IDENTITY);
            resolve_skinned_part_parent(sub, desired_world, &skel_by_id, &part_by_name, &skel_out, &authored, &skin_joints)
        } else {
            None
        };
        let to_local = frame.map(|t| trs_to_mat4(&t).inverse()).or_else(|| rigid_parent.map(|(_, inv)| inv));
        let inst = if !moving(sub) && skin_idx.is_none() && authored.owner(sub).is_none() {
            shared_planner.get(sub_i)
        } else {
            None
        };
        let mesh_idx = if let Some(cached) = inst.and_then(|p| shared_meshes.get(&p.group_id).copied()) {
            cached
        } else {
            let pos_cow: Cow<'_, [f32]> = match (inst, to_local) {
                (Some(p), _) => Cow::Borrowed(&p.positions),
                (None, Some(inv_m)) => Cow::Owned(transform_rigid_positions(&sub.positions, inv_m)),
                (None, None) => Cow::Borrowed(&sub.positions),
            };
            let norm_cow: Cow<'_, [f32]> = match (inst, to_local) {
                (Some(p), _) => Cow::Borrowed(&p.normals),
                (None, Some(inv_m)) => Cow::Owned(transform_rigid_normals(&sub.normals, inv_m)),
                (None, None) => Cow::Borrowed(&sub.normals),
            };
            let bounds = compute_position_bounds(&pos_cow)?;
            let mut attrs = BTreeMap::new();
            attrs.insert(Checked::Valid(Semantic::Positions), push_f32_accessor(&mut root, &mut bin, &format!("{}_POS", sub.id), &pos_cow, AccessorType::Vec3, vcount, Some(bounds))?);
            attrs.insert(Checked::Valid(Semantic::Normals), push_f32_accessor(&mut root, &mut bin, &format!("{}_NRM", sub.id), &norm_cow, AccessorType::Vec3, vcount, None)?);
            let tan_slice = inst.and_then(|p| p.tangents.as_deref()).or(sub.tangents.as_deref());
            if let Some(tangents) = tan_slice.filter(|t| !t.is_empty()) {
                if tangents.len() != vcount * 4 {
                    return Err(T2aError::Export(format!("submesh '{}' tangents len {} != {}", sub.id, tangents.len(), vcount * 4)));
                }
                let tan_cow: Cow<'_, [f32]> = match (inst, to_local) {
                    (Some(_), _) | (None, None) => Cow::Borrowed(tangents),
                    (None, Some(inv_m)) => Cow::Owned(transform_rigid_tangents(tangents, inv_m)),
                };
                attrs.insert(Checked::Valid(Semantic::Tangents), push_f32_accessor(&mut root, &mut bin, &format!("{}_TAN", sub.id), &tan_cow, AccessorType::Vec4, vcount, None)?);
            }
            attrs.insert(Checked::Valid(Semantic::TexCoords(0)), push_f32_accessor(&mut root, &mut bin, &format!("{}_UV0", sub.id), &sub.bake_uvs, AccessorType::Vec2, vcount, None)?);
            if input.include_source_uv {
                if let Some(src_uvs) = sub.source_uvs.as_ref().filter(|u| u.len() == vcount * 2) {
                    attrs.insert(Checked::Valid(Semantic::TexCoords(1)), push_f32_accessor(&mut root, &mut bin, &format!("{}_UV1", sub.id), src_uvs, AccessorType::Vec2, vcount, None)?);
                }
            }
            if let Some(skin) = skin {
                attrs.insert(Checked::Valid(Semantic::Joints(0)), push_u16_vec4_accessor(&mut root, &mut bin, &format!("{}_JNT0", sub.id), skin.joints, vcount)?);
                attrs.insert(Checked::Valid(Semantic::Weights(0)), push_f32_accessor(&mut root, &mut bin, &format!("{}_WGT0", sub.id), skin.weights, AccessorType::Vec4, vcount, None)?);
            }
            // WHY(spec): glTF 2.0 multiplies COLOR_0 by baseColorTexture; omitting COLOR_0 when baked prevents double-multiply.
            let has_baked_color = mat_res.baked_color_flags.get(&sub.material_id).copied().unwrap_or(false);
            let mat_uses_vc = mat_res.material_uses_vertex_colors.get(&sub.material_id).copied().unwrap_or(false);
            if !has_baked_color && mat_uses_vc {
                if let Some(colors) = sub.colors.as_ref().filter(|c| !c.is_empty()) {
                    let acc_ty = (colors.len() == vcount * 4).then_some(AccessorType::Vec4)
                        .or_else(|| (colors.len() == vcount * 3).then_some(AccessorType::Vec3));
                    if let Some(ty) = acc_ty {
                        attrs.insert(Checked::Valid(Semantic::Colors(0)), push_f32_accessor(&mut root, &mut bin, &format!("{}_COL0", sub.id), colors, ty, vcount, None)?);
                    }
                }
            }
            let idx_acc = push_index_accessor(&mut root, &mut bin, &format!("{}_IDX", sub.id), &sub.indices, vcount)?;
            let mat_idx = match mat_res.material_indices.get(&sub.material_id).copied() {
                Some(idx) => idx,
                None => *fallback_mat.get_or_insert_with(|| root.push(json::Material { name: Some("T2A_DefaultMaterial".to_string()), ..Default::default() })),
            };
            let new_idx = root.push(json::Mesh {
                extensions: None, extras: None,
                name: Some(if sub.name.is_empty() { format!("Mesh_{sub_i}") } else { sub.name.clone() }),
                primitives: vec![Primitive {
                    attributes: attrs, extensions: None, extras: None, indices: Some(idx_acc),
                    material: Some(mat_idx), mode: Checked::Valid(Mode::Triangles), targets: None,
                }],
                weights: None,
            });
            if let Some(p) = inst { shared_meshes.insert(p.group_id, new_idx); }
            new_idx
        };

        let extras = if rigid_parent.is_none() && skinned_parent.is_none() {
            bound_node_id.as_ref().and_then(|nid| {
                serde_json::to_string(&json_val!({ "three2assetBoundNodeId": nid })).ok().and_then(|s| RawValue::from_string(s).ok())
            })
        } else {
            None
        };

        let base_node_name = if sub.name.is_empty() { sub.id.as_str() } else { sub.name.as_str() };
        let unique_node_name = claim_unique_node_name(&mut used_node_names, base_node_name);
        let mut mesh_node = json::Node {
            mesh: Some(mesh_idx),
            skin: skin_idx,
            name: Some(unique_node_name),
            extras,
            ..Default::default()
        };
        let parent_node = if let Some((p, local_trs)) = skinned_parent {
            apply_trs(&mut mesh_node, &local_trs);
            p
        } else {
            mesh_node.translation = frame.map(|t| t.position).or_else(|| inst.map(|p| p.translation));
            mesh_node.rotation = frame.map(|t| UnitQuaternion(t.rotation)).or_else(|| inst.map(|p| UnitQuaternion(p.rotation)));
            mesh_node.scale = frame.map(|t| t.scale).or_else(|| inst.map(|p| p.scale));
            rigid_parent.map(|(p, _)| p).unwrap_or(asset_root_idx)
        };
        let mesh_node_idx = root.push(mesh_node);
        push_node_child(&mut root, parent_node, mesh_node_idx);
        if moving(sub) && motion_nodes.insert(sub.id.as_str(), (mesh_node_idx, vcount)).is_some() {
            return Err(T2aError::Export(format!("ambiguous motion target '{}'", sub.id)));
        }
    }

    let color_targets = match motion {
        Some(clip) => glb_motion::append(&mut root, &mut bin, clip, &motion_nodes)?,
        None => Vec::new(),
    };

    let scene_idx = root.push(json::Scene { extensions: None, extras: None, name: Some("Three2AssetScene".to_string()), nodes: vec![asset_root_idx] });
    root.scene = Some(scene_idx);
    root.extensions_used = extensions_used.into_iter().collect();

    let pad = (4 - (bin.len() % 4)) % 4;
    bin.resize(bin.len() + pad, 0);
    root.buffers.push(json::Buffer { byte_length: USize64::from(bin.len()), name: Some("T2A_BinBuffer".to_string()), uri: None, extensions: None, extras: None });

    let json_bytes = glb_color::serialize(&root, color_targets)?;
    let glb = Glb { header: Header { magic: *b"glTF", version: 2, length: 0 }, json: Cow::Owned(json_bytes), bin: Some(Cow::Owned(bin)) };
    let bytes = glb.to_vec().map_err(|err| T2aError::Export(format!("GLB assembly failed: {err}")))?;
    let validation = validate_canonical_glb(&bytes)?;
    if !validation.valid {
        return Err(T2aError::Export(format!("canonical GLB self-validation failed: {}", validation.issues.join("; "))));
    }
    let sha256 = sha256_hex(&bytes);
    Ok(CanonicalGlbOutput { bytes, validation, sha256 })
}

pub fn write_canonical_glb_to_file(input: &CanonicalGlbInput<'_>, out_path: &Path) -> T2aResult<CanonicalGlbOutput> {
    save_glb(write_canonical_glb(input)?, out_path)
}

pub fn write_animated_glb_to_file(
    input: &CanonicalGlbInput<'_>,
    motion: &t2a_types::MotionClip,
    out_path: &Path,
) -> T2aResult<CanonicalGlbOutput> {
    save_glb(write_glb(input, Some(motion))?, out_path)
}

fn save_glb(output: CanonicalGlbOutput, out_path: &Path) -> T2aResult<CanonicalGlbOutput> {
    if let Some(parent) = out_path.parent() { fs::create_dir_all(parent)?; }
    fs::write(out_path, &output.bytes)?;
    Ok(output)
}
