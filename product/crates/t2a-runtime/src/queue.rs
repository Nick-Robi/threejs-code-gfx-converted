use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{SecondsFormat, Utc};
use t2a_export::{build_headless_recipe, RecipeBuildInput};
use t2a_gpu::probe_wgpu_adapter;
use t2a_ir::{
    analyze_code_capabilities, derive_asset_name_from_file, sanitize_entry_rel_path,
    validate_conversion_options,
};
use t2a_types::{
    BakerRunRequest, BakerRunResult, BakerRunner, GpuAdapterInfo, JobArtifactUrls,
    JobEnqueueRequest, JobEvent, JobQueue, JobRecord, JobRecordPatch, JobStage, JobStatus,
    JobSummary, T2aError, T2aResult,
};
use tokio::sync::{broadcast, Semaphore};
use tokio::task::AbortHandle;
use uuid::Uuid;

use crate::artifacts::{build_job_artifact_urls, LocalArtifactStore};
use crate::pipeline::{run_conversion_pipeline, CancelToken, PipelineRunRequest};
pub use crate::queue_types::{EnrichedJobRecord, JobEventSubscription, JobManagerConfig};
use crate::queue_worker::{
    emit_terminal_event, spawn_job_worker, TerminalEventSpec, WorkerJobInput, WorkerSpawnCtx,
};
use crate::store::{SqliteJobStore, StoredJobRow};

pub(crate) struct ActiveJobEntry {
    pub cancel: CancelToken,
    pub tx: broadcast::Sender<JobEvent>,
    pub abort_handle: Option<AbortHandle>,
}

#[derive(Clone)]
pub struct JobManager {
    store: Arc<SqliteJobStore>,
    artifacts: Arc<LocalArtifactStore>,
    semaphore: Arc<Semaphore>,
    active: Arc<Mutex<HashMap<String, ActiveJobEntry>>>,
    enable_blender: bool,
    capture_width: u32,
    capture_height: u32,
}

pub fn is_terminal_status(status: JobStatus) -> bool {
    matches!(
        status,
        JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled
    )
}

impl JobManager {
    pub fn new(config: JobManagerConfig) -> T2aResult<Self> {
        let store = Arc::new(SqliteJobStore::open(&config.db_path)?);
        let artifacts = Arc::new(LocalArtifactStore::new(&config.artifacts_dir)?);
        Ok(Self {
            store,
            artifacts,
            semaphore: Arc::new(Semaphore::new(1)),
            active: Arc::new(Mutex::new(HashMap::new())),
            enable_blender: config.enable_blender,
            capture_width: config.capture_width,
            capture_height: config.capture_height,
        })
    }

    pub fn store(&self) -> &Arc<SqliteJobStore> {
        &self.store
    }

    pub fn artifact_store(&self) -> &Arc<LocalArtifactStore> {
        &self.artifacts
    }

    pub fn list_job_summaries(&self, limit: Option<usize>) -> T2aResult<Vec<JobSummary>> {
        self.store.list_summaries(limit)
    }

    pub fn get_enriched_job(&self, job_id: &str) -> T2aResult<Option<EnrichedJobRecord>> {
        let Some(row) = self.store.get_stored_row(job_id)? else {
            return Ok(None);
        };
        let events = self.store.get_events(job_id, None)?;
        let artifact_files = self.artifacts.list_job_relative_files(job_id).unwrap_or_default();
        let artifacts = match self.artifacts.job_dir(job_id) {
            Ok(dir) => build_job_artifact_urls(job_id, &dir, &artifact_files),
            Err(_) => JobArtifactUrls::default(),
        };
        Ok(Some(EnrichedJobRecord {
            job: row.record,
            file_name: row.file_name,
            asset_name: row.asset_name,
            renderer_mode: row.renderer_mode,
            duration_ms: row.duration_ms,
            manifest: row.manifest,
            parity_report: row.parity_report,
            artifacts,
            artifact_files,
            events,
        }))
    }

