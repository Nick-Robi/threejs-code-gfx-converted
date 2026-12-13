use rusqlite::Row;
use serde::{Deserialize, Serialize};
use t2a_types::{
    ExportBundleManifest, JobErrorDetail, JobRecord, JobStage, JobStatus, ParityReport,
    RendererMode,
};

pub(crate) const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS jobs (
    job_id TEXT PRIMARY KEY,
    file_name TEXT NOT NULL,
    asset_name TEXT NOT NULL,
    renderer_mode TEXT NOT NULL,
    source_hash TEXT NOT NULL,
    recipe_hash TEXT NOT NULL,
    status TEXT NOT NULL,
    stage TEXT NOT NULL,
    progress_pct REAL NOT NULL,
    options_json TEXT NOT NULL,
    created_at_iso TEXT NOT NULL,
    updated_at_iso TEXT NOT NULL,
    completed_at_iso TEXT,
    duration_ms REAL,
    asset_ir_uri TEXT,
    parity_report_uri TEXT,
    bundle_manifest_uri TEXT,
    manifest_json TEXT,
    parity_report_json TEXT,
    flip_mean REAL,
    parity_passed INTEGER,
    error_json TEXT
);
CREATE INDEX IF NOT EXISTS idx_jobs_created ON jobs(created_at_iso DESC);

CREATE TABLE IF NOT EXISTS job_events (
    job_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    stage TEXT NOT NULL,
    status TEXT NOT NULL,
    progress_pct REAL NOT NULL,
    message TEXT NOT NULL,
    timestamp_iso TEXT NOT NULL,
    event_json TEXT NOT NULL,
    PRIMARY KEY (job_id, seq),
    FOREIGN KEY (job_id) REFERENCES jobs(job_id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_job_events_job_seq ON job_events(job_id, seq ASC);
"#;

pub(crate) const SELECT_JOB_COLS: &str = "\
SELECT job_id, file_name, asset_name, renderer_mode, source_hash, recipe_hash, \
status, stage, progress_pct, options_json, created_at_iso, updated_at_iso, \
completed_at_iso, duration_ms, asset_ir_uri, parity_report_uri, bundle_manifest_uri, \
manifest_json, parity_report_json, flip_mean, parity_passed, error_json FROM jobs";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredJobRow {
    pub record: JobRecord,
    pub file_name: String,
    pub asset_name: String,
    pub renderer_mode: RendererMode,
    pub duration_ms: Option<f64>,
    pub manifest: Option<ExportBundleManifest>,
    pub parity_report: Option<ParityReport>,
}

#[derive(Debug, Clone)]
pub struct JobOutputUpdate {
    pub duration_ms: f64,
    pub manifest: Option<ExportBundleManifest>,
    pub parity_report: Option<ParityReport>,
    pub asset_ir_uri: Option<String>,
    pub parity_report_uri: Option<String>,
    pub bundle_manifest_uri: Option<String>,
}

pub(crate) fn row_to_stored(row: &Row<'_>) -> rusqlite::Result<StoredJobRow> {
    let job_id: String = row.get(0)?;
    let file_name: String = row.get(1)?;
    let asset_name: String = row.get(2)?;
    let renderer_mode_raw: String = row.get(3)?;
    let source_hash: String = row.get(4)?;
    let recipe_hash: String = row.get(5)?;
    let status_raw: String = row.get(6)?;
    let stage_raw: String = row.get(7)?;
    let progress_pct: f64 = row.get(8)?;
    let options_raw: String = row.get(9)?;
    let created_at_iso: String = row.get(10)?;
    let updated_at_iso: String = row.get(11)?;
    let completed_at_iso: Option<String> = row.get(12)?;
    let duration_ms: Option<f64> = row.get(13)?;
    let asset_ir_uri: Option<String> = row.get(14)?;
    let parity_report_uri: Option<String> = row.get(15)?;
    let bundle_manifest_uri: Option<String> = row.get(16)?;
    let manifest_raw: Option<String> = row.get(17)?;
    let parity_raw: Option<String> = row.get(18)?;
    let error_raw: Option<String> = row.get(21)?;

    let to_sql = |e: serde_json::Error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    };
    let renderer_mode: RendererMode = serde_json::from_str(&renderer_mode_raw).map_err(to_sql)?;
    let status: JobStatus = serde_json::from_str(&status_raw).map_err(to_sql)?;
    let stage: JobStage = serde_json::from_str(&stage_raw).map_err(to_sql)?;
    let options = serde_json::from_str(&options_raw).map_err(to_sql)?;
    let manifest = manifest_raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(to_sql)?;
    let parity_report = parity_raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(to_sql)?;
    let error: Option<JobErrorDetail> = error_raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(to_sql)?;

    Ok(StoredJobRow {
        record: JobRecord {
            job_id,
            source_hash,
            recipe_hash,
            status,
            stage,
            progress_pct: progress_pct as f32,
            options,
            created_at_iso,
            updated_at_iso,
            completed_at_iso,
            asset_ir_uri,
            parity_report_uri,
            bundle_manifest_uri,
            error,
        },
        file_name,
        asset_name,
        renderer_mode,
        duration_ms,
        manifest,
        parity_report,
    })
}
