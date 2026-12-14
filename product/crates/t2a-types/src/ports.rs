use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::asset::{AssetIr, ConversionOptions, HeadlessRecipe};
use crate::common::{ComputeTier, EngineTarget};
use crate::jobs::{
    ComputeOffloadRequest, ComputeOffloadResult, GpuAdapterInfo, JobEvent, JobRecord,
    JobRecordPatch,
};
use crate::qa::ParityReport;

#[derive(Debug, Error)]
pub enum T2aError {
    #[error("validation error: {0}")]
    Validation(String),
    #[error("transpile error: {0}")]
    Transpile(String),
    #[error("sandbox error: {0}")]
    Sandbox(String),
    #[error("geometry error: {0}")]
    Geometry(String),
    #[error("gpu error: {0}")]
    Gpu(String),
    #[error("export error: {0}")]
    Export(String),
    #[error("qa error: {0}")]
    Qa(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("cancelled: {0}")]
    Cancelled(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type T2aResult<T> = Result<T, T2aError>;

pub type JobEventCallback = Arc<dyn Fn(JobEvent) + Send + Sync>;

#[derive(Clone)]
pub struct BakerRunRequest {
    pub job_id: String,
    pub source_code: String,
    pub entry_file: String,
    pub options: ConversionOptions,
    pub output_dir: PathBuf,
    pub on_event: Option<JobEventCallback>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BakerRunResult {
    pub asset_ir: AssetIr,
    pub canonical_glb_path: PathBuf,
    pub engine_bundle_paths: BTreeMap<EngineTarget, PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parity_report: Option<ParityReport>,
    pub recipe: HeadlessRecipe,
    pub gpu_adapter: GpuAdapterInfo,
    pub duration_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobEnqueueRequest {
    pub source_code: String,
    pub entry_file: String,
    pub options: ConversionOptions,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactMetadata {
    pub key: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub created_at_iso: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredArtifact {
    pub metadata: ArtifactMetadata,
    pub data: Vec<u8>,
}

#[async_trait]
pub trait BakerRunner: Send + Sync {
    async fn probe_gpu(&self) -> T2aResult<GpuAdapterInfo>;
    async fn run_bake(&self, request: BakerRunRequest) -> T2aResult<BakerRunResult>;
    async fn dispose(&self) -> T2aResult<()>;
}

#[async_trait]
pub trait ComputeOffload: Send + Sync {
    async fn is_available(&self, tier: ComputeTier) -> T2aResult<bool>;
    async fn execute(&self, request: ComputeOffloadRequest) -> T2aResult<ComputeOffloadResult>;
}

#[async_trait]
pub trait JobQueue: Send + Sync {
    async fn enqueue(&self, request: JobEnqueueRequest) -> T2aResult<JobRecord>;
    async fn get_job(&self, job_id: &str) -> T2aResult<Option<JobRecord>>;
    async fn list_jobs(&self, limit: Option<usize>) -> T2aResult<Vec<JobRecord>>;
    async fn update_job(&self, job_id: &str, patch: JobRecordPatch) -> T2aResult<JobRecord>;
    async fn publish_event(&self, event: JobEvent) -> T2aResult<()>;
    async fn get_events(&self, job_id: &str, after_seq: Option<u64>) -> T2aResult<Vec<JobEvent>>;
    async fn cancel(&self, job_id: &str) -> T2aResult<bool>;
}

#[async_trait]
pub trait ArtifactStore: Send + Sync {
    async fn put(
        &self,
        key: &str,
        data: &[u8],
        content_type: &str,
    ) -> T2aResult<ArtifactMetadata>;
    async fn get(&self, key: &str) -> T2aResult<Option<StoredArtifact>>;
    async fn head(&self, key: &str) -> T2aResult<Option<ArtifactMetadata>>;
    async fn delete(&self, key: &str) -> T2aResult<bool>;
    async fn list(&self, prefix: Option<&str>) -> T2aResult<Vec<ArtifactMetadata>>;
    fn resolve_local_path(&self, key: &str) -> Option<PathBuf>;
}