    pub fn subscribe_events(&self, job_id: &str) -> T2aResult<Option<JobEventSubscription>> {
        let rx = self
            .active
            .lock()
            .ok()
            .and_then(|map| map.get(job_id).map(|entry| entry.tx.subscribe()));
        let Some(job) = self.store.get_job(job_id)? else {
            return Ok(None);
        };
        let stored = self.store.get_events(job_id, None)?;
        let is_terminal = is_terminal_status(job.status);
        Ok(Some(JobEventSubscription {
            stored,
            live_rx: if is_terminal { None } else { rx },
            is_terminal,
        }))
    }
    pub async fn enqueue_with_files(
        &self,
        request: JobEnqueueRequest,
        extra_files: BTreeMap<String, String>,
    ) -> T2aResult<JobRecord> {
        let check = validate_conversion_options(&request.options);
        if !check.ok {
            return Err(T2aError::Validation(check.issues.join("; ")));
        }
        let entry_file = sanitize_entry_rel_path(Some(&request.entry_file));
        let mut analysis = analyze_code_capabilities(&request.source_code, &entry_file)?;
        for (extra_rel, extra_src) in &extra_files {
            if let Ok(extra_an) = analyze_code_capabilities(extra_src, extra_rel) {
                if extra_an.features.has_web_gpu_tsl {
                    analysis.features.has_web_gpu_tsl = true;
                    analysis.renderer_mode = t2a_types::RendererMode::WebgpuTsl;
                }
            }
        }
        let asset_name = derive_asset_name_from_file(&entry_file, None);
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        let recipe = build_headless_recipe(&RecipeBuildInput {
            source_code: request.source_code.clone(),
            entry_file: entry_file.clone(),
            source_kind: analysis.source_kind,
            renderer_mode: analysis.renderer_mode,
            options: request.options.clone(),
            created_at_iso: Some(now.clone()),
        })?;

        let job_id = format!("job-{}", Uuid::new_v4().simple());
        let record = JobRecord {
            job_id: job_id.clone(),
            source_hash: recipe.source_hash,
            recipe_hash: recipe.recipe_hash,
            status: JobStatus::Queued,
            stage: JobStage::Queued,
            progress_pct: 0.0,
            options: request.options.clone(),
            created_at_iso: now.clone(),
            updated_at_iso: now.clone(),
            completed_at_iso: None,
            asset_ir_uri: None,
            parity_report_uri: None,
            bundle_manifest_uri: None,
            error: None,
        };
        let row = StoredJobRow {
            record: record.clone(),
            file_name: entry_file.clone(),
            asset_name: asset_name.clone(),
            renderer_mode: analysis.renderer_mode,
            duration_ms: None,
            manifest: None,
            parity_report: None,
        };
        self.store.upsert_job(&row)?;

        self.store.insert_event(&JobEvent {
            job_id: job_id.clone(),
            seq: 1,
            stage: JobStage::Queued,
            status: JobStatus::Queued,
            progress_pct: 0.0,
            message: format!("Queued conversion for {entry_file}"),
            timestamp_iso: now,
            metrics: None,
            artifact_uris: None,
            error: None,
        })?;

        let (tx, _rx) = broadcast::channel::<JobEvent>(256);
        let cancel = CancelToken::new();
        {
            let mut guard = self
                .active
                .lock()
                .map_err(|_| T2aError::Storage("active job lock poisoned".to_string()))?;
            guard.insert(
                job_id.clone(),
                ActiveJobEntry {
                    cancel: cancel.clone(),
                    tx: tx.clone(),
                    abort_handle: None,
                },
            );
        }

        let worker_ctx = WorkerSpawnCtx {
            store: Arc::clone(&self.store),
            artifacts: Arc::clone(&self.artifacts),
            semaphore: Arc::clone(&self.semaphore),
            active: Arc::clone(&self.active),
            enable_blender: self.enable_blender,
            capture_width: self.capture_width,
            capture_height: self.capture_height,
        };
        let abort_handle = spawn_job_worker(
            worker_ctx,
            WorkerJobInput {
                job_id: job_id.clone(),
                req: request,
                extra_files,
                entry_file,
                asset_name,
            },
            cancel,
            tx,
        );
        if let Ok(mut guard) = self.active.lock() {
            if let Some(entry) = guard.get_mut(&job_id) {
                entry.abort_handle = Some(abort_handle);
            }
        }
        Ok(record)
    }
}

