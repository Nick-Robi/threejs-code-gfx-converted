use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::queue::is_terminal_status;
use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use t2a_types::{JobEvent, JobRecord, JobRecordPatch, JobSummary, T2aError, T2aResult};

use crate::store_schema::{row_to_stored, SCHEMA_SQL, SELECT_JOB_COLS};
pub use crate::store_schema::{JobOutputUpdate, StoredJobRow};

#[derive(Clone)]
pub struct SqliteJobStore {
    conn: Arc<Mutex<Connection>>,
}

fn db_err(err: rusqlite::Error) -> T2aError {
    T2aError::Storage(format!("sqlite error: {err}"))
}

fn lock_err() -> T2aError {
    T2aError::Storage("sqlite connection mutex poisoned".to_string())
}

impl SqliteJobStore {
    pub fn open(db_path: &Path) -> T2aResult<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path).map_err(db_err)?;
        Self::init_connection(conn)
    }

    pub fn open_in_memory() -> T2aResult<Self> {
        let conn = Connection::open_in_memory().map_err(db_err)?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> T2aResult<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;\
             PRAGMA synchronous = NORMAL;\
             PRAGMA foreign_keys = ON;\
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(db_err)?;
        conn.execute_batch(SCHEMA_SQL).map_err(db_err)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn journal_mode(&self) -> T2aResult<String> {
        let conn = self.conn.lock().map_err(|_| lock_err())?;
        conn.query_row("PRAGMA journal_mode;", [], |row| row.get::<_, String>(0))
            .map_err(db_err)
    }

    pub fn upsert_job(&self, row: &StoredJobRow) -> T2aResult<()> {
        let conn = self.conn.lock().map_err(|_| lock_err())?;
        Self::write_job(&conn, row)
    }

    fn write_job(conn: &Connection, row: &StoredJobRow) -> T2aResult<()> {
        let rec = &row.record;
        let renderer_json = serde_json::to_string(&row.renderer_mode)?;
        let status_json = serde_json::to_string(&rec.status)?;
        let stage_json = serde_json::to_string(&rec.stage)?;
        let options_json = serde_json::to_string(&rec.options)?;
        let manifest_json = row.manifest.as_ref().map(serde_json::to_string).transpose()?;
        let parity_json = row
            .parity_report
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let flip_mean = row.parity_report.as_ref().map(|p| p.aggregate.flip_mean);
        let parity_passed = row.parity_report.as_ref().map(|p| i64::from(p.passed));
        let error_json = rec.error.as_ref().map(serde_json::to_string).transpose()?;

        conn.execute(
            "INSERT INTO jobs (
                job_id, file_name, asset_name, renderer_mode, source_hash, recipe_hash,
                status, stage, progress_pct, options_json, created_at_iso, updated_at_iso,
                completed_at_iso, duration_ms, asset_ir_uri, parity_report_uri, bundle_manifest_uri,
                manifest_json, parity_report_json, flip_mean, parity_passed, error_json
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)
            ON CONFLICT(job_id) DO UPDATE SET
                status = excluded.status,
                stage = excluded.stage,
                progress_pct = excluded.progress_pct,
                updated_at_iso = excluded.updated_at_iso,
                completed_at_iso = excluded.completed_at_iso,
                duration_ms = excluded.duration_ms,
                asset_ir_uri = excluded.asset_ir_uri,
                parity_report_uri = excluded.parity_report_uri,
                bundle_manifest_uri = excluded.bundle_manifest_uri,
                manifest_json = excluded.manifest_json,
                parity_report_json = excluded.parity_report_json,
                flip_mean = excluded.flip_mean,
                parity_passed = excluded.parity_passed,
                error_json = excluded.error_json",
            params![
                rec.job_id,
                row.file_name,
                row.asset_name,
                renderer_json,
                rec.source_hash,
                rec.recipe_hash,
                status_json,
                stage_json,
                f64::from(rec.progress_pct),
                options_json,
                rec.created_at_iso,
                rec.updated_at_iso,
                rec.completed_at_iso,
                row.duration_ms,
                rec.asset_ir_uri,
                rec.parity_report_uri,
                rec.bundle_manifest_uri,
                manifest_json,
                parity_json,
                flip_mean,
                parity_passed,
                error_json,
            ],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn get_stored_row(&self, job_id: &str) -> T2aResult<Option<StoredJobRow>> {
        let conn = self.conn.lock().map_err(|_| lock_err())?;
        Self::read_job(&conn, job_id)
    }

    fn read_job(conn: &Connection, job_id: &str) -> T2aResult<Option<StoredJobRow>> {
        let sql = format!("{SELECT_JOB_COLS} WHERE job_id = ?1");
        conn.query_row(&sql, params![job_id], row_to_stored)
            .optional()
            .map_err(db_err)
    }

    pub fn get_job(&self, job_id: &str) -> T2aResult<Option<JobRecord>> {
        Ok(self.get_stored_row(job_id)?.map(|r| r.record))
    }

    pub fn patch_job(&self, job_id: &str, patch: &JobRecordPatch) -> T2aResult<JobRecord> {
        let mut conn = self.conn.lock().map_err(|_| lock_err())?;
        let txn = conn.transaction().map_err(db_err)?;
        let mut row = Self::read_job(&txn, job_id)?
            .ok_or_else(|| T2aError::NotFound(format!("job '{job_id}' not found")))?;
        if is_terminal_status(row.record.status) && patch.status.is_some_and(|s| s != row.record.status) {
            return Err(T2aError::Storage(format!("job '{job_id}' already finished")));
        }
        if let Some(status) = patch.status {
            row.record.status = status;
        }
        if let Some(stage) = patch.stage {
            row.record.stage = stage;
        }
        if let Some(progress) = patch.progress_pct {
            row.record.progress_pct = progress;
        }
        row.record.updated_at_iso = patch
            .updated_at_iso
            .clone()
            .unwrap_or_else(|| Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true));
        if let Some(ref done) = patch.completed_at_iso {
            row.record.completed_at_iso = Some(done.clone());
        }
        if let Some(ref uri) = patch.asset_ir_uri {
            row.record.asset_ir_uri = Some(uri.clone());
        }
        if let Some(ref uri) = patch.parity_report_uri {
            row.record.parity_report_uri = Some(uri.clone());
        }
        if let Some(ref uri) = patch.bundle_manifest_uri {
            row.record.bundle_manifest_uri = Some(uri.clone());
        }
        if let Some(ref err) = patch.error {
            row.record.error = Some(err.clone());
        }
        Self::write_job(&txn, &row)?;
        txn.commit().map_err(db_err)?;
        Ok(row.record)
    }

    pub fn set_job_outputs(&self, job_id: &str, update: JobOutputUpdate) -> T2aResult<StoredJobRow> {
        let mut conn = self.conn.lock().map_err(|_| lock_err())?;
        let txn = conn.transaction().map_err(db_err)?;
        let mut row = Self::read_job(&txn, job_id)?
            .ok_or_else(|| T2aError::NotFound(format!("job '{job_id}' not found")))?;
        Self::apply_outputs(&mut row, update);
        row.record.updated_at_iso = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        Self::write_job(&txn, &row)?;
        txn.commit().map_err(db_err)?;
        Ok(row)
    }

    fn apply_outputs(row: &mut StoredJobRow, update: JobOutputUpdate) {
        row.duration_ms = Some(update.duration_ms);
        row.manifest = update.manifest;
        row.parity_report = update.parity_report;
        if update.asset_ir_uri.is_some() {
            row.record.asset_ir_uri = update.asset_ir_uri;
        }
        if update.parity_report_uri.is_some() {
            row.record.parity_report_uri = update.parity_report_uri;
        }
        if update.bundle_manifest_uri.is_some() {
            row.record.bundle_manifest_uri = update.bundle_manifest_uri;
        }
    }

    pub fn list_stored_rows(&self, limit: Option<usize>) -> T2aResult<Vec<StoredJobRow>> {
        let conn = self.conn.lock().map_err(|_| lock_err())?;
        let lim = limit.unwrap_or(100).clamp(1, 1000) as i64;
        let sql = format!("{SELECT_JOB_COLS} ORDER BY created_at_iso DESC LIMIT ?1");
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(params![lim], row_to_stored)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    }

    pub fn list_jobs(&self, limit: Option<usize>) -> T2aResult<Vec<JobRecord>> {
        Ok(self
            .list_stored_rows(limit)?
            .into_iter()
            .map(|r| r.record)
            .collect())
    }

    pub fn list_summaries(&self, limit: Option<usize>) -> T2aResult<Vec<JobSummary>> {
        Ok(self
            .list_stored_rows(limit)?
            .into_iter()
            .map(|r| {
                let flip_mean = r.parity_report.as_ref().map(|p| p.aggregate.flip_mean);
                let parity_passed = r.parity_report.as_ref().map(|p| p.passed);
                let error_message = r.record.error.as_ref().map(|e| e.message.clone());
                JobSummary {
                    job_id: r.record.job_id,
                    file_name: r.file_name,
                    asset_name: r.asset_name,
                    renderer_mode: r.renderer_mode,
                    status: r.record.status,
                    stage: r.record.stage,
                    progress_pct: r.record.progress_pct,
                    source_hash: r.record.source_hash,
                    recipe_hash: r.record.recipe_hash,
                    created_at_iso: r.record.created_at_iso,
                    updated_at_iso: r.record.updated_at_iso,
                    completed_at_iso: r.record.completed_at_iso,
                    duration_ms: r.duration_ms,
                    flip_mean,
                    parity_passed,
                    error_message,
                    error: r.record.error,
                }
            })
            .collect())
    }

    pub fn insert_event(&self, event: &JobEvent) -> T2aResult<()> {
        let mut conn = self.conn.lock().map_err(|_| lock_err())?;
        let txn = conn.transaction().map_err(db_err)?;
        if Self::read_job(&txn, &event.job_id)?.is_some_and(|r| is_terminal_status(r.record.status)) {
            return Err(T2aError::Storage(format!(
                "job '{}' already finished",
                event.job_id
            )));
        }
        Self::write_event(&txn, event)?;
        txn.commit().map_err(db_err)
    }

    pub(crate) fn enqueue(&self, row: &StoredJobRow, event: &JobEvent) -> T2aResult<()> {
        let mut conn = self.conn.lock().map_err(|_| lock_err())?;
        let txn = conn.transaction().map_err(db_err)?;
        Self::write_job(&txn, row)?;
        Self::write_event(&txn, event)?;
        txn.commit().map_err(db_err)
    }

    pub(crate) fn transition(
        &self,
        mut event: JobEvent,
        outputs: Option<JobOutputUpdate>,
        after_commit: impl FnOnce(JobEvent),
    ) -> T2aResult<bool> {
        let mut conn = self.conn.lock().map_err(|_| lock_err())?;
        let txn = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_err)?;
        let Some(mut row) = Self::read_job(&txn, &event.job_id)? else {
            return Ok(false);
        };
        if is_terminal_status(row.record.status) {
            return Ok(false);
        }
        event.seq = Self::next_sequence(&txn, &event.job_id)?;
        if let Some(update) = outputs {
            Self::apply_outputs(&mut row, update);
        }
        if is_terminal_status(event.status) {
            row.record.completed_at_iso = Some(event.timestamp_iso.clone());
            row.record.error.clone_from(&event.error);
            if event.status != t2a_types::JobStatus::Completed {
                event.progress_pct = row.record.progress_pct;
            }
        }
        row.record.status = event.status;
        row.record.stage = event.stage;
        row.record.progress_pct = event.progress_pct;
        row.record.updated_at_iso.clone_from(&event.timestamp_iso);
        Self::write_event(&txn, &event)?;
        Self::write_job(&txn, &row)?;
        txn.commit().map_err(db_err)?;
        after_commit(event);
        Ok(true)
    }

    fn write_event(conn: &Connection, event: &JobEvent) -> T2aResult<()> {
        let stage_json = serde_json::to_string(&event.stage)?;
        let status_json = serde_json::to_string(&event.status)?;
        let event_json = serde_json::to_string(event)?;
        conn.execute(
            "INSERT INTO job_events (
                job_id, seq, stage, status, progress_pct, message, timestamp_iso, event_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                event.job_id,
                i64::try_from(event.seq).map_err(|_| T2aError::Storage("event sequence overflow".into()))?,
                stage_json,
                status_json,
                f64::from(event.progress_pct),
                event.message,
                event.timestamp_iso,
                event_json,
            ],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn get_events(&self, job_id: &str, after_seq: Option<u64>) -> T2aResult<Vec<JobEvent>> {
        let conn = self.conn.lock().map_err(|_| lock_err())?;
        Self::read_events(&conn, job_id, after_seq)
    }

    pub(crate) fn snapshot(&self, job_id: &str) -> T2aResult<Option<(StoredJobRow, Vec<JobEvent>)>> {
        let mut conn = self.conn.lock().map_err(|_| lock_err())?;
        let txn = conn.transaction().map_err(db_err)?;
        let Some(row) = Self::read_job(&txn, job_id)? else {
            return Ok(None);
        };
        let events = Self::read_events(&txn, job_id, None)?;
        txn.commit().map_err(db_err)?;
        Ok(Some((row, events)))
    }

    fn read_events(conn: &Connection, job_id: &str, after_seq: Option<u64>) -> T2aResult<Vec<JobEvent>> {
        let min_seq = after_seq.unwrap_or(0) as i64;
        let mut stmt = conn
            .prepare("SELECT event_json FROM job_events WHERE job_id = ?1 AND seq > ?2 ORDER BY seq ASC")
            .map_err(db_err)?;
        let raw_list = stmt
            .query_map(params![job_id, min_seq], |r| r.get::<_, String>(0))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        let mut events = Vec::with_capacity(raw_list.len());
        for raw in raw_list {
            events.push(serde_json::from_str(&raw)?);
        }
        Ok(events)
    }

    pub fn next_event_seq(&self, job_id: &str) -> T2aResult<u64> {
        let conn = self.conn.lock().map_err(|_| lock_err())?;
        Self::next_sequence(&conn, job_id)
    }

    fn next_sequence(conn: &Connection, job_id: &str) -> T2aResult<u64> {
        let max_seq: Option<i64> = conn
            .query_row(
                "SELECT MAX(seq) FROM job_events WHERE job_id = ?1",
                params![job_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        Ok(max_seq.unwrap_or(0).max(0) as u64 + 1)
    }
}
