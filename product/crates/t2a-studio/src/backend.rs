use std::path::PathBuf;
use std::sync::{mpsc, Arc};

use t2a_runtime::{
    is_terminal_status, probe_environment, EnvironmentProbeReport, JobManager, JobManagerConfig,
};
use t2a_types::{JobEnqueueRequest, JobEvent, JobQueue, JobSummary};

pub enum BgMessage {
    ProbeCompleted(Box<EnvironmentProbeReport>),
    JobEnqueued { job_id: String },
    JobEnqueueFailed(String),
    JobEvent(JobEvent),
    JobCompletedDir { job_id: String, dir: PathBuf },
    HistoryLoaded(Vec<JobSummary>),
    CancelResult(String),
    FlagshipExportCompleted(Box<t2a_runtime::FlagshipRunReport>),
    FlagshipExportFailed(String),
}

pub struct StudioBackend {
    pub runtime: tokio::runtime::Runtime,
    pub manager: Option<Arc<JobManager>>,
    pub tx: mpsc::Sender<BgMessage>,
    pub rx: mpsc::Receiver<BgMessage>,
}

impl StudioBackend {
    pub fn new(data_dir: PathBuf) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime initialization failed");
        let cfg = JobManagerConfig::from_data_dir(data_dir);
        let manager = JobManager::new(cfg).ok().map(Arc::new);
        let (tx, rx) = mpsc::channel();
        Self { runtime, manager, tx, rx }
    }

    pub fn new_offline() -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio current-thread runtime initialization failed");
        let (tx, rx) = mpsc::channel();
        Self { runtime, manager: None, tx, rx }
    }

    pub fn spawn_probe(&self) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let report = probe_environment(8_000).await;
            let _ = tx.send(BgMessage::ProbeCompleted(Box::new(report)));
        });
    }

    pub fn spawn_refresh_history(&self) {
        let Some(mgr) = self.manager.clone() else {
            return;
        };
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = tokio::task::spawn_blocking(move || mgr.list_job_summaries(Some(40))).await;
            if let Ok(Ok(rows)) = res {
                let _ = tx.send(BgMessage::HistoryLoaded(rows));
            }
        });
    }

    pub fn spawn_enqueue(&self, req: JobEnqueueRequest) {
        let Some(mgr) = self.manager.clone() else {
            let _ = self.tx.send(BgMessage::JobEnqueueFailed(
                "Local SQLite job store unavailable".to_string(),
            ));
            return;
        };
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match mgr.enqueue(req).await {
                Ok(record) => {
                    let job_id = record.job_id.clone();
                    let _ = tx.send(BgMessage::JobEnqueued { job_id: job_id.clone() });
                    if let Ok(Some(sub)) = mgr.subscribe_events(&job_id) {
                        for ev in sub.stored {
                            let _ = tx.send(BgMessage::JobEvent(ev));
                        }
                        if let Some(mut live_rx) = sub.live_rx {
                            loop {
                                match live_rx.recv().await {
                                    Ok(ev) => {
                                        let status = ev.status;
                                        let _ = tx.send(BgMessage::JobEvent(ev));
                                        if is_terminal_status(status) {
                                            break;
                                        }
                                    }
                                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                                }
                            }
                        }
                    }
                    if let Ok(dir) = mgr.artifact_store().job_dir(&job_id) {
                        let _ = tx.send(BgMessage::JobCompletedDir { job_id, dir });
                    }
                    if let Ok(rows) = mgr.list_job_summaries(Some(40)) {
                        let _ = tx.send(BgMessage::HistoryLoaded(rows));
                    }
                }
                Err(err) => {
                    let _ = tx.send(BgMessage::JobEnqueueFailed(err.to_string()));
                }
            }
        });
    }

    pub fn spawn_cancel(&self, job_id: String) {
        let Some(mgr) = self.manager.clone() else {
            return;
        };
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let msg = match mgr.cancel(&job_id).await {
                Ok(true) => format!("Cancelled job {job_id}"),
                Ok(false) => format!("Job {job_id} already finished"),
                Err(err) => format!("Cancel failed: {err}"),
            };
            let _ = tx.send(BgMessage::CancelResult(msg));
        });
    }

    pub fn artifact_root_dir(&self) -> PathBuf {
        self.manager
            .as_ref()
            .map(|m| m.artifact_store().root_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("t2a-studio-artifacts"))
    }

    pub fn spawn_flagship_export(&self, req: t2a_runtime::FlagshipRunRequest) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match t2a_runtime::run_flagship_pipeline(req).await {
                Ok(report) => {
                    let _ = tx.send(BgMessage::FlagshipExportCompleted(Box::new(report)));
                }
                Err(err) => {
                    let _ = tx.send(BgMessage::FlagshipExportFailed(err.to_string()));
                }
            }
        });
    }
}
