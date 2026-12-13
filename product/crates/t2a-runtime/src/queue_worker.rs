use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use chrono::{SecondsFormat, Utc};
use t2a_types::{
    JobEnqueueRequest, JobErrorDetail, JobEvent, JobRecordPatch, JobStage, JobStatus, T2aError,
};
use tokio::sync::{broadcast, Semaphore};
use tokio::task::AbortHandle;

use crate::artifacts::LocalArtifactStore;
use crate::pipeline::{run_conversion_pipeline, CancelToken, PipelineRunRequest};
use crate::queue::{is_terminal_status, ActiveJobEntry};
use crate::store::{JobOutputUpdate, SqliteJobStore};

pub(crate) struct WorkerSpawnCtx {
    pub store: Arc<SqliteJobStore>,
    pub artifacts: Arc<LocalArtifactStore>,
    pub semaphore: Arc<Semaphore>,
    pub active: Arc<Mutex<HashMap<String, ActiveJobEntry>>>,
    pub enable_blender: bool,
    pub capture_width: u32,
    pub capture_height: u32,
}

fn error_code_and_stage(err: &T2aError) -> (&'static str, JobStage, bool) {
    match err {
        T2aError::Validation(_) => ("VALIDATION_ERROR", JobStage::Analyzing, false),
        T2aError::Transpile(_) => ("TRANSPILE_ERROR", JobStage::Analyzing, false),
        T2aError::Sandbox(_) => ("SANDBOX_ERROR", JobStage::ExecutingSandbox, true),
        T2aError::Geometry(_) => ("GEOMETRY_ERROR", JobStage::ConditioningClay, false),
        T2aError::Gpu(_) => ("GPU_BAKE_ERROR", JobStage::BakingMaterials, true),
        T2aError::Export(_) => ("EXPORT_ERROR", JobStage::ExportingEngines, false),
        T2aError::Qa(_) => ("PARITY_QA_ERROR", JobStage::RunningParityQa, false),
        T2aError::Cancelled(_) => ("CANCELLED", JobStage::Cancelled, false),
        T2aError::NotFound(_) => ("NOT_FOUND", JobStage::Failed, false),
        T2aError::Storage(_) | T2aError::Io(_) | T2aError::Json(_) => {
            ("INTERNAL_ERROR", JobStage::Failed, true)
        }
    }
}

pub(crate) struct TerminalEventSpec {
    pub stage: JobStage,
    pub status: JobStatus,
    pub progress_pct: f32,
    pub message: String,
    pub error: Option<JobErrorDetail>,
}

pub(crate) fn emit_terminal_event(
    store: &SqliteJobStore,
    tx: Option<&broadcast::Sender<JobEvent>>,
    job_id: &str,
    spec: TerminalEventSpec,
) {
    let seq = store.next_event_seq(job_id).unwrap_or(1);
    let ev = JobEvent {
        job_id: job_id.to_string(),
        seq,
        stage: spec.stage,
        status: spec.status,
        progress_pct: spec.progress_pct,
        message: spec.message,
        timestamp_iso: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        metrics: None,
        artifact_uris: None,
        error: spec.error,
    };
    let _ = store.insert_event(&ev);
    if let Some(sender) = tx {
        let _ = sender.send(ev);
    }
}

fn record_failure(
    store: &SqliteJobStore,
    tx: &broadcast::Sender<JobEvent>,
    active: &Mutex<HashMap<String, ActiveJobEntry>>,
    job_id: &str,
    err: &T2aError,
) {
    let (code, stage, retryable) = error_code_and_stage(err);
    let detail = JobErrorDetail {
        code: code.to_string(),
        message: err.to_string(),
        stage,
        retryable,
        details: None,
    };
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    emit_terminal_event(
        store,
        Some(tx),
        job_id,
        TerminalEventSpec {
            stage: JobStage::Failed,
            status: JobStatus::Failed,
            progress_pct: 0.0,
            message: err.to_string(),
            error: Some(detail.clone()),
        },
    );
    let _ = store.patch_job(
        job_id,
        &JobRecordPatch {
            status: Some(JobStatus::Failed),
            stage: Some(JobStage::Failed),
            completed_at_iso: Some(now),
            error: Some(detail),
            ..JobRecordPatch::default()
        },
    );
    if let Ok(mut guard) = active.lock() {
        guard.remove(job_id);
    }
}

fn record_cancelled(
    store: &SqliteJobStore,
    tx: &broadcast::Sender<JobEvent>,
    active: &Mutex<HashMap<String, ActiveJobEntry>>,
    job_id: &str,
    msg: String,
) {
    if store
        .get_job(job_id)
        .ok()
        .flatten()
        .is_some_and(|j| is_terminal_status(j.status))
    {
        if let Ok(mut guard) = active.lock() {
            guard.remove(job_id);
        }
        return;
    }
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    emit_terminal_event(
        store,
        Some(tx),
        job_id,
        TerminalEventSpec {
            stage: JobStage::Cancelled,
            status: JobStatus::Cancelled,
            progress_pct: 0.0,
            message: msg,
            error: None,
        },
    );
    let _ = store.patch_job(
        job_id,
        &JobRecordPatch {
            status: Some(JobStatus::Cancelled),
            stage: Some(JobStage::Cancelled),
            completed_at_iso: Some(now),
            ..JobRecordPatch::default()
        },
    );
    if let Ok(mut guard) = active.lock() {
        guard.remove(job_id);
    }
}

