use std::{collections::{BTreeMap, BTreeSet}, path::Path, sync::Arc};
use crate::scene_pose::{PrimitiveSkin, ScenePose};
use gltf::{Document, Node};

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use t2a_types::{Box3Bounds, MaterialAlphaMode, T2aError, T2aResult};

pub use crate::glb_textures::CpuTexture;
use crate::glb_textures::{combine_orm_textures, image_data_to_rgba8};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl MeshVertex {
    pub const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x4,
        3 => Float32x2,
        4 => Float32x4,
    ];

    pub const fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadedMaterial {
    pub name: String,
    pub base_color_factor: [f32; 4],
    pub metallic_factor: f32,
    pub roughness_factor: f32,
    pub emissive_factor: [f32; 3],
    pub emissive_strength: f32,
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub ior: f32,
    pub alpha_mode: MaterialAlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub unlit: bool,
    pub shade_color: Option<[f32; 3]>,
    pub shading_toony: f32,
    pub shading_shift: f32,
    pub outline_width_m: f32,
    pub outline_color: [f32; 3],
    pub scene_pose: Option<Arc<ScenePose>>,
    pub base_color_tex: Option<CpuTexture>,
    pub normal_tex: Option<CpuTexture>,
    pub orm_tex: Option<CpuTexture>,
    pub emissive_tex: Option<CpuTexture>,
}

