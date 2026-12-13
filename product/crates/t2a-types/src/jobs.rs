use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::asset::{ConversionOptions, SceneNodeSnapshot, StudioFilterSummary};
use crate::common::{Box3Bounds, ComputeTier, EngineTarget, RendererMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum JobStage {
    Queued,
    Analyzing,
    Bundling,
    ExecutingSandbox,
    ExtractingSkeleton,
    BakingDisplacement,
    ConditioningClay,
    UnwrappingUv,
    BakingMaterials,
    DilatingJfa,
    AssemblingGlb,
    ExportingEngines,
    RunningParityQa,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobErrorDetail {
    pub code: String,
    pub message: String,
    pub stage: JobStage,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<BTreeMap<String, Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobEvent {
    pub job_id: String,
    pub seq: u64,
    pub stage: JobStage,
    pub status: JobStatus,
    pub progress_pct: f32,
    pub message: String,
    pub timestamp_iso: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_uris: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JobErrorDetail>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobRecord {
    pub job_id: String,
    pub source_hash: String,
    pub recipe_hash: String,
    pub status: JobStatus,
    pub stage: JobStage,
    pub progress_pct: f32,
    pub options: ConversionOptions,
    pub created_at_iso: String,
    pub updated_at_iso: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at_iso: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_ir_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parity_report_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_manifest_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JobErrorDetail>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobRecordPatch {
    pub status: Option<JobStatus>,
    pub stage: Option<JobStage>,
    pub progress_pct: Option<f32>,
    pub updated_at_iso: Option<String>,
    pub completed_at_iso: Option<String>,
    pub asset_ir_uri: Option<String>,
    pub parity_report_uri: Option<String>,
    pub bundle_manifest_uri: Option<String>,
    pub error: Option<JobErrorDetail>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobSummary {
    pub job_id: String,
    pub file_name: String,
    pub asset_name: String,
    pub renderer_mode: RendererMode,
    pub status: JobStatus,
    pub stage: JobStage,
    pub progress_pct: f32,
    pub source_hash: String,
    pub recipe_hash: String,
    pub created_at_iso: String,
    pub updated_at_iso: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at_iso: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    pub flip_mean: Option<f64>,
    pub parity_passed: Option<bool>,
    pub error_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JobErrorDetail>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobPresetFileEntry {
    pub target: EngineTarget,
    pub name: String,
    pub relative_path: String,
    pub url: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobArtifactUrls {
    pub canonical_glb_url: Option<String>,
    pub bundle_zip_url: Option<String>,
    pub contact_sheet_url: Option<String>,
    pub manifest_url: Option<String>,
    pub headless_recipe_url: Option<String>,
    pub skeleton_ir_url: Option<String>,
    pub heatmap_urls: BTreeMap<String, String>,
    pub reference_urls: BTreeMap<String, String>,
    pub candidate_urls: BTreeMap<String, String>,
    pub texture_urls: BTreeMap<String, String>,
    pub preset_files: Vec<JobPresetFileEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GpuBackendKind {
    Webgpu,
    Webgl2,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapterInfo {
    pub backend: GpuBackendKind,
    pub vendor: String,
    pub architecture: String,
    pub device: String,
    pub description: String,
    pub renderer_string: String,
    pub is_software_fallback: bool,
    #[serde(rename = "maxTextureDimension2D")]
    pub max_texture_dimension_2d: u32,
    pub max_color_attachments: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostGpuProbeResult {
    #[serde(flatten)]
    pub adapter: GpuAdapterInfo,
    pub webgpu_available: bool,
    pub webgpu_fallback_adapter: bool,
    pub webgl2_available: bool,
    pub webgl2_unmasked_renderer: String,
    pub webgl2_max_texture_size: u32,
    pub webgl2_max_draw_buffers: u32,
    pub webgl2_color_buffer_float: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BlockedRequestRecord {
    pub url: String,
    pub resource_type: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SandboxConsoleEntry {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SandboxSceneSummary {
    pub renderer_backend: String,
    pub is_web_gpu: bool,
    pub width: u32,
    pub height: u32,
    pub total_triangles: u32,
    pub total_draw_calls: u32,
    pub mesh_count: u32,
    pub asset_mesh_count: u32,
    pub bounds: Option<Box3Bounds>,
    pub studio_filter: StudioFilterSummary,
    pub nodes: Vec<SceneNodeSnapshot>,
    pub asset_node_ids: Vec<String>,
    pub excluded_node_ids: Vec<String>,
    pub console_errors: Vec<String>,
    pub console_logs: Vec<SandboxConsoleEntry>,
    pub blocked_requests: Vec<BlockedRequestRecord>,
    pub freeze_time_sec: f64,
    pub elapsed_virtual_ms: f64,
    pub stepped_frames: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MountUserCodeResult {
    pub summary: SandboxSceneSummary,
    pub gpu_adapter: HostGpuProbeResult,
    pub console_errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ComputeOffloadTaskKind {
    Bake8k,
    QuadRemesh,
    BatchCycles,
    ParitySweep,
    LinuxVulkanSmoke,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComputeOffloadRequest {
    pub job_id: String,
    pub tier: ComputeTier,
    pub task_kind: ComputeOffloadTaskKind,
    pub script_path: String,
    pub args: Vec<String>,
    pub input_paths: Vec<String>,
    pub timeout_sec: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComputeOffloadResult {
    pub tier: ComputeTier,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub output_paths: Vec<String>,
    pub estimated_compute_units: f64,
    pub duration_ms: f64,
}
