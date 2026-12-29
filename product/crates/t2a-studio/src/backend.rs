use std::path::PathBuf;
use std::sync::{mpsc, Arc};

use t2a_runtime::{
    is_terminal_status, probe_environment, EnvironmentProbeReport, JobManager, JobManagerConfig,
};
use t2a_types::{JobEnqueueRequest, JobEvent, JobQueue, JobStatus, JobSummary};

pub enum BgMessage {
    ProbeCompleted(Box<EnvironmentProbeReport>),
    JobEnqueued { job_id: String },
    JobEnqueueFailed(String),
    JobEvent(JobEvent),
    JobCompletedDir { job_id: String, dir: PathBuf },
    HistoryLoaded(Vec<JobSummary>),
    CancelResult(String),
    JobCancellation { job_id: String, result: Result<bool, String> },
    JobMonitorFailed { job_id: String, error: String },
    HistoryFailed(String),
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
        let (tx, rx) = mpsc::channel();
        let manager = match JobManager::new(cfg) {
            Ok(manager) => Some(Arc::new(manager)),
            Err(err) => {
                let _ = tx.send(BgMessage::HistoryFailed(format!("Job store unavailable: {err}")));
                None
            }
        };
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
        self.runtime.spawn(Self::refresh_history(mgr, tx));
    }

    async fn refresh_history(mgr: Arc<JobManager>, tx: mpsc::Sender<BgMessage>) {
        let result = tokio::task::spawn_blocking(move || mgr.list_job_summaries(Some(40))).await;
        let message = match result {
            Ok(Ok(rows)) => BgMessage::HistoryLoaded(rows),
            Ok(Err(err)) => BgMessage::HistoryFailed(format!("History refresh failed: {err}")),
            Err(err) => BgMessage::HistoryFailed(format!("History worker failed: {err}")),
        };
        let _ = tx.send(message);
    }

    async fn forward_events(
        tx: &mpsc::Sender<BgMessage>,
        sub: t2a_runtime::JobEventSubscription,
    ) -> Option<JobStatus> {
        for event in sub.stored {
            let status = event.status;
            tx.send(BgMessage::JobEvent(event)).ok()?;
            if is_terminal_status(status) { return Some(status); }
        }
        let mut live = sub.live_rx?;
        loop {
            match live.recv().await {
                Ok(event) => {
                    let status = event.status;
                    tx.send(BgMessage::JobEvent(event)).ok()?;
                    if is_terminal_status(status) { return Some(status); }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
            }
        }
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
                    let status = match mgr.subscribe_events(&job_id) {
                        Ok(Some(sub)) => Self::forward_events(&tx, sub).await
                            .ok_or_else(|| "Event stream ended without a terminal status".to_owned()),
                        Ok(None) => Err("Job not found".to_owned()),
                        Err(err) => Err(err.to_string()),
                    };
                    let result = match status {
                        Ok(JobStatus::Completed) => mgr.artifact_store().job_dir(&job_id)
                            .map(|dir| { let _ = tx.send(BgMessage::JobCompletedDir { job_id: job_id.clone(), dir }); })
                            .map_err(|err| err.to_string()),
                        Ok(_) => Ok(()),
                        Err(error) => Err(error),
                    };
                    if let Err(error) = result {
                        let _ = tx.send(BgMessage::JobMonitorFailed { job_id, error });
                    }
                    Self::refresh_history(mgr, tx).await;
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
            let result = mgr.cancel(&job_id).await.map_err(|err| err.to_string());
            let _ = tx.send(BgMessage::JobCancellation { job_id, result });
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

#[test]
fn audit_studio_replayed_and_live_terminals() {
    use crate::state_actions::audit_studio::event;
    use t2a_runtime::JobEventSubscription;
    use tokio::sync::broadcast;
    let backend = StudioBackend::new_offline();
    for status in [JobStatus::Failed, JobStatus::Cancelled, JobStatus::Completed] {
        for replay in [true, false] {
            let (tx, rx) = broadcast::channel(2);
            let mut stored = vec![];
            if replay { stored.push(event(status)); } else { tx.send(event(status)).unwrap(); }
            drop(tx);
            let sub = JobEventSubscription { stored, live_rx: Some(rx), is_terminal: replay };
            assert_eq!(backend.runtime.block_on(StudioBackend::forward_events(&backend.tx, sub)), Some(status));
            assert!(matches!(backend.rx.try_recv(), Ok(BgMessage::JobEvent(ev)) if ev.status == status));
        }
    }
    let sub = JobEventSubscription { stored: vec![], live_rx: None, is_terminal: false };
    assert_eq!(backend.runtime.block_on(StudioBackend::forward_events(&backend.tx, sub)), None);
}
