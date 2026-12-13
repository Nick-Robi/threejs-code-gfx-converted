use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Box3Bounds, ForwardAxis, Mat4, TransformTrs, UpAxis, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PrimitiveSpineKind {
    Tube,
    Lathe,
    Cylinder,
    Capsule,
    Cone,
    Extrude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SkeletonNodeKind {
    Group,
    Mesh,
    InstancedMesh,
    BatchedMesh,
    Pivot,
    BoneHint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SkeletonExtractionMethod {
    Analytical,
    LaplacianContraction,
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SymmetryAxis {
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SymmetryKind {
    Node,
    Joint,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpineSamplePoint {
    pub t: f32,
    pub position: Vec3,
    pub tangent: Vec3,
    pub normal: Vec3,
    pub binormal: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticalPrimitiveSpine {
    pub id: String,
    pub kind: PrimitiveSpineKind,
    pub source_node_id: String,
    pub axis: Vec3,
    pub length: f32,
    pub closed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extrude_depth: Option<f32>,
    pub profile_radii: Vec<f32>,
    pub samples: Vec<SpineSamplePoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CurveSkeletonJoint {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub position: Vec3,
    pub radius: f32,
    pub source_mesh_ids: Vec<String>,
    pub symmetry_pair_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SymmetryPair {
    pub left_id: String,
    pub right_id: String,
    pub axis: SymmetryAxis,
    pub plane_offset: f32,
    pub confidence: f32,
    pub kind: SymmetryKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PivotNormalization {
    pub original_min_y: f32,
    pub translation_offset: Vec3,
    pub unit_scale: f32,
    pub up_axis: UpAxis,
    pub forward_axis: ForwardAxis,
    pub normalized_bounds: Box3Bounds,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkeletonNodeIr {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub child_ids: Vec<String>,
    pub node_kind: SkeletonNodeKind,
    pub local_transform: TransformTrs,
    pub world_transform: TransformTrs,
    pub world_matrix: Mat4,
    pub local_bounds: Option<Box3Bounds>,
    pub world_bounds: Option<Box3Bounds>,
    pub pivot_origin: Vec3,
    pub mesh_ids: Vec<String>,
    pub primitive_spine_id: Option<String>,
    pub determinant: f32,
    pub negative_scale: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkeletonIr {
    pub schema_version: String,
    pub root_node_id: String,
    pub extraction_method: SkeletonExtractionMethod,
    pub pivot_normalization: PivotNormalization,
    pub nodes: Vec<SkeletonNodeIr>,
    pub primitive_spines: Vec<AnalyticalPrimitiveSpine>,
    pub curve_skeleton_joints: Vec<CurveSkeletonJoint>,
    pub symmetry_pairs: Vec<SymmetryPair>,
}