#[async_trait]
impl JobQueue for JobManager {
    async fn enqueue(&self, mut request: JobEnqueueRequest) -> T2aResult<JobRecord> {
        let extra = std::mem::take(&mut request.extra_files);
        self.enqueue_with_files(request, extra).await
    }

    async fn get_job(&self, job_id: &str) -> T2aResult<Option<JobRecord>> {
        self.store.get_job(job_id)
    }

    async fn list_jobs(&self, limit: Option<usize>) -> T2aResult<Vec<JobRecord>> {
        self.store.list_jobs(limit)
    }

    async fn update_job(&self, job_id: &str, patch: JobRecordPatch) -> T2aResult<JobRecord> {
        self.store.patch_job(job_id, &patch)
    }

    async fn publish_event(&self, event: JobEvent) -> T2aResult<()> {
        self.store.insert_event(&event)?;
        if let Ok(guard) = self.active.lock() {
            if let Some(entry) = guard.get(&event.job_id) {
                let _ = entry.tx.send(event);
            }
        }
        Ok(())
    }

    async fn get_events(&self, job_id: &str, after_seq: Option<u64>) -> T2aResult<Vec<JobEvent>> {
        self.store.get_events(job_id, after_seq)
    }

    async fn cancel(&self, job_id: &str) -> T2aResult<bool> {
        let Some(job) = self.store.get_job(job_id)? else {
            return Ok(false);
        };
        if is_terminal_status(job.status) {
            return Ok(false);
        }
        let active_tx = self.active.lock().ok().and_then(|mut guard| {
            let entry = guard.get_mut(job_id)?;
            entry.cancel.cancel();
            if let Some(h) = entry.abort_handle.take() {
                h.abort();
            }
            Some(entry.tx.clone())
        });
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        emit_terminal_event(
            &self.store,
            active_tx.as_ref(),
            job_id,
            TerminalEventSpec {
                stage: JobStage::Cancelled,
                status: JobStatus::Cancelled,
                progress_pct: job.progress_pct,
                message: "Job cancelled by user".to_string(),
                error: None,
            },
        );
        let _ = self.store.patch_job(
            job_id,
            &JobRecordPatch {
                status: Some(JobStatus::Cancelled),
                stage: Some(JobStage::Cancelled),
                completed_at_iso: Some(now),
                ..JobRecordPatch::default()
            },
        );
        if let Ok(mut guard) = self.active.lock() {
            guard.remove(job_id);
        }
        Ok(true)
    }
}

#[async_trait]
impl BakerRunner for JobManager {
    async fn probe_gpu(&self) -> T2aResult<GpuAdapterInfo> {
        tokio::task::spawn_blocking(probe_wgpu_adapter)
            .await
            .map_err(|err| T2aError::Gpu(format!("probe_gpu task panicked: {err}")))
    }

    async fn run_bake(&self, request: BakerRunRequest) -> T2aResult<BakerRunResult> {
        let (tx, mut rx) = broadcast::channel::<JobEvent>(128);
        let cb = request.on_event.clone();
        let fwd = tokio::spawn(async move {
            while let Ok(ev) = rx.recv().await {
                if let Some(ref f) = cb {
                    f(ev);
                }
            }
        });
        let mut pipe_req = PipelineRunRequest::new(
            request.job_id,
            request.source_code,
            request.entry_file,
            request.options,
            request.output_dir,
        );
        pipe_req.enable_blender = self.enable_blender;
        pipe_req.capture_width = self.capture_width;
        pipe_req.capture_height = self.capture_height;

        let res = run_conversion_pipeline(pipe_req, Some(tx)).await;
        let _ = fwd.await;
        let out = res?;
        Ok(BakerRunResult {
            asset_ir: out.asset_ir,
            canonical_glb_path: out.canonical_glb_path,
            engine_bundle_paths: out.engine_bundle_paths,
            parity_report: out.parity_report,
            recipe: out.recipe,
            gpu_adapter: out.gpu_adapter,
            duration_ms: out.duration_ms,
        })
    }

    async fn dispose(&self) -> T2aResult<()> {
        if let Ok(mut guard) = self.active.lock() {
            for (_, entry) in guard.drain() {
                entry.cancel.cancel();
                if let Some(h) = entry.abort_handle {
                    h.abort();
                }
            }
        }
        Ok(())
    }
}
