use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use t2a_runtime::{JobManager, JobManagerConfig, SqliteJobStore, StoredJobRow};
use t2a_types::{
    ConversionOptions, JobQueue, JobRecord, JobStage, JobStatus, RendererMode,
};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-queue-cancel-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[tokio::test]
async fn cancel_orphaned_job_persists_terminal_event_and_status() {
    let dir = temp_dir("orphan");
    let db_path = dir.join("jobs.sqlite3");
    let now = "2026-12-08T17:30:00.000Z".to_string();

    {
        let store = SqliteJobStore::open(&db_path).expect("open store");
        store
            .upsert_job(&StoredJobRow {
                record: JobRecord {
                    job_id: "job-orphan-1".to_string(),
                    source_hash: "a".repeat(64),
                    recipe_hash: "b".repeat(64),
                    status: JobStatus::Running,
                    stage: JobStage::BakingMaterials,
                    progress_pct: 42.0,
                    options: ConversionOptions::default(),
                    created_at_iso: now.clone(),
                    updated_at_iso: now,
                    completed_at_iso: None,
                    asset_ir_uri: None,
                    parity_report_uri: None,
                    bundle_manifest_uri: None,
                    error: None,
                },
                file_name: "orphan.js".to_string(),
                asset_name: "orphan".to_string(),
                renderer_mode: RendererMode::Webgl2,
                duration_ms: None,
                manifest: None,
                parity_report: None,
            })
            .expect("insert running job");
    }

    let manager = JobManager::new(JobManagerConfig {
        db_path,
        artifacts_dir: dir.join("artifacts"),
        enable_blender: false,
        capture_width: 512,
        capture_height: 512,
    })
    .expect("create manager");

    assert!(manager.cancel("job-orphan-1").await.expect("cancel orphan"));
    assert!(!manager.cancel("job-orphan-1").await.expect("second cancel false"));

    let sub = manager
        .subscribe_events("job-orphan-1")
        .expect("subscribe")
        .expect("job exists");
    assert!(sub.is_terminal);
    assert!(sub.live_rx.is_none());
    assert!(
        sub.stored
            .iter()
            .any(|ev| ev.status == JobStatus::Cancelled && ev.stage == JobStage::Cancelled),
        "terminal Cancelled event must be persisted even without an active worker: {:?}",
        sub.stored
    );

    let job = manager.get_job("job-orphan-1").await.expect("get").expect("exists");
    assert_eq!(job.status, JobStatus::Cancelled);
    assert_eq!(job.stage, JobStage::Cancelled);

    let _ = fs::remove_dir_all(&dir);
}