impl Default for LoadedMaterial {
    fn default() -> Self {
        Self {
            name: "default".to_string(),
            base_color_factor: [0.8, 0.8, 0.8, 1.0],
            metallic_factor: 0.0,
            roughness_factor: 0.65,
            emissive_factor: [0.0, 0.0, 0.0],
            emissive_strength: 1.0,
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            ior: 1.5,
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            unlit: false,
            shade_color: None,
            shading_toony: 0.92,
            shading_shift: -0.04,
            outline_width_m: 0.,
            outline_color: [0.015, 0.008, 0.021],
            scene_pose: None,
            base_color_tex: None,
            normal_tex: None,
            orm_tex: None,
            emissive_tex: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadedPrimitive {
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
    pub material_index: usize,
}

#[derive(Debug, Clone)]
pub struct LoadedGlbScene {
    pub primitives: Vec<LoadedPrimitive>,
    pub materials: Vec<LoadedMaterial>,
    pub bounds: Box3Bounds,
}

impl Default for LoadedGlbScene {
    fn default() -> Self {
        Self {
            primitives: Vec::new(), materials: Vec::new(),
            bounds: Box3Bounds { min: [-0.5, 0.0, -0.5], max: [0.5, 1.0, 0.5] },
        }
    }
}

fn mtoon_material(mat: &gltf::Material<'_>) -> LoadedMaterial {
    use gltf::json::{deserialize::from_str, Value};
    let mut out = LoadedMaterial::default();
    let extras = mat.extras().as_ref().and_then(|raw| from_str::<Value>(raw.get()).ok());
    let Some(profile) = mat.extension_value("VRMC_materials_mtoon")
        .or_else(|| extras.as_ref()?.get("vrmMtoon"))
        .or_else(|| extras.as_ref()?.get("t2aMtoon"))
    else { return out; };
    let number = |v: &Value| v.as_f64().map(|n| n as f32).filter(|n| n.is_finite());
    let get = |key: &str| profile.get(format!("{key}Factor")).or_else(|| profile.get(key));
    let rgb = |key| {
        let c = get(key)?.as_array()?;
        Some([number(c.first()?)?, number(c.get(1)?)?, number(c.get(2)?)?].map(|v| v.clamp(0., 1.)))
    };
    out.shade_color = rgb("shadeColor");
    out.shading_toony = get("shadingToony").and_then(number).unwrap_or(out.shading_toony).clamp(0., 1.);
    out.shading_shift = get("shadingShift").and_then(number).unwrap_or(out.shading_shift).clamp(-1., 1.);
    if matches!(profile["outlineWidthMode"].as_str(), None | Some("worldCoordinates")) {
        out.outline_width_m = get("outlineWidth").or_else(|| profile.get("outlineWidthM"))
            .and_then(number).unwrap_or(0.).max(0.);
    }
    out.outline_color = rgb("outlineColor").unwrap_or(out.outline_color);
    out
}

fn fallback_tangent(n: Vec3) -> Vec4 {
    let up = if n.y.abs() < 0.99 { Vec3::Y } else { Vec3::X };
    let t = up.cross(n).normalize_or_zero();
    if t.length_squared() < 1e-6 {
        Vec4::new(1.0, 0.0, 0.0, 1.0)
    } else {
        Vec4::new(t.x, t.y, t.z, 1.0)
    }
}

fn compute_missing_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (a as usize, b as usize, c as usize);
        if i0 < positions.len() && i1 < positions.len() && i2 < positions.len() {
            let fn_vec = (positions[i1] - positions[i0]).cross(positions[i2] - positions[i0]);
            acc[i0] += fn_vec;
            acc[i1] += fn_vec;
            acc[i2] += fn_vec;
        }
    }
    acc.into_iter()
        .map(|n| {
            let unit = n.normalize_or_zero();
            if unit.length_squared() < 0.25 { Vec3::Y } else { unit }
        })
        .collect()
}

fn extract_node_primitives(
    node: &gltf::Node<'_>,
    world: Mat4,
    buffers: &[gltf::buffer::Data],
    out: &mut Vec<LoadedPrimitive>,
    pose: &mut ScenePose,
    bmin: &mut Vec3,
    bmax: &mut Vec3,
) {
    let linear3 = Mat3::from_mat4(world);
    let det = linear3.determinant();
    let normal_mat = if det.abs() > 1e-12 {
        linear3.inverse().transpose()
    } else {
        Mat3::IDENTITY
    };
    let flipped = det < 0.0;

    if let Some(mesh) = node.mesh() {
        for prim in mesh.primitives() {
            if prim.mode() != gltf::mesh::Mode::Triangles { continue; }
            let reader = prim.reader(|buf| Some(&buffers[buf.index()]));
            let Some(pos_iter) = reader.read_positions() else {
                continue;
            };
            let raw_positions: Vec<Vec3> = pos_iter.map(Vec3::from).collect();
            if raw_positions.is_empty() {
                continue;
            }

            let mut indices: Vec<u32> = match reader.read_indices() {
                Some(idx) => idx.into_u32().collect(),
                None => (0..raw_positions.len() as u32).collect(),
            };
            if flipped {
                for tri in indices.as_chunks_mut::<3>().0 {
                    tri.swap(1, 2);
                }
            }

            let raw_normals: Vec<Vec3> = match reader.read_normals() {
                Some(iter) => iter.map(Vec3::from).collect(),
                None => compute_missing_normals(&raw_positions, &indices),
            };
            let raw_tangents: Option<Vec<Vec4>> =
                reader.read_tangents().map(|iter| iter.map(Vec4::from).collect());
            let raw_uvs: Vec<Vec2> = match reader.read_tex_coords(0) {
                Some(tc) => tc.into_f32().map(Vec2::from).collect(),
                None => vec![Vec2::ZERO; raw_positions.len()],
            };
            let raw_colors: Vec<Vec4> = match reader.read_colors(0) {
                Some(cols) => cols.into_rgba_f32().map(Vec4::from).collect(),
                None => vec![Vec4::ONE; raw_positions.len()],
            };

            let mut vertices = Vec::with_capacity(raw_positions.len());
            for (i, &raw_pos) in raw_positions.iter().enumerate() {
                let wp = world.transform_point3(raw_pos);
                *bmin = bmin.min(wp);
                *bmax = bmax.max(wp);

                let wn_u = (normal_mat * raw_normals.get(i).copied().unwrap_or(Vec3::Y)).normalize_or_zero();
                let wn = if wn_u.length_squared() < 0.25 { Vec3::Y } else { wn_u };
                let wt = if let Some(tangs) = &raw_tangents {
                    let t = tangs.get(i).copied().unwrap_or(Vec4::new(1.0, 0.0, 0.0, 1.0));
                    let tv = (linear3 * t.truncate()).normalize_or_zero();
                    let w = if flipped { -t.w } else { t.w };
                    if tv.length_squared() < 0.25 {
                        fallback_tangent(wn)
                    } else {
                        Vec4::new(tv.x, tv.y, tv.z, if w >= 0.0 { 1.0 } else { -1.0 })
                    }
                } else {
                    fallback_tangent(wn)
                };
                vertices.push(MeshVertex {
                    position: wp.to_array(),
                    normal: wn.to_array(),
                    tangent: wt.to_array(),
                    uv: raw_uvs.get(i).copied().unwrap_or(Vec2::ZERO).to_array(),
                    color: raw_colors.get(i).copied().unwrap_or(Vec4::ONE).to_array(),
                });
            }

            if let (Some(skin), Some(joints), Some(weights)) = (node.skin(), reader.read_joints(0), reader.read_weights(0)) {
                pose.primitive_skins.insert(out.len(), PrimitiveSkin {
                    joint_names: skin.joints().map(|j| j.name().unwrap_or_default().to_owned()).collect(),
                    joints: joints.into_u16().collect(),
                    weights: weights.into_f32().collect(),
                });
            }
            out.push(LoadedPrimitive {
                vertices,
                indices,
                material_index: prim.material().index().map(|idx| idx + 1).unwrap_or(0),
            });
        }
    }
}

pub fn load_glb_bytes(bytes: &[u8]) -> T2aResult<LoadedGlbScene> {
    let (doc, buffers, images) = gltf::import_slice(bytes)
        .map_err(|err| T2aError::Gpu(format!("failed to import GLB: {err}")))?;
    let cpu_images: Vec<CpuTexture> = images.iter().map(image_data_to_rgba8).collect();
    let tex_for = |idx: usize| cpu_images.get(idx).cloned();

    let mut materials = Vec::with_capacity(doc.materials().len() + 1);
    let (nodes, mut pose) = posed_nodes(&doc);
    materials.push(LoadedMaterial::default());
    for mat in doc.materials() {
        let pbr = mat.pbr_metallic_roughness();
        let normal_info = mat.normal_texture();
        let occ_info = mat.occlusion_texture();
        let mr_tex = pbr.metallic_roughness_texture().and_then(|i| tex_for(i.texture().source().index()));
        let occ_tex = occ_info.as_ref().and_then(|i| tex_for(i.texture().source().index()));
        let alpha_mode = match mat.alpha_mode() {
            gltf::material::AlphaMode::Opaque => MaterialAlphaMode::Opaque,
            gltf::material::AlphaMode::Mask => MaterialAlphaMode::Mask,
            gltf::material::AlphaMode::Blend => MaterialAlphaMode::Blend,
        };
        materials.push(LoadedMaterial {
            name: mat.name().unwrap_or("material").to_string(),
            base_color_factor: pbr.base_color_factor(),
            metallic_factor: pbr.metallic_factor(),
            roughness_factor: pbr.roughness_factor(),
            emissive_factor: mat.emissive_factor(),
            emissive_strength: mat.emissive_strength().unwrap_or(1.0),
            normal_scale: normal_info.as_ref().map(|n| n.scale()).unwrap_or(1.0),
            occlusion_strength: occ_info.as_ref().map(|o| o.strength()).unwrap_or(1.0),
            ior: mat.ior().unwrap_or(1.5),
            alpha_mode,
            alpha_cutoff: mat.alpha_cutoff().unwrap_or(0.5),
            double_sided: mat.double_sided(),
            unlit: mat.unlit(),
            base_color_tex: pbr.base_color_texture().and_then(|i| tex_for(i.texture().source().index())),
            normal_tex: normal_info.and_then(|i| tex_for(i.texture().source().index())),
            orm_tex: combine_orm_textures(mr_tex.as_ref(), occ_tex.as_ref()),
            emissive_tex: mat.emissive_texture().and_then(|i| tex_for(i.texture().source().index())),
            ..mtoon_material(&mat)
        });
    }

    let mut primitives = Vec::new();
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for (node, world) in nodes {
        extract_node_primitives(&node, world, &buffers, &mut primitives, &mut pose, &mut bmin, &mut bmax);
    }

    materials[0].scene_pose = Some(Arc::new(pose));
    let bounds = if bmin.is_finite() && bmax.is_finite() && bmin.x <= bmax.x {
        Box3Bounds { min: bmin.to_array(), max: bmax.to_array() }
    } else {
        LoadedGlbScene::default().bounds
    };

    Ok(LoadedGlbScene { primitives, materials, bounds })
}

pub fn load_glb_file(path: &Path) -> T2aResult<LoadedGlbScene> {
    load_glb_bytes(&std::fs::read(path)?)
}

fn posed_nodes(doc: &Document) -> (Vec<(Node<'_>, Mat4)>, ScenePose) {
    let joints: BTreeSet<_> = doc.skins().flat_map(|skin| skin.joints().map(|j| j.index())).collect();
    let (mut pose, mut nodes, mut worlds) = (ScenePose::default(), Vec::new(), BTreeMap::new());
    let roots: Vec<_> = if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
        scene.nodes().collect()
    } else {
        let children: BTreeSet<_> = doc.nodes().flat_map(|n| n.children().map(|c| c.index())).collect();
        doc.nodes().filter(|n| !children.contains(&n.index())).collect()
    };
    let mut stack: Vec<_> = roots.into_iter().map(|node| (node, Mat4::IDENTITY, None)).collect();
    stack.reverse();
    while let Some((node, parent, mut previous)) = stack.pop() {
        if worlds.contains_key(&node.index()) { continue; }
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let position = world.w_axis.truncate().to_array();
        worlds.insert(node.index(), world);
        if let Some(name) = node.name() { pose.insert(name, world); }
        let joint = joints.contains(&node.index());
        if joint || (joints.is_empty() && node.name().is_some() && node.mesh().is_none()) {
            pose.skin_joint_count += usize::from(joint);
            if let Some((start, upper)) = previous {
                pose.bone_edges.push((start, position));
                if let (Some(parent), Some(child)) = (upper, node.name()) {
                    pose.joint_hierarchy.push((String::from(parent), child.into()));
                }
            }
            previous = Some((position, node.name()));
        }
        let base = stack.len();
        stack.extend(node.children().map(|child| (child, world, previous)));
        stack[base..].reverse();
        nodes.push((node, world));
    }
    if let Some(aliases) = doc.extension_value("VRMC_vrm")
        .and_then(|ext| ext.pointer("/humanoid/humanBones")).and_then(|v| v.as_object())
    {
        for (bone, value) in aliases {
            if let Some(world) = value["node"].as_u64().and_then(|id| worlds.get(&(id as usize))) { pose.insert(bone, *world); }
        }
    }
    (nodes, pose)
}
