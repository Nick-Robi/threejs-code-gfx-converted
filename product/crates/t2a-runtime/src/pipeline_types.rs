use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use t2a_types::{
    AssetIr, BlenderAuditReport, ConversionOptions, EngineTarget, ExportBundleManifest,
    GpuAdapterInfo, HeadlessRecipe, HostGpuProbeResult, JobEvent, JobStage, JobStatus,
    ParityReport, T2aError, T2aResult,
};
use tokio::sync::{broadcast, Notify};

#[derive(Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        self.wait_for_cancel(|| self.is_cancelled()).await;
    }

    async fn wait_for_cancel(&self, check: impl FnOnce() -> bool) {
        let notified = self.notify.notified();
        if !check() {
            notified.await;
        }
    }
}

#[derive(Clone)]
pub struct PipelineRunRequest {
    pub job_id: String,
    pub source_code: String,
    pub entry_file: String,
    pub extra_files: BTreeMap<String, String>,
    pub local_assets: Option<PathBuf>,
    pub asset_name: Option<String>,
    pub options: ConversionOptions,
    pub output_dir: PathBuf,
    pub enable_blender: bool,
    pub capture_width: u32,
    pub capture_height: u32,
    pub hero_render_res: Option<u32>,
    pub start_seq: u64,
    pub cancel_token: Option<CancelToken>,
}

impl PipelineRunRequest {
    pub fn new(
        job_id: impl Into<String>,
        source_code: impl Into<String>,
        entry_file: impl Into<String>,
        options: ConversionOptions,
        output_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            job_id: job_id.into(),
            source_code: source_code.into(),
            entry_file: entry_file.into(),
            extra_files: BTreeMap::new(),
            local_assets: None,
            asset_name: None,
            options,
            output_dir: output_dir.into(),
            enable_blender: true,
            capture_width: 512,
            capture_height: 512,
            hero_render_res: None,
            start_seq: 1,
            cancel_token: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineRunResult {
    pub job_id: String,
    pub asset_ir: AssetIr,
    pub canonical_glb_path: PathBuf,
    pub engine_bundle_paths: BTreeMap<EngineTarget, PathBuf>,
    pub manifest: ExportBundleManifest,
    pub zip_path: PathBuf,
    pub zip_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parity_report: Option<ParityReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_sheet_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub showcase_render_paths: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blender_audit: Option<BlenderAuditReport>,
    pub recipe: HeadlessRecipe,
    pub gpu_adapter: GpuAdapterInfo,
    pub browser_gpu: HostGpuProbeResult,
    pub warnings: Vec<String>,
    pub duration_ms: f64,
}

pub(crate) struct EventEmitter {
    job_id: String,
    seq: AtomicU64,
    tx: Option<broadcast::Sender<JobEvent>>,
}

impl EventEmitter {
    pub(crate) fn new(
        job_id: &str,
        start_seq: u64,
        tx: Option<broadcast::Sender<JobEvent>>,
    ) -> Self {
        Self {
            job_id: job_id.to_string(),
            seq: AtomicU64::new(start_seq.max(1)),
            tx,
        }
    }

    pub(crate) fn emit(
        &self,
        stage: JobStage,
        status: JobStatus,
        progress_pct: f32,
        msg: impl Into<String>,
    ) {
        if let Some(ref tx) = self.tx {
            let seq = self.seq.fetch_add(1, Ordering::Relaxed);
            let ev = JobEvent {
                job_id: self.job_id.clone(),
                seq,
                stage,
                status,
                progress_pct: progress_pct.clamp(0.0, 100.0),
                message: msg.into(),
                timestamp_iso: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
                metrics: None,
                artifact_uris: None,
                error: None,
            };
            let _ = tx.send(ev);
        }
    }
}

pub(crate) fn ensure_not_cancelled(token: Option<&CancelToken>, stage: &str) -> T2aResult<()> {
    if token.is_some_and(CancelToken::is_cancelled) {
        return Err(T2aError::Cancelled(format!("cancelled before {stage}")));
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn audit_cancel_between_check_and_await() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
    let token = CancelToken::new();
    let wait = token.wait_for_cancel(|| {
        let cancelled = token.is_cancelled();
        token.cancel();
        cancelled
    });
    runtime.block_on(async {
        tokio::time::timeout(std::time::Duration::from_millis(100), wait).await.unwrap();
        token.cancelled().await;
    });
}
