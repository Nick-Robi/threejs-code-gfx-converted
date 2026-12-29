use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clay::{DisplacementReadbackStats, InstanceExpansionStats};
use crate::common::{EngineTarget, Mat4, SsaaFactor, Vec3, Vec4};
use crate::material::{
    BakeChannelKind, BakedMaterialIr, KhrMaterialExtensionsIr, MaterialAlphaMode,
    MaterialRendererPath, ShaderCapabilityDiagnostic,
};
use crate::skeleton::{PivotNormalization, SkeletonIr};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MotionClip {
    pub name: String,
    pub times: Vec<f32>,
    pub looped: bool,
    pub parts: BTreeMap<String, PartMotion>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartMotion {
    pub surface_depth_write: bool,
    pub rest_colors: Vec<f32>,
    pub colors: Vec<Vec<f32>>,
    pub rest_position: [f32; 3],
    pub positions: Vec<Vec<f32>>,
    pub normals: Vec<Vec<f32>>,
    pub transforms: Vec<crate::TransformTrs>,
}

#[derive(Debug, Deserialize)]
pub struct MotionInfo {
    pub name: String,
    pub times: Vec<f32>,
    pub looped: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionSample {
    pub id: String,
    #[serde(default)]
    pub surface_depth_write: bool,
    pub rest_colors_b64: Option<String>,
    pub colors_b64: Option<String>,
    pub positions_b64: Option<String>,
    pub normals_b64: Option<String>,
    pub transform: Option<crate::TransformTrs>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RawScenePart {
    pub id: String,
    pub name: String,
    pub source_node_id: String,
    pub material_id: String,
    pub world_matrix: Mat4,
    pub baked_instance_color: bool,
    pub material_vertex_colors: bool,
    pub material_mutates_vertex_normals: bool,
    pub displaced_vertex_count: u32,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub positions_b64: String,
    pub normals_b64: Option<String>,
    pub bake_local_positions_b64: Option<String>,
    pub bake_local_normals_b64: Option<String>,
    pub uvs_b64: Option<String>,
    pub colors_b64: Option<String>,
    pub indices_b64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertex_class_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_joints_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_weights_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skin_bone_node_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_inverse_bind_matrices: Option<Vec<Mat4>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RawMaterialPbrMetadata {
    pub alpha_mode: MaterialAlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub uses_vertex_colors: bool,
    pub uses_source_uv_transform: bool,
    #[serde(default)]
    pub uses_world_space_shading: bool,
    pub base_color_factor: Vec4,
    pub metallic_factor: f32,
    pub roughness_factor: f32,
    pub emissive_factor: Vec3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispersion: Option<f32>,
    pub extensions: KhrMaterialExtensionsIr,
    pub diagnostics: Vec<ShaderCapabilityDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RawMaterialSummary {
    pub material_id: String,
    pub name: String,
    pub source_material_type: String,
    pub is_node_material: bool,
    pub renderer_path: MaterialRendererPath,
    #[serde(flatten)]
    pub pbr: RawMaterialPbrMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RawSceneExtract {
    pub parts: Vec<RawScenePart>,
    pub materials: Vec<RawMaterialSummary>,
    pub instance_stats: InstanceExpansionStats,
    pub displacement_stats: DisplacementReadbackStats,
    pub skeleton: SkeletonIr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionedSubmeshData {
    pub id: String,
    pub name: String,
    pub source_node_id: String,
    pub material_id: String,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub bake_uvs: Vec<f32>,
    pub source_uvs: Option<Vec<f32>>,
    pub tangents: Option<Vec<f32>>,
    pub colors: Option<Vec<f32>>,
    pub indices: Vec<u32>,
    pub bake_local_positions: Option<Vec<f32>>,
    pub bake_local_normals: Option<Vec<f32>>,
    pub orig_world_matrix: Option<Mat4>,
    pub skin_joints: Option<Vec<u16>>,
    pub skin_weights: Option<Vec<f32>>,
    pub skin_bone_node_ids: Vec<String>,
    pub skin_inverse_bind_matrices: Option<Vec<Mat4>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SerializedBakeSubmesh {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_vertices_b64: Option<String>,
    pub id: String,
    pub name: String,
    pub source_node_id: String,
    pub material_id: String,
    pub positions_b64: String,
    pub normals_b64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bake_local_positions_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bake_local_normals_b64: Option<String>,
    pub bake_uvs_b64: String,
    pub source_uvs_b64: Option<String>,
    pub tangents_b64: Option<String>,
    pub colors_b64: Option<String>,
    pub indices_b64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orig_world_matrix: Option<Mat4>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrepareBakeOptions {
    pub resolution: u32,
    pub ssaa_factor: SsaaFactor,
    pub skip_browser_jfa: bool,
    pub browser_bake_ao: bool,
    pub browser_downsample: bool,
    pub ao_ray_count: u32,
    pub force_multipass: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_file: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub per_material_resolutions: BTreeMap<String, u32>,
}

impl Default for PrepareBakeOptions {
    fn default() -> Self {
        Self {
            resolution: 2048,
            ssaa_factor: SsaaFactor::X2,
            skip_browser_jfa: true,
            browser_bake_ao: false,
            browser_downsample: false,
            ao_ray_count: 64,
            force_multipass: false,
            upload_base_url: None,
            source_code: None,
            entry_file: None,
            per_material_resolutions: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrepareBakeGroupsPayload {
    pub submeshes: Vec<SerializedBakeSubmesh>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot_normalization: Option<PivotNormalization>,
    pub options: PrepareBakeOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrepareBakeGroupsResponse {
    pub group_count: usize,
    pub material_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RawBakedAovMeta {
    pub material_id: String,
    pub material_name: String,
    pub source_material_type: String,
    pub renderer_path: MaterialRendererPath,
    pub width: u32,
    pub height: u32,
    pub bake_width: u32,
    pub bake_height: u32,
    pub ssaa_factor: SsaaFactor,
    pub origin_bottom_left: bool,
    pub used_mrt: bool,
    pub jfa_passes: u32,
    pub jfa_applied: bool,
    pub downsampled: bool,
    pub channels_uploaded: bool,
    #[serde(default)]
    pub base_color_is_srgb: bool,
    #[serde(default)]
    pub has_source_ao: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_channels: Vec<BakeChannelKind>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_channels_b64: BTreeMap<BakeChannelKind, String>,
    #[serde(flatten)]
    pub pbr: RawMaterialPbrMetadata,
    pub bake_duration_ms: f64,
    pub jfa_duration_ms: f64,
    pub ao_duration_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_color_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orm_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_b64: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawBakedAovBuffers {
    pub meta: RawBakedAovMeta,
    pub base_color: Vec<f32>,
    pub normal: Vec<f32>,
    pub orm: Vec<f32>,
    pub emissive: Vec<f32>,
    pub coverage: Vec<f32>,
    pub extra_channels: BTreeMap<BakeChannelKind, Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EncodedMaterialTextures {
    pub material_ir: BakedMaterialIr,
    pub textures_by_channel: BTreeMap<BakeChannelKind, Vec<u8>>,
    pub max_emissive_channel: f32,
    pub emissive_strength: f32,
    pub coverage_ratio: f32,
    pub dispersion: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BundleFileEntry {
    pub relative_path: String,
    pub byte_length: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExportBundleManifest {
    pub schema_version: String,
    pub asset_id: String,
    pub asset_name: String,
    pub source_hash: String,
    pub recipe_hash: String,
    pub targets: Vec<EngineTarget>,
    pub created_at_iso: String,
    pub canonical_glb: String,
    pub headless_recipe: String,
    pub files: Vec<BundleFileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CanonicalGlbValidation {
    pub valid: bool,
    pub has_glb_magic: bool,
    pub gltf_version: u32,
    pub byte_length: u64,
    pub extensions_used: Vec<String>,
    pub extensions_required: Vec<String>,
    pub mesh_count: u32,
    pub primitive_count: u32,
    pub node_count: u32,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub has_tangents_on_all_primitives: bool,
    pub has_skeleton_extras: bool,
    pub nan_count: u32,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BlenderAuditReport {
    pub ok: bool,
    pub pass: bool,
    pub full_qa_verified: bool,
    pub skipped_checks: Vec<String>,
    pub hard_cap_defects: Vec<String>,
    pub max_market_score_cap: f64,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub ground_z: Option<f64>,
    pub summary: BTreeMap<String, Value>,
    pub objects: BTreeMap<String, Value>,
}
