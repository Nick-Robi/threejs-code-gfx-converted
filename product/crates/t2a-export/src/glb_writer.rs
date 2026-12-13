use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use glam::{Mat4, Vec3};
use gltf::binary::{Glb, Header};
use gltf_json as json;
use gltf_json::accessor::Type as AccessorType;
use gltf_json::mesh::{Mode, Primitive, Semantic};
use gltf_json::validation::{Checked, USize64};
use serde_json::json as json_val;
use serde_json::value::RawValue;
use t2a_ir::sha256_hex;
use t2a_types::{
    CanonicalGlbValidation, ConditionedSubmeshData, EncodedMaterialTextures, SkeletonIr, T2aError,
    T2aResult, COMPILER_VERSION,
};

use crate::glb_accessors::{
    claim_unique_node_name, compute_position_bounds, push_f32_accessor, push_index_accessor,
    push_mat4_accessor, push_u16_vec4_accessor,
};
use crate::glb_materials::append_materials;
pub use crate::glb_validate::validate_canonical_glb;
use crate::skeleton_nodes::{append_skeleton_nodes_detailed, SkeletonBuildOutput};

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

fn transform_rigid_positions(positions: &[f32], inv_m: Mat4) -> Vec<f32> {
    let mut out = Vec::with_capacity(positions.len());
    for chunk in positions.as_chunks::<3>().0 {
        let p = inv_m.transform_point3(Vec3::from_array(*chunk));
        out.extend_from_slice(&p.to_array());
    }
    out
}

fn transform_rigid_normals(normals: &[f32], inv_m: Mat4) -> Vec<f32> {
    let mut out = Vec::with_capacity(normals.len());
    for chunk in normals.as_chunks::<3>().0 {
        let v = inv_m.transform_vector3(Vec3::from_array(*chunk));
        let n = if v.length_squared() > 1e-12 { v.normalize() } else { Vec3::Y };
        out.extend_from_slice(&n.to_array());
    }
    out
}

fn transform_rigid_tangents(tangents: &[f32], inv_m: Mat4) -> Vec<f32> {
    let mut out = Vec::with_capacity(tangents.len());
    for chunk in tangents.as_chunks::<4>().0 {
        let v = inv_m.transform_vector3(Vec3::new(chunk[0], chunk[1], chunk[2]));
        let t = if v.length_squared() > 1e-12 { v.normalize() } else { Vec3::X };
        out.extend_from_slice(&[t.x, t.y, t.z, chunk[3]]);
    }
    out
}

fn resolve_target_skeleton_node<'a>(
    sub: &ConditionedSubmeshData,
    skel: &'a SkeletonBuildOutput,
) -> Option<&'a str> {
    if let Some((k, _)) = skel.node_indices.get_key_value(&sub.source_node_id) {
        return Some(k.as_str());
    }
    skel.mesh_id_to_node_id
        .get(&sub.source_node_id)
        .or_else(|| skel.mesh_id_to_node_id.get(&sub.id))
        .map(String::as_str)
}

fn push_node_child(
    root: &mut json::Root,
    parent: json::Index<json::Node>,
    child: json::Index<json::Node>,
) {
    let list = root.nodes[parent.value()]
        .children
        .get_or_insert_with(Vec::new);
    if !list.contains(&child) {
        list.push(child);
    }
}

fn build_submesh_skin(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    sub: &ConditionedSubmeshData,
    skel: &SkeletonBuildOutput,
) -> T2aResult<Option<json::Index<json::Skin>>> {
    if sub.skin_bone_node_ids.is_empty()
        || sub.skin_joints.is_none()
        || sub.skin_weights.is_none()
    {
        return Ok(None);
    }
    let mut joints = Vec::with_capacity(sub.skin_bone_node_ids.len());
    let mut ibms = Vec::with_capacity(sub.skin_bone_node_ids.len());
    for bone_id in &sub.skin_bone_node_ids {
        let Some(&node_idx) = skel.node_indices.get(bone_id) else {
            return Ok(None);
        };
        let world_m = skel
            .node_world_matrices
            .get(bone_id)
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        joints.push(node_idx);
        ibms.push(world_m.inverse().to_cols_array());
    }
    let ibm_acc = push_mat4_accessor(root, bin, &format!("{}_IBM", sub.id), &ibms)?;
    let skin_idx = root.push(json::Skin {
        extensions: None,
        extras: None,
        inverse_bind_matrices: Some(ibm_acc),
        joints,
        name: Some(format!("Skin_{}", sub.id)),
        skeleton: Some(skel.skeleton_root),
    });
    Ok(Some(skin_idx))
}

