use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::clay::ClayMeshIr;
use crate::common::{
    Box3Bounds, ClayTopologyMode, ComputeTier, EngineTarget, MaterialSide, RendererMode,
    SsaaFactor, TextureResolution,
};
use crate::material::MaterialBakeIr;
use crate::skeleton::SkeletonIr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SourceInputKind {
    ThreeJs,
    ThreeTs,
    R3fTsx,
    R3fJsx,
    WebgpuTslJs,
    WebgpuTslTs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EntryCodeShape {
    VanillaSideEffect,
    R3fCanvas,
    R3fBare,
    Factory,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StudioFilterOverrides {
    #[serde(default)]
    pub force_include_node_ids: Vec<String>,
    #[serde(default)]
    pub force_exclude_node_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_invisible_nodes: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversionOptions {
    pub targets: Vec<EngineTarget>,
    pub clay_mode: ClayTopologyMode,
    pub resolution: TextureResolution,
    pub ssaa_factor: SsaaFactor,
    pub texels_per_unit: f32,
    pub crease_angle_deg: f32,
    pub bake_ao: bool,
    pub ao_ray_count: u32,
    pub freeze_time_sec: f64,
    pub freeze_frame_index: u32,
    pub seed: i64,
    pub roblox_stud_scale: f32,
    pub max_triangles_per_part: u32,
    pub include_headless_recipe: bool,
    pub run_parity_qa: bool,
    pub compute_tier: ComputeTier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quad_target_faces: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio_filter_overrides: Option<StudioFilterOverrides>,
    #[serde(default = "default_adaptive_material_resolution")]
    pub adaptive_material_resolution: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub surface_motion: bool,
    #[serde(default)]
    pub generate_lods: bool,
}

fn default_adaptive_material_resolution() -> bool {
    true
}

impl Default for ConversionOptions {
    fn default() -> Self {
        Self {
            targets: EngineTarget::ALL.to_vec(),
            clay_mode: ClayTopologyMode::HardSurface,
            resolution: TextureResolution::Res2048,
            ssaa_factor: SsaaFactor::X2,
            texels_per_unit: 512.0,
            crease_angle_deg: 40.0,
            bake_ao: true,
            ao_ray_count: 64,
            freeze_time_sec: 0.0,
            freeze_frame_index: 0,
            seed: 1337,
            roblox_stud_scale: 3.5714,
            max_triangles_per_part: 20_000,
            include_headless_recipe: true,
            run_parity_qa: true,
            compute_tier: ComputeTier::Local,
            quad_target_faces: None,
            studio_filter_overrides: None,
            adaptive_material_resolution: default_adaptive_material_resolution(),
            surface_motion: false,
            generate_lods: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HeadlessRecipe {
    pub schema_version: String,
    pub recipe_hash: String,
    pub source_hash: String,
    pub entry_file: String,
    pub source_kind: SourceInputKind,
    pub renderer_mode: RendererMode,
    pub freeze_time_sec: f64,
    pub freeze_frame_index: u32,
    pub seed: i64,
    pub options: ConversionOptions,
    pub cli_command: String,
    pub script_module_source: String,
    pub three_version: String,
    pub compiler_version: String,
    pub created_at_iso: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StudioNodeClass {
    Asset,
    StudioExcluded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StudioRuleKind {
    Deterministic,
    Heuristic,
    Override,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StudioNodeClassification {
    pub node_id: String,
    pub name: String,
    pub object_type: String,
    pub classification: StudioNodeClass,
    pub reason: String,
    pub rule_kind: StudioRuleKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StudioFilterSummary {
    pub total_nodes: u32,
    pub asset_node_count: u32,
    pub excluded_node_count: u32,
    pub decisions: Vec<StudioNodeClassification>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneNodeSnapshot {
    pub id: String,
    pub name: String,
    pub object_type: String,
    pub parent_id: Option<String>,
    pub visible: bool,
    #[serde(default)]
    pub is_light: bool,
    #[serde(default)]
    pub is_camera: bool,
    #[serde(default)]
    pub is_helper: bool,
    #[serde(default)]
    pub is_mesh: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_side: Option<MaterialSide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_bounds: Option<Box3Bounds>,
    #[serde(default)]
    pub triangle_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_data_studio_tag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssetIr {
    pub schema_version: String,
    pub asset_id: String,
    pub name: String,
    pub source_hash: String,
    pub recipe_hash: String,
    pub renderer_mode: RendererMode,
    pub source_kind: SourceInputKind,
    pub skeleton: SkeletonIr,
    pub clay_mesh: ClayMeshIr,
    pub material_bake: MaterialBakeIr,
    pub recipe: HeadlessRecipe,
    pub studio_filter_summary: StudioFilterSummary,
    pub created_at_iso: String,
}
