use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::TAU;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, LazyLock};

use glam::{Mat3, Mat4, Vec3};
use gltf::{Document, Node};

use crate::{LoadedGlbScene, LoadedMaterial, MeshVertex};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PreviewPose {
    TPose,
    #[default]
    APose,
    Idle,
    Stride,
    ShakeTest,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseMotionParams {
    pub pose: PreviewPose,
    pub phase: f32,
    pub hair_stiffness: f32,
    pub hair_drag: f32,
    pub jiggle: f32,
    pub cloth: f32,
    pub wind: [f32; 3],
    pub height: f32,
    pub shoulder_x_norm: f32,
    pub chin_y_norm: f32,
}

impl Default for PoseMotionParams {
    fn default() -> Self {
        Self {
            pose: PreviewPose::APose, phase: 0.0, hair_stiffness: 0.46, hair_drag: 0.24,
            jiggle: 0.16, cloth: 0.5, wind: [0.0; 3], height: 1.68,
            shoulder_x_norm: 0.0964, chin_y_norm: 0.8473,
        }
    }
}

impl PoseMotionParams {
    pub fn for_preview(pose: PreviewPose, phase: f32, height: f32) -> Self {
        Self { pose, phase, height: height.max(0.01), ..Self::default() }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScenePose {
    pub bone_world_positions: BTreeMap<String, [f32; 3]>,
    pub bone_edges: Vec<([f32; 3], [f32; 3])>,
    pub skin_joint_count: usize,
    pub bone_world_bases: BTreeMap<String, Mat3>,
}

#[derive(Clone, Copy)]
enum BoneGroup { Torso, Shoulder(f32), Arm(f32), Leg(f32), Hair, Cloth, Bust, Glute }

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn classify_bone(name: &str) -> BoneGroup {
    if name.eq_ignore_ascii_case("LeftShoulder") { return BoneGroup::Shoulder(1.0); }
    if name.eq_ignore_ascii_case("RightShoulder") { return BoneGroup::Shoulder(-1.0); }
    if name.starts_with("ThighSoft_L") { return BoneGroup::Leg(1.0); }
    if name.starts_with("ThighSoft_R") { return BoneGroup::Leg(-1.0); }
    if let Some((side, rest)) = name.strip_prefix("Left").or_else(|| name.strip_prefix("left")).map(|r| (1.0_f32, r))
        .or_else(|| name.strip_prefix("Right").or_else(|| name.strip_prefix("right")).map(|r| (-1.0_f32, r)))
    {
        if matches!(rest, "UpperArm" | "LowerArm" | "Hand")
            || ["Thumb", "Index", "Middle", "Ring", "Little"].iter().any(|f| rest.starts_with(f))
        { return BoneGroup::Arm(side); }
        if matches!(rest, "UpperLeg" | "LowerLeg" | "Foot" | "Toes") { return BoneGroup::Leg(side); }
    }
    if name.starts_with("Hair_") || name.starts_with("HairBack") || name.starts_with("HairLeft") || name.starts_with("HairRight") {
        BoneGroup::Hair
    } else if name.starts_with("Skirt_") || name.starts_with("SkirtBack") || name.starts_with("CoatTail_") {
        BoneGroup::Cloth
    } else if name.starts_with("Bust_") || name.starts_with("ChestJiggle_") {
        BoneGroup::Bust
    } else if name.starts_with("Glute_") {
        BoneGroup::Glute
    } else {
        BoneGroup::Torso
    }
}

#[derive(Clone, Copy)]
struct MotionEval {
    h: f32, shake: f32, stride: f32, dip: f32, arm_angle: f32, clavicle_angle: f32, leg_swing: f32,
    sway: f32, softness: f32, bounce: f32, cloth: f32, jiggle: f32, wind: [f32; 3],
    shoulder_x: f32, shoulder_y: f32, is_rest: bool,
}

impl MotionEval {
    fn new(p: PoseMotionParams) -> Self {
        use PreviewPose::*;
        let h = p.height.max(0.01);
        let t = if p.phase.is_finite() { p.phase % TAU } else { 0.0 };
        let wave = t.sin();
        let shake = if p.pose == ShakeTest { (t * 3.0).sin() } else { 0.0 };
        let stride = if p.pose == Stride { wave } else { 0.0 };
        let dip = match p.pose {
            Idle => 0.005 * wave, Stride => 0.012 * stride.abs(), ShakeTest => 0.02 * shake, _ => 0.0,
        };
        let arm_angle = match p.pose {
            TPose => 0.0, APose => 0.80, Idle => 1.33 + 0.035 * wave, Stride => 1.31, ShakeTest => 0.94 + 0.13 * shake,
        };
        Self {
            h, shake, stride, dip, arm_angle, clavicle_angle: (arm_angle * 0.15).min(0.14),
            leg_swing: 0.43 * stride, sway: (t - p.hair_drag).sin() * 0.018 - shake * 0.05,
            softness: (1.0 - p.hair_stiffness).clamp(0.0, 1.0) * (1.0 - 0.65 * p.hair_drag),
            bounce: (t * 2.0 - 0.6).sin() * 0.009 - shake * 0.021, cloth: p.cloth, jiggle: p.jiggle.clamp(0.0, 1.0),
            wind: p.wind, shoulder_x: p.shoulder_x_norm * h, shoulder_y: p.chin_y_norm * (1365.0 / 1423.0) * h,
            is_rest: p.pose == TPose && t == 0.0,
        }
    }

    fn torso_shift(&self, y: f32) -> Vec3 {
        let w = smooth((y / self.h - 0.2) * 2.0) * self.h;
        Vec3::new(self.shake * 0.033 * w, self.dip * w, 0.0)
    }

    fn arm_rot(&self, side: f32) -> Mat3 { Mat3::from_rotation_x(side * self.leg_swing) * Mat3::from_rotation_z(-side * self.arm_angle) }

    fn leg_rot(&self, side: f32) -> Mat3 { Mat3::from_rotation_x(-side * self.leg_swing) }

    fn hair_disp(&self, y: f32) -> Vec3 {
        let w = smooth((1.0 - y / self.h) * 6.0) * self.softness * self.h;
        Vec3::new((self.sway + 0.009 * self.wind[0]) * w, 0.0, (self.sway * 0.6 + 0.009 * self.wind[2]) * w)
    }

    fn cloth_disp(&self, x: f32, y: f32) -> Vec3 {
        let w = smooth((0.61 - y / self.h) * 6.0) * self.cloth * self.h;
        Vec3::new((self.sway + 0.008 * self.wind[0]) * w, 0.0, (self.bounce + 0.012 * self.wind[2] + self.stride * (x / self.h) * 0.48) * w)
    }

    fn bust_disp(&self, y: f32) -> Vec3 {
        let w = smooth(1.0 - (y / self.h - 0.748).abs() * 14.0) * self.jiggle * self.h;
        Vec3::new(0.0, w * self.bounce, w * self.bounce * 0.4)
    }
}

impl ScenePose {
    pub fn transform(&self, name: &str) -> Option<Mat4> {
        let origin = Vec3::from(*self.bone_world_positions.get(name)?);
        let basis = self.bone_world_bases.get(name).copied().unwrap_or(Mat3::IDENTITY);
        Some(Mat4::from_mat3_translation(basis, origin))
    }

    fn insert(&mut self, name: &str, world: Mat4) {
        self.bone_world_positions.insert(name.to_owned(), world.w_axis.truncate().to_array());
        self.bone_world_bases.insert(name.to_owned(), Mat3::from_mat4(world));
    }

    fn bone_pos(&self, names: &[&str]) -> Option<Vec3> {
        names.iter().find_map(|n| self.bone_world_positions.get(*n).copied().map(Vec3::from))
    }

    fn inferred_height(&self) -> f32 {
        let max_y = self.bone_world_positions.values().map(|p| p[1]).fold(0.0_f32, f32::max);
        let head = self.bone_pos(&["Head", "head"]).map(|p| p.y + 0.22).unwrap_or(0.0);
        max_y.max(head).max(1.68)
    }

    pub fn posed_for_preview(&self, pose: PreviewPose, phase: f32) -> ScenePose {
        self.evaluate_animated_pose(PoseMotionParams::for_preview(pose, phase, self.inferred_height()))
    }

    fn limb_pivots(&self, eval: &MotionEval, side: f32) -> (Vec3, Vec3, Vec3, Vec3) {
        let (arm_names, sh_names, leg_names): (&[&str], &[&str], &[&str]) = if side > 0.0 {
            (&["LeftUpperArm", "leftUpperArm"], &["LeftShoulder", "leftShoulder"], &["LeftUpperLeg", "leftUpperLeg"])
        } else {
            (&["RightUpperArm", "rightUpperArm"], &["RightShoulder", "rightShoulder"], &["RightUpperLeg", "rightUpperLeg"])
        };
        let rest_arm = self.bone_pos(arm_names).unwrap_or(Vec3::new(side * eval.shoulder_x, eval.shoulder_y, 0.0));
        let posed_arm = self.bone_pos(sh_names).map_or(rest_arm, |sh| {
            sh + Mat3::from_rotation_z(-side * eval.clavicle_angle) * (rest_arm - sh)
        }) + eval.torso_shift(rest_arm.y);
        let rest_leg = self.bone_pos(leg_names).unwrap_or(Vec3::new(side * 0.054 * eval.h, 0.56 * eval.h, 0.0));
        (rest_arm, posed_arm, rest_leg, rest_leg + eval.torso_shift(rest_leg.y))
    }

    pub fn evaluate_animated_pose(&self, params: PoseMotionParams) -> ScenePose {
        self.animated_pose(&MotionEval::new(params))
    }

    fn animated_pose(&self, eval: &MotionEval) -> ScenePose {
        if eval.is_rest || self.bone_world_positions.is_empty() { return self.clone(); }
        let (l_arm_r, l_arm_p, l_leg_r, l_leg_p) = self.limb_pivots(eval, 1.0);
        let (r_arm_r, r_arm_p, r_leg_r, r_leg_p) = self.limb_pivots(eval, -1.0);
        let (l_arm_rot, r_arm_rot, l_leg_rot, r_leg_rot) = (eval.arm_rot(1.0), eval.arm_rot(-1.0), eval.leg_rot(1.0), eval.leg_rot(-1.0));
        let mut out = ScenePose {
            bone_world_positions: BTreeMap::new(), bone_edges: Vec::with_capacity(self.bone_edges.len()),
            skin_joint_count: self.skin_joint_count, bone_world_bases: BTreeMap::new(),
        };
        let mut endpoints = BTreeMap::new();
        for (name, &pos_arr) in &self.bone_world_positions {
            let p = Vec3::from(pos_arr);
            let rest_basis = self.bone_world_bases.get(name).copied().unwrap_or(Mat3::IDENTITY);
            let (new_p, delta_r) = match classify_bone(name) {
                BoneGroup::Shoulder(s) => (p + eval.torso_shift(p.y), Mat3::from_rotation_z(-s * eval.clavicle_angle)),
                BoneGroup::Arm(s) => {
                    let (rp, pp, rot) = if s > 0.0 { (l_arm_r, l_arm_p, l_arm_rot) } else { (r_arm_r, r_arm_p, r_arm_rot) };
                    (pp + rot * (p - rp), rot)
                }
                BoneGroup::Leg(s) => {
                    let (rp, pp, rot) = if s > 0.0 { (l_leg_r, l_leg_p, l_leg_rot) } else { (r_leg_r, r_leg_p, r_leg_rot) };
                    (pp + rot * (p - rp), rot)
                }
                BoneGroup::Hair => (p + eval.torso_shift(p.y) + eval.hair_disp(p.y), Mat3::IDENTITY),
                BoneGroup::Cloth => (p + eval.torso_shift(p.y) + eval.cloth_disp(p.x, p.y), Mat3::IDENTITY),
                BoneGroup::Bust => (p + eval.torso_shift(p.y) + eval.bust_disp(p.y), Mat3::IDENTITY),
                BoneGroup::Glute => {
                    let w = 0.5 * eval.jiggle * eval.h;
                    (p + eval.torso_shift(p.y) + Vec3::new(0.0, w * eval.bounce * 0.5, -w * eval.bounce * 0.25), Mat3::IDENTITY)
                }
                BoneGroup::Torso => (p + eval.torso_shift(p.y), Mat3::IDENTITY),
            };
            out.bone_world_positions.insert(name.clone(), new_p.to_array());
            out.bone_world_bases.insert(name.clone(), delta_r * rest_basis);
            endpoints.insert(pos_arr.map(f32::to_bits), new_p.to_array());
        }
        let remap = |pt: [f32; 3]| {
            endpoints.get(&pt.map(f32::to_bits)).copied().unwrap_or_else(|| (Vec3::from(pt) + eval.torso_shift(pt[1])).to_array())
        };
        for &(a, b) in &self.bone_edges { out.bone_edges.push((remap(a), remap(b))); }
        out
    }

    fn skin_transform(&self, posed: &Self, names: &[&str], fallback: impl FnOnce() -> (Vec3, Vec3, Mat3)) -> (Vec3, Vec3, Mat3) {
        for name in names {
            if let (Some(rest), Some(active)) = (self.transform(name), posed.transform(name)) {
                let basis = Mat3::from_mat4(rest);
                if basis.determinant().abs() > 1e-10 {
                    return (rest.w_axis.truncate(), active.w_axis.truncate(), Mat3::from_mat4(active) * basis.inverse());
                }
            }
        }
        fallback()
    }

    pub fn deform_scene(&self, scene: &LoadedGlbScene, params: PoseMotionParams) -> (ScenePose, Vec<Vec<MeshVertex>>) {
        let eval = MotionEval::new(params);
        let posed = self.animated_pose(&eval);
        if eval.is_rest { return (posed, scene.primitives.iter().map(|p| p.vertices.clone()).collect()); }
        let arm = |side, names: &[&str]| self.skin_transform(&posed, names, || {
            let (rest, active, _, _) = self.limb_pivots(&eval, side);
            (rest, active, eval.arm_rot(side))
        });
        let leg = |side, names: &[&str]| self.skin_transform(&posed, names, || {
            let (_, _, rest, active) = self.limb_pivots(&eval, side);
            (rest, active, eval.leg_rot(side))
        });
        let left_arm = arm(1., &["LeftUpperArm", "leftUpperArm"]);
        let right_arm = arm(-1., &["RightUpperArm", "rightUpperArm"]);
        let left_leg = leg(1., &["LeftUpperLeg", "leftUpperLeg"]);
        let right_leg = leg(-1., &["RightUpperLeg", "rightUpperLeg"]);
        let h = eval.h;
        let primitives = scene.primitives.iter().map(|prim| {
            let name = scene.materials.get(prim.material_index).map_or("", |mat| mat.name.as_str());
            let hair = name.contains("Hair") || name.contains("hair");
            let skirt = name.contains("Skirt") || name.contains("skirt") || name.contains("Pleat");
            let arm_ok = !hair && !name.contains("Accessory") && !name.contains("Headwear") && !name.starts_with("Face/");
            let mut vertices = prim.vertices.clone();
            for v in &mut vertices {
                let (p, n, left) = (Vec3::from(v.position), Vec3::from(v.normal), v.position[0] >= 0.0);
                let (arm_r, arm_p, arm_rot) = if left { left_arm } else { right_arm };
                let (leg_r, leg_p, leg_rot) = if left { left_leg } else { right_leg };
                let base = p + eval.torso_shift(p.y);
                let arm_weight = smooth(1. + (p.x.abs() - arm_r.x.abs()) / (0.018 * h));
                let (out_p, rot, weight) = if arm_ok && arm_weight > 0. && (p.y - arm_r.y).abs() < 0.095 * h {
                    (arm_p + arm_rot * (p - arm_r), arm_rot, arm_weight)
                } else if hair { (base + eval.hair_disp(p.y), Mat3::IDENTITY, 1.) }
                else if skirt { (base + eval.cloth_disp(p.x, p.y), Mat3::IDENTITY, 1.) }
                else if p.y < leg_r.y + 0.025 * h && (eval.stride != 0. || eval.shake != 0.) {
                    let hip = smooth(1. + (p.y - leg_r.y) / (0.06 * h));
                    let midline = 1. - smooth(p.x.abs() / (0.035 * h));
                    let w = smooth(1. + (leg_r.y - p.y) / (0.025 * h)) * (1. - hip * midline);
                    (leg_p + leg_rot * (p - leg_r), leg_rot, w)
                } else if p.z > 0.0 && p.x.abs() < arm_r.x.abs() { (base + eval.bust_disp(p.y), Mat3::IDENTITY, 1.) }
                else { (base, Mat3::IDENTITY, 1.) };
                let point = base.lerp(out_p, weight);
                if point.is_finite() { v.position = point.to_array(); }
                if rot != Mat3::IDENTITY {
                    let rotate = |x: Vec3| x.lerp(rot * x, weight).normalize_or_zero();
                    let t = glam::Vec4::from(v.tangent);
                    v.normal = rotate(n).to_array();
                    v.tangent = rotate(t.truncate()).extend(t.w).to_array();
                }
            }
            vertices
        }).collect();
        (posed, primitives)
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
        if self.materials.is_empty() { self.materials.push(LoadedMaterial::default()); }
        Arc::make_mut(self.materials[0].scene_pose.get_or_insert_with(Arc::default))
    }
}

pub(crate) fn posed_nodes(doc: &Document) -> (Vec<(Node<'_>, Mat4)>, ScenePose) {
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
            if let Some(start) = previous { pose.bone_edges.push((start, position)); }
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
            if let Some(world) = value["node"].as_u64().and_then(|id| worlds.get(&(id as usize))) { pose.insert(bone, *world); }
        }
    }
    (nodes, pose)
}
