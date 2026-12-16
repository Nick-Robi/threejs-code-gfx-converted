use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, LazyLock};

use glam::{Mat3, Mat4, Vec3};
use gltf::{Document, Node};

use crate::{LoadedGlbScene, LoadedMaterial};

#[derive(Debug, Clone, Default)]
pub struct ScenePose {
    pub bone_world_positions: BTreeMap<String, [f32; 3]>,
    pub bone_edges: Vec<([f32; 3], [f32; 3])>,
    pub skin_joint_count: usize,
    pub bone_world_bases: BTreeMap<String, Mat3>,
}

impl ScenePose {
    pub(crate) fn transform(&self, name: &str) -> Option<Mat4> {
        let origin = Vec3::from(*self.bone_world_positions.get(name)?);
        let basis = self.bone_world_bases.get(name).copied().unwrap_or(Mat3::IDENTITY);
        Some(Mat4::from_mat3_translation(basis, origin))
    }

    fn insert(&mut self, name: &str, world: Mat4) {
        self.bone_world_positions.insert(name.to_owned(), world.w_axis.truncate().to_array());
        self.bone_world_bases.insert(name.to_owned(), Mat3::from_mat4(world));
    }
}

// WHY(compat): `t2a-studio` constructs three-field scene literals. GLB slot zero is the loader-owned fallback material.
impl Deref for LoadedGlbScene {
    type Target = ScenePose;

    fn deref(&self) -> &ScenePose {
        static EMPTY: LazyLock<ScenePose> = LazyLock::new(ScenePose::default);
        self.materials.first().and_then(|m| m.scene_pose.as_deref()).unwrap_or(&EMPTY)
    }
}

impl DerefMut for LoadedGlbScene {
    fn deref_mut(&mut self) -> &mut ScenePose {
        if self.materials.is_empty() {
            self.materials.push(LoadedMaterial::default());
        }
        Arc::make_mut(self.materials[0].scene_pose.get_or_insert_with(Arc::default))
    }
}

pub(crate) fn posed_nodes(doc: &Document) -> (Vec<(Node<'_>, Mat4)>, ScenePose) {
    let joints: BTreeSet<_> = doc.skins().flat_map(|skin| skin.joints().map(|j| j.index())).collect();
    let mut pose = ScenePose::default();
    let mut nodes = Vec::new();
    let mut worlds = BTreeMap::new();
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
        if let Some(name) = node.name() {
            pose.insert(name, world);
        }
        let joint = joints.contains(&node.index());
        if joint || (joints.is_empty() && node.name().is_some() && node.mesh().is_none()) {
            pose.skin_joint_count += usize::from(joint);
            if let Some(start) = previous {
                pose.bone_edges.push((start, position));
            }
            previous = Some(position);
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
            if let Some(world) = value["node"].as_u64().and_then(|id| worlds.get(&(id as usize))) {
                pose.insert(bone, *world);
            }
        }
    }
    (nodes, pose)
}