pub(crate) struct WorkerJobInput {
    pub job_id: String,
    pub req: JobEnqueueRequest,
    pub extra_files: BTreeMap<String, String>,
    pub entry_file: String,
    pub asset_name: String,
}

pub(crate) fn spawn_job_worker(
    ctx: WorkerSpawnCtx,
    input: WorkerJobInput,
    cancel: CancelToken,
    tx: broadcast::Sender<JobEvent>,
) -> AbortHandle {
    let WorkerJobInput {
        job_id,
        req,
        extra_files,
        entry_file,
        asset_name,
    } = input;
    let handle = tokio::spawn(async move {
        let permit = tokio::select! {
            _ = cancel.cancelled() => None,
            acq = ctx.semaphore.acquire_owned() => acq.ok(),
        };
        if permit.is_none() || cancel.is_cancelled() {
            record_cancelled(
                &ctx.store,
                &tx,
                &ctx.active,
                &job_id,
                "Job cancelled before execution".to_string(),
            );
            return;
        }
        let _permit = permit;

        let job_dir = match ctx.artifacts.ensure_job_dir(&job_id) {
            Ok(dir) => dir,
            Err(err) => {
                record_failure(&ctx.store, &tx, &ctx.active, &job_id, &T2aError::from(err));
                return;
            }
        };

        let (pipe_tx, mut pipe_rx) = broadcast::channel::<JobEvent>(256);
        let fwd_store = Arc::clone(&ctx.store);
        let fwd_tx = tx.clone();
        let fwd_job_id = job_id.clone();
        let forwarder = tokio::spawn(async move {
            while let Ok(ev) = pipe_rx.recv().await {
                if is_terminal_status(ev.status) {
                    continue;
                }
                let _ = fwd_store.insert_event(&ev);
                let _ = fwd_store.patch_job(
                    &fwd_job_id,
                    &JobRecordPatch {
                        status: Some(ev.status),
                        stage: Some(ev.stage),
                        progress_pct: Some(ev.progress_pct),
                        updated_at_iso: Some(ev.timestamp_iso.clone()),
                        ..JobRecordPatch::default()
                    },
                );
                let _ = fwd_tx.send(ev);
            }
        });

        let start_seq = ctx.store.next_event_seq(&job_id).unwrap_or(2);
        let mut run_req = PipelineRunRequest::new(
            job_id.clone(),
            req.source_code,
            entry_file,
            req.options,
            job_dir,
        );
        run_req.asset_name = Some(asset_name);
        run_req.extra_files = extra_files;
        run_req.enable_blender = ctx.enable_blender;
        run_req.capture_width = ctx.capture_width;
        run_req.capture_height = ctx.capture_height;
        run_req.start_seq = start_seq;
        run_req.cancel_token = Some(cancel.clone());

        let outcome = run_conversion_pipeline(run_req, Some(pipe_tx)).await;
        let _ = forwarder.await;

        match outcome {
            Ok(res) => {
                let asset_ir_uri =
                    Some(format!("/api/jobs/{job_id}/artifacts/canonical/asset-ir.json"));
                let parity_uri = res
                    .parity_report
                    .as_ref()
                    .map(|_| format!("/api/jobs/{job_id}/artifacts/parity-report.json"));
                let manifest_uri = Some(format!("/api/jobs/{job_id}/artifacts/manifest.json"));
                let _ = ctx.store.set_job_outputs(
                    &job_id,
                    JobOutputUpdate {
                        duration_ms: res.duration_ms,
                        manifest: Some(res.manifest),
                        parity_report: res.parity_report,
                        asset_ir_uri,
                        parity_report_uri: parity_uri,
                        bundle_manifest_uri: manifest_uri,
                    },
                );
                let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
                emit_terminal_event(
                    &ctx.store,
                    Some(&tx),
                    &job_id,
                    TerminalEventSpec {
                        stage: JobStage::Completed,
                        status: JobStatus::Completed,
                        progress_pct: 100.0,
                        message: format!("Conversion completed in {:.1}s", res.duration_ms / 1000.0),
                        error: None,
                    },
                );
                let _ = ctx.store.patch_job(
                    &job_id,
                    &JobRecordPatch {
                        status: Some(JobStatus::Completed),
                        stage: Some(JobStage::Completed),
                        progress_pct: Some(100.0),
                        completed_at_iso: Some(now),
                        ..JobRecordPatch::default()
                    },
                );
                if let Ok(mut guard) = ctx.active.lock() {
                    guard.remove(&job_id);
                }
            }
            Err(T2aError::Cancelled(msg)) => {
                record_cancelled(&ctx.store, &tx, &ctx.active, &job_id, msg);
            }
            Err(err) => {
                record_failure(&ctx.store, &tx, &ctx.active, &job_id, &err);
            }
        }
    });
    handle.abort_handle()
}
