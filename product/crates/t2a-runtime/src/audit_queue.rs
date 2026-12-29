use super::*;
use crate::store::JobOutputUpdate;
use rusqlite::Connection;

async fn paused() -> (JobManager, String, Connection) {
    let dir = std::env::temp_dir().join(format!("queue-{}", Uuid::new_v4()));
    let cfg = JobManagerConfig::from_data_dir(&dir);
    let manager = JobManager::new(cfg.clone()).unwrap();
    manager.semaphore.forget_permits(1);
    let job = manager
        .enqueue(JobEnqueueRequest {
            source_code: "export default function build() {}".into(),
            entry_file: "sample.js".into(),
            extra_files: BTreeMap::new(),
            options: Default::default(),
        })
        .await
        .unwrap();
    (manager, job.job_id, Connection::open(cfg.db_path).unwrap())
}

#[test]
fn cancel_write_rollback() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    runtime.block_on(async {
        let (manager, id, conn) = paused().await;
        let mut rx = manager
            .subscribe_events(&id)
            .unwrap()
            .unwrap()
            .live_rx
            .unwrap();
        conn.execute_batch("CREATE TRIGGER reject_update BEFORE UPDATE ON jobs BEGIN SELECT RAISE(ABORT, 'test fault'); END").unwrap();
        assert!(manager.cancel(&id).await.is_err());
        assert_eq!(manager.store.get_events(&id, None).unwrap().len(), 1);
        assert_eq!(
            manager.store.get_job(&id).unwrap().unwrap().status,
            JobStatus::Queued
        );
        assert!(matches!(
            rx.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        ));
        assert!(!manager.active.lock().unwrap()[&id].cancel.is_cancelled());
        conn.execute_batch("DROP TRIGGER reject_update").unwrap();
        assert!(manager.cancel(&id).await.unwrap());
        assert_eq!(rx.try_recv().unwrap().seq, 2);
        assert!(!manager.cancel(&id).await.unwrap());
    });
}

#[tokio::test]
async fn cancelled_job_rejects_buffered_progress() {
    let (manager, id, _) = paused().await;
    let mut sub = manager.subscribe_events(&id).unwrap().unwrap();
    let mut event = sub.stored.pop().unwrap();
    event.status = JobStatus::Running;
    event.stage = JobStage::Analyzing;
    event.seq = 2;
    let (tx, rx) = broadcast::channel(2);
    tx.send(event).unwrap();
    drop(tx);
    let live = manager.active.lock().unwrap()[&id].tx.clone();
    assert!(manager.cancel(&id).await.unwrap());
    crate::queue_worker::forward_progress(&manager.store, &live, rx)
        .await
        .unwrap();
    let snapshot = manager.get_enriched_job(&id).unwrap().unwrap();
    assert_eq!(snapshot.job.status, JobStatus::Cancelled);
    assert_eq!(snapshot.events.len(), 2);
    assert_eq!(snapshot.events[1].status, JobStatus::Cancelled);
    let mut rx = sub.live_rx.take().unwrap();
    assert_eq!(rx.try_recv().unwrap().status, JobStatus::Cancelled);
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn completion_write_rollback() {
    let (manager, id, conn) = paused().await;
    let mut sub = manager.subscribe_events(&id).unwrap().unwrap();
    let mut event = sub.stored.pop().unwrap();
    event.status = JobStatus::Completed;
    event.stage = JobStage::Completed;
    event.progress_pct = 100.;
    let output = JobOutputUpdate {
        duration_ms: 4.0,
        manifest: None,
        parity_report: None,
        asset_ir_uri: Some("asset-ir.json".into()),
        parity_report_uri: None,
        bundle_manifest_uri: None,
    };
    let live = manager.active.lock().unwrap()[&id].tx.clone();
    let complete = || {
        crate::queue_worker::commit_event(
            &manager.store,
            Some(&live),
            event.clone(),
            Some(output.clone()),
        )
    };
    for sql in ["BEFORE UPDATE ON jobs", "BEFORE INSERT ON job_events"] {
        conn.execute_batch(&format!(
            "CREATE TRIGGER reject_write {sql} BEGIN SELECT RAISE(ABORT, 'test fault'); END"
        ))
        .unwrap();
        assert!(complete().is_err());
        let row = manager.store.get_stored_row(&id).unwrap().unwrap();
        assert_eq!(row.record.status, JobStatus::Queued);
        assert_eq!(row.duration_ms, None);
        assert_eq!(row.record.asset_ir_uri, None);
        assert_eq!(manager.store.get_events(&id, None).unwrap().len(), 1);
        assert!(sub.live_rx.as_mut().unwrap().try_recv().is_err());
        conn.execute_batch("DROP TRIGGER reject_write").unwrap();
    }
    assert!(complete().unwrap());
    let done = sub.live_rx.as_mut().unwrap().try_recv().unwrap();
    assert_eq!(done.seq, 2);
    let row = manager.store.get_stored_row(&id).unwrap().unwrap();
    assert_eq!(row.record.status, done.status);
    assert_eq!(row.duration_ms, Some(4.0));
    assert!(!manager.cancel(&id).await.unwrap());
}
