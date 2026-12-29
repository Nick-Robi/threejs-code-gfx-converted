use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, LazyLock};

use glam::{Mat3, Mat4, Vec3};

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
pub struct PrimitiveSkin {
    pub joint_names: Vec<String>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, Default)]
pub struct ScenePose {
    pub joint_hierarchy: Vec<(String, String)>,
    pub primitive_skins: BTreeMap<usize, PrimitiveSkin>,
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
            TPose => 0.0, APose => 0.80, Idle => 1.0 + 0.025 * wave, Stride => 1.02, ShakeTest => 0.90 + 0.10 * shake,
        };
        Self {
            h, shake, stride, dip, arm_angle, clavicle_angle: (arm_angle * 0.15).min(0.14),
            leg_swing: 0.32 * stride, sway: (t - p.hair_drag).sin() * 0.018 - shake * 0.05,
            softness: (1.0 - p.hair_stiffness).clamp(0.0, 1.0) * (1.0 - 0.65 * p.hair_drag),
            bounce: (t * 2.0 - 0.6).sin() * 0.009 - shake * 0.021, cloth: p.cloth, jiggle: p.jiggle.clamp(0.0, 1.0),
            wind: p.wind, shoulder_x: p.shoulder_x_norm * h, shoulder_y: p.chin_y_norm * (1365.0 / 1423.0) * h,
            is_rest: p.pose == TPose && t == 0.0,
        }
    }

    fn torso_shift(&self) -> Vec3 { Vec3::new(self.shake * 0.033, self.dip, 0.) * self.h }

    fn shoulder_glide(&self, side: f32) -> Vec3 {
        Vec3::X * (side * self.h * 0.013 * smooth(self.arm_angle / 0.8))
    }

    fn arm_rot(&self, side: f32) -> Mat3 { Mat3::from_rotation_x(side * self.stride * 0.46) * Mat3::from_rotation_z(-side * self.arm_angle) }

    fn leg_rot(&self, side: f32) -> Mat3 { Mat3::from_rotation_x(-side * self.leg_swing) }

    fn hair_disp(&self, y: f32) -> Vec3 {
        let w = smooth((1.0 - y / self.h) * 6.0) * self.softness * self.h * 0.25;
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

    pub(crate) fn insert(&mut self, name: &str, world: Mat4) {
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
            sh + eval.shoulder_glide(side) * 2.75 + Mat3::from_rotation_z(-side * eval.clavicle_angle) * (rest_arm - sh)
        }) + eval.torso_shift();
        let rest_leg = self.bone_pos(leg_names).unwrap_or(Vec3::new(side * 0.054 * eval.h, 0.56 * eval.h, 0.0));
        let hip = Vec3::Y * (eval.h * 0.018);
        let posed_leg = rest_leg + eval.torso_shift() + (eval.leg_rot(side) * hip - hip);
        (rest_arm, posed_arm, rest_leg, posed_leg)
    }

    fn cloth_transform(&self, name: &str, p: Vec3, eval: &MotionEval) -> (Vec3, Mat3) {
        let (chain, _) = name.rsplit_once('_').unwrap_or((name, ""));
        let root = self.bone_pos(&[&format!("{chain}_0")]).unwrap_or(p);
        let (pitch, roll) = match chain {
            "Skirt_F" => (-0.14, 0.), "Skirt_B" => (0.14, 0.),
            "Skirt_L" => (0., 0.08), "Skirt_R" => (0., -0.08),
            _ => (0.08, 0.),
        };
        let flare = eval.stride * eval.stride;
        let wind = (eval.sway + 0.008 * eval.wind[0]).clamp(-0.05, 0.05) * eval.cloth;
        let flutter = (eval.bounce + 0.012 * eval.wind[2]).clamp(-0.03, 0.03) * eval.cloth;
        let rot = Mat3::from_rotation_x(pitch * flare - flutter) * Mat3::from_rotation_z(roll * flare + wind);
        (root + eval.torso_shift() + rot * (p - root), rot)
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
            bone_edges: Vec::with_capacity(self.bone_edges.len()), skin_joint_count: self.skin_joint_count, ..Self::default()
        };
        let mut deltas = BTreeMap::new();
        for (name, &pos_arr) in &self.bone_world_positions {
            let p = Vec3::from(pos_arr);
            let (new_p, delta_r) = match classify_bone(name) {
                BoneGroup::Shoulder(s) => (p + eval.torso_shift() + eval.shoulder_glide(s), Mat3::from_rotation_z(-s * eval.clavicle_angle)),
                BoneGroup::Arm(s) => {
                    let (rp, pp, rot) = if s > 0.0 { (l_arm_r, l_arm_p, l_arm_rot) } else { (r_arm_r, r_arm_p, r_arm_rot) };
                    (pp + rot * (p - rp), rot)
                }
                BoneGroup::Leg(s) => {
                    let (rp, pp, rot) = if s > 0.0 { (l_leg_r, l_leg_p, l_leg_rot) } else { (r_leg_r, r_leg_p, r_leg_rot) };
                    (pp + rot * (p - rp), rot)
                }
                BoneGroup::Hair => (p + eval.torso_shift() + eval.hair_disp(p.y), Mat3::IDENTITY),
                BoneGroup::Cloth => self.cloth_transform(name, p, eval),
                BoneGroup::Bust => (p + eval.torso_shift() + eval.bust_disp(p.y), Mat3::IDENTITY),
                BoneGroup::Glute => {
                    let w = 0.5 * eval.jiggle * eval.h;
                    (p + eval.torso_shift() + Vec3::new(0.0, w * eval.bounce * 0.5, -w * eval.bounce * 0.25), Mat3::IDENTITY)
                }
                BoneGroup::Torso => (p + eval.torso_shift(), Mat3::IDENTITY),
            };
            deltas.insert(name.as_str(), Mat4::from_mat3_translation(delta_r, new_p - delta_r * p));
        }
        // WHY(invariant): `joint_hierarchy` follows the rest rig in parent-first order. Passive joints inherit the entire parent delta.
        for (parent, child) in &self.joint_hierarchy {
            let inherit = match classify_bone(child) {
                BoneGroup::Torso => true,
                BoneGroup::Arm(_) => !child.ends_with("UpperArm"),
                BoneGroup::Leg(_) => !child.ends_with("UpperLeg"),
                BoneGroup::Cloth => matches!(classify_bone(parent), BoneGroup::Cloth),
                _ => false,
            };
            if inherit {
                if let Some(&delta) = deltas.get(parent.as_str()) { deltas.insert(child, delta); }
            }
        }
        let mut endpoints = BTreeMap::new();
        for (name, &position) in &self.bone_world_positions {
            let world = deltas[name.as_str()] * self.transform(name).unwrap();
            out.insert(name, world);
            endpoints.insert(position.map(f32::to_bits), world.w_axis.truncate().to_array());
        }
        if self.joint_hierarchy.len() == self.bone_edges.len() {
            for (a,b) in &self.joint_hierarchy {
                out.bone_edges.push((out.bone_world_positions[a], out.bone_world_positions[b]));
            }
            return out;
        }
        let remap = |pt: [f32; 3]| {
            endpoints.get(&pt.map(f32::to_bits)).copied().unwrap_or_else(|| (Vec3::from(pt) + eval.torso_shift()).to_array())
        };
        for &(a, b) in &self.bone_edges { out.bone_edges.push((remap(a), remap(b))); }
        out
    }

    fn joint_delta(&self, posed: &Self, name: &str) -> Mat4 {
        match (self.transform(name), posed.transform(name)) {
            (Some(rest), Some(active)) if rest.determinant().abs() > 1e-10 => active * rest.inverse(),
            _ => Mat4::IDENTITY,
        }
    }

    pub fn deform_scene(&self, scene: &LoadedGlbScene, params: PoseMotionParams) -> (ScenePose, Vec<Vec<MeshVertex>>) {
        let eval = MotionEval::new(params);
        let posed = self.animated_pose(&eval);
        if eval.is_rest { return (posed, scene.primitives.iter().map(|p| p.vertices.clone()).collect()); }
        let left = self.limb_pivots(&eval, 1.);
        let right = self.limb_pivots(&eval, -1.);
        let h = eval.h;
        let deltas: BTreeMap<_, _> = self.bone_world_positions.keys().map(|k| (k, self.joint_delta(&posed, k))).collect();
        let primitives = scene.primitives.iter().enumerate().map(|(i, prim)| {
            let mut vertices = prim.vertices.clone();
            if let Some(skin) = self.primitive_skins.get(&i) {
                let palette: Vec<_> = skin.joint_names.iter().map(|n| deltas.get(n).copied().unwrap_or(Mat4::IDENTITY)).collect();
                for ((v, joints), weights) in vertices.iter_mut().zip(&skin.joints).zip(&skin.weights) {
                    let mut blend = Mat4::ZERO;
                    let mut sum = 0.;
                    for (&j, &w) in joints.iter().zip(weights) {
                        if w <= 0. || !w.is_finite() { continue; }
                        blend += palette.get(j as usize).copied().unwrap_or(Mat4::IDENTITY) * w;
                        sum += w;
                    }
                    if sum <= 0. || !sum.is_finite() { continue; }
                    let delta = blend * sum.recip();
                    let rotation = Mat3::from_mat4(delta);
                    let t = glam::Vec4::from(v.tangent);
                    v.position = delta.transform_point3(v.position.into()).to_array();
                    v.normal = (rotation * Vec3::from(v.normal)).normalize_or_zero().to_array();
                    v.tangent = (rotation * t.truncate()).normalize_or_zero().extend(t.w).to_array();
                }
                return vertices;
            }
            if !self.primitive_skins.is_empty() { return vertices; }
            let name = scene.materials.get(prim.material_index).map_or("", |mat| mat.name.as_str());
            let hair = name.contains("Hair") || name.contains("hair");
            let skirt = name.contains("Skirt") || name.contains("skirt") || name.contains("Pleat");
            let arm_ok = !hair && !name.contains("Accessory") && !name.contains("Headwear") && !name.starts_with("Face/");
            for v in &mut vertices {
                let (p, n) = (Vec3::from(v.position), Vec3::from(v.normal));
                let (side, (arm_r, arm_p, leg_r, leg_p)) = if p.x >= 0. { (1., left) } else { (-1., right) };
                let (arm_rot, leg_rot) = (eval.arm_rot(side), eval.leg_rot(side));
                let base = p + eval.torso_shift();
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