pub fn write_canonical_glb(input: &CanonicalGlbInput<'_>) -> T2aResult<CanonicalGlbOutput> {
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
    let skel_out = append_skeleton_nodes_detailed(&mut root, input.skeleton, asset_root_idx)?;
    let mut used_node_names: BTreeSet<String> = root.nodes.iter().filter_map(|n| n.name.clone()).collect();

    for (sub_i, sub) in input.submeshes.iter().enumerate() {
        let vcount = sub.positions.len() / 3;
        if vcount == 0 || !sub.positions.len().is_multiple_of(3) || sub.indices.is_empty() {
            return Err(T2aError::Export(format!(
                "submesh '{}' has invalid vertex/index counts",
                sub.id
            )));
        }
        if sub.normals.len() != vcount * 3 {
            return Err(T2aError::Export(format!(
                "submesh '{}' normals len {} != {}",
                sub.id, sub.normals.len(), vcount * 3
            )));
        }
        if sub.bake_uvs.len() != vcount * 2 {
            return Err(T2aError::Export(format!(
                "submesh '{}' bake_uvs len {} != {}",
                sub.id, sub.bake_uvs.len(), vcount * 2
            )));
        }

        let skin_idx = build_submesh_skin(&mut root, &mut bin, sub, &skel_out)?;
        let bound_node_id = resolve_target_skeleton_node(sub, &skel_out).map(str::to_string);
        let rigid_parent = if skin_idx.is_none() {
            bound_node_id.as_deref().and_then(|nid| {
                let rigid = skel_out.node_rigid_unit.get(nid).copied().unwrap_or(false);
                if rigid {
                    let node_idx = *skel_out.node_indices.get(nid)?;
                    let world_m = *skel_out.node_world_matrices.get(nid)?;
                    Some((node_idx, world_m.inverse()))
                } else {
                    None
                }
            })
        } else {
            None
        };

        let pos_cow: Cow<'_, [f32]> = match rigid_parent {
            Some((_, inv_m)) => Cow::Owned(transform_rigid_positions(&sub.positions, inv_m)),
            None => Cow::Borrowed(&sub.positions),
        };
        let norm_cow: Cow<'_, [f32]> = match rigid_parent {
            Some((_, inv_m)) => Cow::Owned(transform_rigid_normals(&sub.normals, inv_m)),
            None => Cow::Borrowed(&sub.normals),
        };

        let bounds = compute_position_bounds(&pos_cow)?;
        let mut attrs = BTreeMap::new();
        attrs.insert(
            Checked::Valid(Semantic::Positions),
            push_f32_accessor(&mut root, &mut bin, &format!("{}_POS", sub.id), &pos_cow, AccessorType::Vec3, vcount, Some(bounds))?,
        );
        attrs.insert(
            Checked::Valid(Semantic::Normals),
            push_f32_accessor(&mut root, &mut bin, &format!("{}_NRM", sub.id), &norm_cow, AccessorType::Vec3, vcount, None)?,
        );

        if let Some(tangents) = sub.tangents.as_ref().filter(|t| !t.is_empty()) {
            if tangents.len() != vcount * 4 {
                return Err(T2aError::Export(format!(
                    "submesh '{}' tangents len {} != {}", sub.id, tangents.len(), vcount * 4
                )));
            }
            let tan_cow: Cow<'_, [f32]> = match rigid_parent {
                Some((_, inv_m)) => Cow::Owned(transform_rigid_tangents(tangents, inv_m)),
                None => Cow::Borrowed(tangents),
            };
            attrs.insert(
                Checked::Valid(Semantic::Tangents),
                push_f32_accessor(&mut root, &mut bin, &format!("{}_TAN", sub.id), &tan_cow, AccessorType::Vec4, vcount, None)?,
            );
        }

        attrs.insert(
            Checked::Valid(Semantic::TexCoords(0)),
            push_f32_accessor(&mut root, &mut bin, &format!("{}_UV0", sub.id), &sub.bake_uvs, AccessorType::Vec2, vcount, None)?,
        );

        if input.include_source_uv {
            if let Some(src_uvs) = sub.source_uvs.as_ref().filter(|u| u.len() == vcount * 2) {
                attrs.insert(
                    Checked::Valid(Semantic::TexCoords(1)),
                    push_f32_accessor(&mut root, &mut bin, &format!("{}_UV1", sub.id), src_uvs, AccessorType::Vec2, vcount, None)?,
                );
            }
        }

        if skin_idx.is_some() {
            if let (Some(joints), Some(weights)) = (&sub.skin_joints, &sub.skin_weights) {
                attrs.insert(
                    Checked::Valid(Semantic::Joints(0)),
                    push_u16_vec4_accessor(&mut root, &mut bin, &format!("{}_JNT0", sub.id), joints, vcount)?,
                );
                attrs.insert(
                    Checked::Valid(Semantic::Weights(0)),
                    push_f32_accessor(&mut root, &mut bin, &format!("{}_WGT0", sub.id), weights, AccessorType::Vec4, vcount, None)?,
                );
            }
        }

        // WHY(spec): glTF 2.0 multiplies COLOR_0 by baseColorTexture; omitting COLOR_0 when baked prevents double-multiply.
        let has_baked_color = mat_res.baked_color_flags.get(&sub.material_id).copied().unwrap_or(false);
        let mat_uses_vc = mat_res.material_uses_vertex_colors.get(&sub.material_id).copied().unwrap_or(false);
        if !has_baked_color && mat_uses_vc {
            if let Some(colors) = sub.colors.as_ref().filter(|c| !c.is_empty()) {
                let acc_ty = if colors.len() == vcount * 4 {
                    Some(AccessorType::Vec4)
                } else if colors.len() == vcount * 3 {
                    Some(AccessorType::Vec3)
                } else {
                    None
                };
                if let Some(ty) = acc_ty {
                    attrs.insert(
                        Checked::Valid(Semantic::Colors(0)),
                        push_f32_accessor(&mut root, &mut bin, &format!("{}_COL0", sub.id), colors, ty, vcount, None)?,
                    );
                }
            }
        }

        let idx_acc = push_index_accessor(&mut root, &mut bin, &format!("{}_IDX", sub.id), &sub.indices, vcount)?;
        let mat_idx = match mat_res.material_indices.get(&sub.material_id).copied() {
            Some(idx) => idx,
            None => *fallback_mat.get_or_insert_with(|| {
                root.push(json::Material { name: Some("T2A_DefaultMaterial".to_string()), ..Default::default() })
            }),
        };

        let mesh_idx = root.push(json::Mesh {
            extensions: None,
            extras: None,
            name: Some(if sub.name.is_empty() { format!("Mesh_{sub_i}") } else { sub.name.clone() }),
            primitives: vec![Primitive {
                attributes: attrs,
                extensions: None,
                extras: None,
                indices: Some(idx_acc),
                material: Some(mat_idx),
                mode: Checked::Valid(Mode::Triangles),
                targets: None,
            }],
            weights: None,
        });

        let extras = if rigid_parent.is_none() {
            if let Some(nid) = &bound_node_id {
                let raw = serde_json::to_string(&json_val!({ "three2assetBoundNodeId": nid }))?;
                RawValue::from_string(raw).ok()
            } else {
                None
            }
        } else {
            None
        };

        let base_node_name = if sub.name.is_empty() { sub.id.as_str() } else { sub.name.as_str() };
        let unique_node_name = claim_unique_node_name(&mut used_node_names, base_node_name);
        let mesh_node_idx = root.push(json::Node {
            mesh: Some(mesh_idx),
            skin: skin_idx,
            name: Some(unique_node_name),
            extras,
            ..Default::default()
        });
        let parent_node = rigid_parent.map(|(p, _)| p).unwrap_or(asset_root_idx);
        push_node_child(&mut root, parent_node, mesh_node_idx);
    }

    let scene_idx = root.push(json::Scene {
        extensions: None,
        extras: None,
        name: Some("Three2AssetScene".to_string()),
        nodes: vec![asset_root_idx],
    });
    root.scene = Some(scene_idx);
    root.extensions_used = extensions_used.into_iter().collect();

    let pad = (4 - (bin.len() % 4)) % 4;
    bin.resize(bin.len() + pad, 0);
    root.buffers.push(json::Buffer {
        byte_length: USize64::from(bin.len()),
        name: Some("T2A_BinBuffer".to_string()),
        uri: None,
        extensions: None,
        extras: None,
    });

    let json_bytes = json::serialize::to_vec(&root)
        .map_err(|err| T2aError::Export(format!("glTF JSON serialization failed: {err}")))?;
    let glb = Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: Cow::Owned(json_bytes),
        bin: Some(Cow::Owned(bin)),
    };
    let bytes = glb
        .to_vec()
        .map_err(|err| T2aError::Export(format!("GLB assembly failed: {err}")))?;
    let validation = validate_canonical_glb(&bytes)?;
    if !validation.valid {
        return Err(T2aError::Export(format!(
            "canonical GLB self-validation failed: {}",
            validation.issues.join("; ")
        )));
    }
    let sha256 = sha256_hex(&bytes);
    Ok(CanonicalGlbOutput { bytes, validation, sha256 })
}

pub fn write_canonical_glb_to_file(
    input: &CanonicalGlbInput<'_>,
    out_path: &Path,
) -> T2aResult<CanonicalGlbOutput> {
    let output = write_canonical_glb(input)?;
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, &output.bytes)?;
    Ok(output)
}
