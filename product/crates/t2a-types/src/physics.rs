use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::Vec3;
use crate::SCHEMA_VERSION;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SpringChainKind { Hair, Cloth, Jiggle }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpringJointSpec {
    pub bone_name: String,
    pub stiffness: f32,
    pub drag: f32,
    pub gravity_power: f32,
    pub gravity_dir: Vec3,
    pub hit_radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpringBoneChain {
    pub name: String,
    pub kind: SpringChainKind,
    pub joints: Vec<SpringJointSpec>,
    pub collider_groups: Vec<String>,
    pub wind_scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ColliderShapeKind { Sphere, Capsule }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PhysicsCollider {
    pub name: String,
    pub bone_name: String,
    pub shape: ColliderShapeKind,
    pub offset: Vec3,
    pub tail: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NedoFabricPreset { Silk, Cotton, Denim, Leather, Pleated, Tailored }

impl NedoFabricPreset {
    pub const fn params(self) -> [f32; 4] {
        match self {
            Self::Silk => [0.32, 0.06, 0.82, 0.04],
            Self::Cotton => [0.55, 0.22, 0.88, 0.08],
            Self::Tailored => [0.68, 0.48, 0.95, 0.12],
            Self::Denim => [0.85, 0.62, 0.96, 0.14],
            Self::Leather => [0.95, 0.78, 0.98, 0.18],
            Self::Pleated => [0.60, 0.54, 0.92, 0.10],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NedoClothSpec {
    pub mesh_name: String,
    pub fabric: NedoFabricPreset,
    pub pins: Vec<u32>,
    pub seams: Vec<[u32; 2]>,
    pub pleat_edges: Vec<[u32; 2]>,
    pub layer_order: u8,
    pub clearance_m: f32,
    pub iterations: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JiggleZoneSpec {
    pub name: String,
    pub bone_name: String,
    pub stiffness: f32,
    pub damping: f32,
    pub squash_limit: f32,
    pub gravity_scale: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VrmMtoonProfile {
    pub material_name: String,
    pub shade_color: Vec3,
    pub shading_toony: f32,
    pub shading_shift: f32,
    pub outline_width: f32,
    pub outline_color: Vec3,
    pub rim_color: Vec3,
    pub rim_power: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WardrobeSlotEntry {
    pub slot: String,
    pub mesh_name: String,
    pub material_name: String,
    pub layer_order: u8,
    pub removable: bool,
    pub attached_bone: String,
    pub hide_body_regions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WardrobeZoneManifest {
    pub zones: Vec<WardrobeSlotEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LightingMoodSpec {
    pub name: String,
    pub key_dir: Vec3,
    pub key_color: Vec3,
    pub key_intensity: f32,
    pub fill_color: Vec3,
    pub fill_intensity: f32,
    pub rim_color: Vec3,
    pub rim_intensity: f32,
    pub ambient_color: Vec3,
    pub exposure: f32,
}

impl LightingMoodSpec {
    pub fn studio() -> Self {
        Self {
            name: "studio".into(),
            key_dir: [0.45, 0.72, 0.53],
            key_color: [1.0, 0.97, 0.93],
            key_intensity: 2.4,
            fill_color: [0.76, 0.86, 1.0],
            fill_intensity: 0.9,
            rim_color: [0.95, 0.92, 1.0],
            rim_intensity: 1.4,
            ambient_color: [0.32, 0.34, 0.40],
            exposure: 1.0,
        }
    }

    pub fn sunset() -> Self {
        Self {
            name: "sunset".into(),
            key_dir: [0.78, 0.32, 0.54],
            key_color: [1.0, 0.62, 0.36],
            key_intensity: 2.8,
            fill_color: [0.45, 0.52, 0.85],
            fill_intensity: 0.75,
            rim_color: [1.0, 0.74, 0.46],
            rim_intensity: 1.8,
            ambient_color: [0.24, 0.20, 0.32],
            exposure: 1.05,
        }
    }

    pub fn neon_rim() -> Self {
        Self {
            name: "neon_rim".into(),
            key_dir: [0.35, 0.68, 0.64],
            key_color: [0.85, 0.92, 1.0],
            key_intensity: 1.7,
            fill_color: [0.25, 0.75, 1.0],
            fill_intensity: 1.1,
            rim_color: [1.0, 0.22, 0.62],
            rim_intensity: 2.6,
            ambient_color: [0.14, 0.16, 0.26],
            exposure: 1.1,
        }
    }
}

impl Default for LightingMoodSpec {
    fn default() -> Self { Self::studio() }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TurnaroundSpec {
    pub frame_count: u32,
    pub elevation_deg: f32,
    pub distance_scale: f32,
    pub fov_deg: f32,
    pub orbit_axis: Vec3,
    pub include_closeup_angles: bool,
}

impl Default for TurnaroundSpec {
    fn default() -> Self {
        Self {
            frame_count: 14,
            elevation_deg: 10.0,
            distance_scale: 2.35,
            fov_deg: 35.0,
            orbit_axis: [0.0, 1.0, 0.0],
            include_closeup_angles: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TinyNedoCollider {
    pub name: String,
    pub shape: ColliderShapeKind,
    pub point_a: Vec3,
    pub point_b: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TinyNedoBendPair {
    pub edge_a: u32,
    pub edge_b: u32,
    pub wing_a: u32,
    pub wing_b: u32,
    pub rest_angle: f32,
    pub rest_distance: f32,
    pub is_pleat: bool,
}

pub struct NedoConnectivity(Vec<u32>);
impl NedoConnectivity {
    pub fn new(vertices: usize) -> Self { Self((0..vertices as u32).collect()) }
    fn root(&mut self, mut v: usize) -> u32 {
        while self.0[v] as usize != v {
            self.0[v] = self.0[self.0[v] as usize];
            v = self.0[v] as usize;
        }
        v as u32
    }
    pub fn connect(&mut self, [a,b]: [u32;2]) {
        if a.max(b) as usize >= self.0.len() { return; }
        let (u,v) = (self.root(a as usize),self.root(b as usize));
        self.0[u.max(v) as usize] = u.min(v);
    }
    pub fn groups(mut self) -> (Vec<u32>, Vec<Vec<u32>>) {
        let (mut ids,mut groups) = (vec![u32::MAX;self.0.len()],Vec::new());
        for i in 0..ids.len() {
            let root = self.root(i) as usize;
            if root == i { ids[i] = groups.len() as u32; groups.push(Vec::new()); }
            ids[i] = ids[root];
            groups[ids[i] as usize].push(i as u32);
        }
        (ids,groups)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TinyNedoWebGpuPayload {
    pub version: String,
    pub mesh_name: String,
    #[serde(default)]
    pub garment_meshes: Vec<String>,
    #[serde(default)]
    pub rest_particles: Vec<Vec3>,
    pub particle_count: u32,
    pub vertex_to_particle: Vec<u32>,
    pub particles: Vec<Vec3>,
    pub welded_seams: Vec<[u32; 2]>,
    pub stretch_edges: Vec<[u32; 2]>,
    pub rest_edge_lengths: Vec<f32>,
    pub bend_pairs: Vec<TinyNedoBendPair>,
    pub pins: Vec<u32>,
    pub fabric_params: [f32; 4],
    pub clearance_m: f32,
    pub iterations: u32,
    pub colliders: Vec<TinyNedoCollider>,
}

impl TinyNedoWebGpuPayload {
    pub fn to_json(&self) -> Result<String, serde_json::Error> { serde_json::to_string(self) }
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> { serde_json::to_string_pretty(self) }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CharacterPhysicsIr {
    pub schema_version: String,
    pub wind: Vec3,
    pub springs: Vec<SpringBoneChain>,
    pub colliders: Vec<PhysicsCollider>,
    pub collider_groups: BTreeMap<String, Vec<String>>,
    pub cloth_specs: Vec<NedoClothSpec>,
    pub jiggle_zones: Vec<JiggleZoneSpec>,
    pub mtoon_profiles: Vec<VrmMtoonProfile>,
    pub wardrobe: WardrobeZoneManifest,
    pub lighting_mood: LightingMoodSpec,
    pub turnaround: TurnaroundSpec,
}

fn joint(bone: &str, stiffness: f32, drag: f32, gravity_power: f32, hit_radius: f32) -> SpringJointSpec {
    SpringJointSpec { bone_name: bone.into(), stiffness, drag, gravity_power, gravity_dir: [0.0, -1.0, 0.0], hit_radius }
}

fn chain(name: &str, kind: SpringChainKind, joints: Vec<SpringJointSpec>, groups: &[&str], wind_scale: f32) -> SpringBoneChain {
    SpringBoneChain { name: name.into(), kind, joints, collider_groups: groups.iter().map(|g| (*g).into()).collect(), wind_scale }
}

fn collider(name: &str, bone: &str, shape: ColliderShapeKind, offset: Vec3, tail: Vec3, radius: f32) -> PhysicsCollider {
    PhysicsCollider { name: name.into(), bone_name: bone.into(), shape, offset, tail, radius }
}

fn mtoon(mat: &str, shade: Vec3, shading: [f32; 2], outline: (f32, Vec3), rim: (Vec3, f32)) -> VrmMtoonProfile {
    VrmMtoonProfile { material_name: mat.into(), shade_color: shade, shading_toony: shading[0], shading_shift: shading[1], outline_width: outline.0, outline_color: outline.1, rim_color: rim.0, rim_power: rim.1 }
}

fn slot(s: &str, mesh: &str, mat: &str, layer: u8, removable: bool, bone: &str, hide: &[&str]) -> WardrobeSlotEntry {
    WardrobeSlotEntry { slot: s.into(), mesh_name: mesh.into(), material_name: mat.into(), layer_order: layer, removable, attached_bone: bone.into(), hide_body_regions: hide.iter().map(|r| (*r).into()).collect() }
}

impl CharacterPhysicsIr {
    pub fn default_anime_humanoid() -> Self {
        Self {
            schema_version: SCHEMA_VERSION.into(),
            wind: [0.25, 0.0, -0.15],
            springs: vec![
                chain("HairBack", SpringChainKind::Hair, vec![joint("HairBack_0", 0.52, 0.26, 0.25, 0.028), joint("HairBack_1", 0.42, 0.28, 0.35, 0.026)], &["head"], 1.0),
                chain("HairLeft", SpringChainKind::Hair, vec![joint("HairLeft_0", 0.56, 0.24, 0.22, 0.022), joint("HairLeft_1", 0.46, 0.26, 0.30, 0.020)], &["head"], 0.9),
                chain("SkirtBack", SpringChainKind::Cloth, vec![joint("SkirtBack_0", 0.62, 0.32, 0.45, 0.035), joint("SkirtBack_1", 0.48, 0.36, 0.55, 0.032)], &["lower_body"], 1.15),
                chain("ChestJiggle", SpringChainKind::Jiggle, vec![joint("ChestJiggle_L", 1.35, 0.45, 0.08, 0.040), joint("ChestJiggle_R", 1.35, 0.45, 0.08, 0.040)], &["torso"], 0.1),
            ],
            colliders: vec![
                collider("Col_Head", "head", ColliderShapeKind::Sphere, [0.0, 0.08, 0.0], [0.0; 3], 0.105),
                collider("Col_Chest", "chest", ColliderShapeKind::Capsule, [0.0, 0.02, 0.0], [0.0, 0.20, 0.0], 0.115),
                collider("Col_Hips", "hips", ColliderShapeKind::Capsule, [0.0, -0.02, 0.0], [0.0, 0.12, 0.0], 0.125),
                collider("Col_LeftThigh", "leftUpperLeg", ColliderShapeKind::Capsule, [0.0; 3], [0.0, -0.34, 0.0], 0.078),
                collider("Col_RightThigh", "rightUpperLeg", ColliderShapeKind::Capsule, [0.0; 3], [0.0, -0.34, 0.0], 0.078),
            ],
            collider_groups: BTreeMap::from([
                ("head".into(), vec!["Col_Head".into(), "Col_Chest".into()]),
                ("lower_body".into(), vec!["Col_Hips".into(), "Col_LeftThigh".into(), "Col_RightThigh".into()]),
                ("torso".into(), vec!["Col_Chest".into(), "Col_Hips".into()]),
            ]),
            cloth_specs: vec![NedoClothSpec {
                mesh_name: "Skirt_Pleated".into(), fabric: NedoFabricPreset::Pleated,
                pins: Vec::new(), seams: Vec::new(), pleat_edges: Vec::new(), layer_order: 2, clearance_m: 0.004, iterations: 8,
            }],
            jiggle_zones: vec![
                JiggleZoneSpec { name: "chest_left".into(), bone_name: "ChestJiggle_L".into(), stiffness: 1.35, damping: 0.45, squash_limit: 0.14, gravity_scale: 0.15 },
                JiggleZoneSpec { name: "chest_right".into(), bone_name: "ChestJiggle_R".into(), stiffness: 1.35, damping: 0.45, squash_limit: 0.14, gravity_scale: 0.15 },
            ],
            mtoon_profiles: vec![
                mtoon("Skin", [0.88, 0.70, 0.68], [0.88, -0.06], (0.0011, [0.16, 0.08, 0.14]), ([1.0, 0.88, 0.84], 4.5)),
                mtoon("Hair", [0.45, 0.12, 0.17], [0.90, -0.08], (0.0012, [0.16, 0.08, 0.14]), ([1.0, 0.62, 0.58], 3.8)),
                mtoon("Outfit", [0.16, 0.22, 0.38], [0.86, -0.10], (0.0014, [0.12, 0.09, 0.16]), ([0.76, 0.84, 1.0], 5.0)),
            ],
            wardrobe: WardrobeZoneManifest {
                zones: vec![
                    slot("body", "Body_Base", "Skin", 0, false, "hips", &[]),
                    slot("hair_style", "Hair_Main", "Hair", 1, true, "head", &[]),
                    slot("headwear", "Headwear_Beret", "Outfit", 2, true, "head", &[]),
                    slot("top", "Top_Crop", "Outfit", 1, true, "chest", &["torso_upper"]),
                    slot("outerwear", "Coat_Jacket", "Outfit", 3, true, "chest", &["upper_arms"]),
                    slot("bottom", "Skirt_Pleated", "Outfit", 2, true, "hips", &["pelvis"]),
                    slot("footwear", "Shoes_Sneakers", "Outfit", 1, true, "leftFoot", &["feet"]),
                    slot("accessory", "Acc_ThighPouch", "Outfit", 3, true, "rightUpperLeg", &[]),
                ],
            },
            lighting_mood: LightingMoodSpec::studio(),
            turnaround: TurnaroundSpec::default(),
        }
    }
}
