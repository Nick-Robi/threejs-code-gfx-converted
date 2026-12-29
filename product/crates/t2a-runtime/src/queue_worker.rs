use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use chrono::{SecondsFormat, Utc};
use t2a_types::{
    JobEnqueueRequest, JobErrorDetail, JobEvent, JobStage, JobStatus, T2aError, T2aResult,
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

pub(crate) fn terminal_event(
    job_id: &str,
    status: JobStatus,
    message: String,
    error: Option<JobErrorDetail>,
) -> JobEvent {
    let stage = match status {
        JobStatus::Completed => JobStage::Completed,
        JobStatus::Cancelled => JobStage::Cancelled,
        _ => JobStage::Failed,
    };
    JobEvent {
        job_id: job_id.to_string(),
        seq: 0,
        stage,
        status,
        progress_pct: if status == JobStatus::Completed {
            100.0
        } else {
            0.0
        },
        message,
        timestamp_iso: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        metrics: None,
        artifact_uris: None,
        error,
    }
}

pub(crate) fn commit_event(
    store: &SqliteJobStore,
    tx: Option<&broadcast::Sender<JobEvent>>,
    event: JobEvent,
    outputs: Option<JobOutputUpdate>,
) -> T2aResult<bool> {
    store.transition(event, outputs, |event| {
        if let Some(tx) = tx {
            let _ = tx.send(event);
        }
    })
}

fn failure_event(job_id: &str, err: &T2aError) -> JobEvent {
    if let T2aError::Cancelled(msg) = err {
        return terminal_event(job_id, JobStatus::Cancelled, msg.clone(), None);
    }
    let (code, stage, retryable) = error_code_and_stage(err);
    let detail = JobErrorDetail {
        code: code.to_string(),
        message: err.to_string(),
        stage,
        retryable,
        details: None,
    };
    terminal_event(job_id, JobStatus::Failed, err.to_string(), Some(detail))
}

pub(crate) async fn forward_progress(
    store: &SqliteJobStore,
    tx: &broadcast::Sender<JobEvent>,
    mut rx: broadcast::Receiver<JobEvent>,
) -> T2aResult<()> {
    loop {
        match rx.recv().await {
            Ok(ev) if is_terminal_status(ev.status) => continue,
            Ok(ev) => {
                if !commit_event(store, Some(tx), ev, None)? {
                    break;
                }
            }
            Err(broadcast::error::RecvError::Closed) => break,
            Err(err) => return Err(T2aError::Storage(format!("job progress stream: {err}"))),
        }
    }
    Ok(())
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
    let handle = tokio::spawn(async move {
        let job_id = input.job_id.clone();
        if let Err(err) = run_worker(&ctx, input, cancel, &tx).await {
            let failure = failure_event(&job_id, &err);
            if let Err(storage) = commit_event(&ctx.store, Some(&tx), failure, None) {
                eprintln!("Job {job_id} failed ({err}), unable to record failure: {storage}");
            }
        }
        if let Ok(mut active) = ctx.active.lock() {
            active.remove(&job_id);
        }
    });
    handle.abort_handle()
}

async fn run_worker(
    ctx: &WorkerSpawnCtx,
    input: WorkerJobInput,
    cancel: CancelToken,
    tx: &broadcast::Sender<JobEvent>,
) -> T2aResult<()> {
    let WorkerJobInput {
        job_id,
        req,
        extra_files,
        entry_file,
        asset_name,
    } = input;
    let permit = tokio::select! {
        _ = cancel.cancelled() => None,
        acq = ctx.semaphore.acquire() => acq.ok(),
    };
    if permit.is_none() || cancel.is_cancelled() {
        return Err(T2aError::Cancelled("Job cancelled before execution".into()));
    }
    let job_dir = ctx.artifacts.ensure_job_dir(&job_id)?;
    let (pipe_tx, pipe_rx) = broadcast::channel::<JobEvent>(256);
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
    run_req.start_seq = ctx.store.next_event_seq(&job_id)?;
    run_req.cancel_token = Some(cancel.clone());

    let (result, forwarded) = tokio::join!(
        run_conversion_pipeline(run_req, Some(pipe_tx)),
        forward_progress(&ctx.store, tx, pipe_rx),
    );
    forwarded?;
    let res = result?;
    let event = terminal_event(
        &job_id,
        JobStatus::Completed,
        format!("Conversion completed in {:.1}s", res.duration_ms / 1000.0),
        None,
    );
    let output = JobOutputUpdate {
        duration_ms: res.duration_ms,
        manifest: Some(res.manifest),
        parity_report_uri: res
            .parity_report
            .as_ref()
            .map(|_| format!("/api/jobs/{job_id}/artifacts/parity-report.json")),
        parity_report: res.parity_report,
        asset_ir_uri: Some(format!(
            "/api/jobs/{job_id}/artifacts/canonical/asset-ir.json"
        )),
        bundle_manifest_uri: Some(format!("/api/jobs/{job_id}/artifacts/manifest.json")),
    };
    commit_event(&ctx.store, Some(tx), event, Some(output))?;
    Ok(())
}
