use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use t2a_types::{
    ExportBundleManifest, JobArtifactUrls, JobEvent, JobRecord, ParityReport, RendererMode,
};
use tokio::sync::broadcast;

pub struct JobEventSubscription {
    pub stored: Vec<JobEvent>,
    pub live_rx: Option<broadcast::Receiver<JobEvent>>,
    pub is_terminal: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrichedJobRecord {
    #[serde(flatten)]
    pub job: JobRecord,
    pub file_name: String,
    pub asset_name: String,
    pub renderer_mode: RendererMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<ExportBundleManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parity_report: Option<ParityReport>,
    pub artifacts: JobArtifactUrls,
    pub artifact_files: Vec<String>,
    pub events: Vec<JobEvent>,
}

#[derive(Debug, Clone)]
pub struct JobManagerConfig {
    pub db_path: PathBuf,
    pub artifacts_dir: PathBuf,
    pub enable_blender: bool,
    pub capture_width: u32,
    pub capture_height: u32,
}

impl JobManagerConfig {
    pub fn from_data_dir(data_dir: impl Into<PathBuf>) -> Self {
        let base = data_dir.into();
        Self {
            db_path: base.join("t2a-jobs.sqlite3"),
            artifacts_dir: base.join("artifacts"),
            enable_blender: true,
            capture_width: 512,
            capture_height: 512,
        }
    }
}
