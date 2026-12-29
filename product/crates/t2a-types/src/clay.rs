use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Box3Bounds, ClayTopologyMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DisplacementReadbackMethod {
    None,
    WebgpuStorageBuffer,
    Webgl2VertexIdRt,
    CpuDisplacementMap,
    WebgpuRenderTarget,
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum DisplacementSourceFeature {
    #[serde(rename = "positionNode")]
    PositionNode,
    #[serde(rename = "displacementMap")]
    DisplacementMap,
    #[serde(rename = "onBeforeCompile")]
    OnBeforeCompile,
    #[serde(rename = "csm_Position")]
    CsmPosition,
    #[serde(rename = "shaderMaterialVertex")]
    ShaderMaterialVertex,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DisplacementReadbackStats {
    pub method: DisplacementReadbackMethod,
    pub displaced_mesh_count: u32,
    pub displaced_vertex_count: u32,
    pub max_displacement_meters: f32,
    pub readback_ms: f64,
    pub source_features: Vec<DisplacementSourceFeature>,
}

impl Default for DisplacementReadbackStats {
    fn default() -> Self {
        Self {
            method: DisplacementReadbackMethod::None,
            displaced_mesh_count: 0,
            displaced_vertex_count: 0,
            max_displacement_meters: 0.0,
            readback_ms: 0.0,
            source_features: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WindingRepairStats {
    pub inspected_mesh_count: u32,
    pub flipped_mesh_count: u32,
    pub flipped_triangle_count: u32,
    pub recomputed_normal_mesh_count: u32,
    pub crease_angle_deg: f32,
    pub stripped_unused_vertex_colors_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DualUvAtlasMetadata {
    pub uv_attribute_name: String,
    pub preserved_source_uv_name: String,
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub texels_per_unit: f32,
    pub padding_px: u32,
    pub chart_count: u32,
    pub fill_ratio: f32,
    pub has_xref_remap: bool,
    pub xref_vertex_count_before: u32,
    pub xref_vertex_count_after: u32,
    pub out_of_bounds_uv_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TangentSpaceStats {
    pub algorithm: String,
    pub component_count: u8,
    pub generated_after_triangulation_and_winding: bool,
    pub degenerate_tangent_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InstanceExpansionReason {
    InstanceColor,
    CustomInstancedAttribute,
    WorldSpaceShader,
    EnginePresetRequiresUnpacked,
    TransferRequiresUnpacked,
    BatchedMeshUnpack,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InstanceExpansionStats {
    pub instanced_mesh_count: u32,
    pub batched_mesh_count: u32,
    pub expanded_instance_count: u32,
    pub preserved_instancing_count: u32,
    pub reasons: Vec<InstanceExpansionReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SubmeshXrefSummary {
    pub original_vertex_count: u32,
    pub remapped_vertex_count: u32,
    pub seam_split_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum IndexComponentType {
    Uint16,
    Uint32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaySubmeshBufferLayout {
    pub position_byte_offset: u64,
    pub normal_byte_offset: u64,
    pub source_uv_byte_offset: Option<u64>,
    pub bake_uv_byte_offset: u64,
    pub tangent_byte_offset: u64,
    pub color_byte_offset: Option<u64>,
    pub index_byte_offset: u64,
    pub index_component_type: IndexComponentType,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaySubmeshIr {
    pub id: String,
    pub name: String,
    pub source_node_id: String,
    pub material_id: String,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub index_count: u32,
    pub bounds: Box3Bounds,
    pub has_source_uv: bool,
    pub has_bake_uv: bool,
    pub has_tangents: bool,
    pub has_vertex_colors: bool,
    pub negative_scale_repaired: bool,
    pub displaced_vertex_count: u32,
    pub xref_summary: SubmeshXrefSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buffer_layout: Option<ClaySubmeshBufferLayout>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClayMeshIr {
    pub schema_version: String,
    pub clay_mode: ClayTopologyMode,
    pub total_vertices: u32,
    pub total_triangles: u32,
    pub world_bounds: Box3Bounds,
    pub is_watertight_manifold: bool,
    pub submeshes: Vec<ClaySubmeshIr>,
    pub displacement_stats: DisplacementReadbackStats,
    pub winding_stats: WindingRepairStats,
    pub dual_uv: DualUvAtlasMetadata,
    pub tangent_stats: TangentSpaceStats,
    pub instance_stats: InstanceExpansionStats,
}
