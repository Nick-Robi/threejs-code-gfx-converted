use std::collections::{BTreeMap, VecDeque};
use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{OriginalUri, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::stream::{self, Stream};
use serde::{Deserialize, Serialize};
use t2a_ir::sanitize_entry_rel_path;
use t2a_runtime::{is_terminal_status, mime_type_for_path, EnrichedJobRecord, SqliteJobStore};
use t2a_types::{ConversionOptions, JobEnqueueRequest, JobEvent, JobQueue, JobStage, JobStatus, JobSummary};
use tokio::sync::broadcast;

use crate::error::ApiError;
use crate::server::AppState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateJobRequest {
    pub source_code: String,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default)]
    pub entry_file: Option<String>,
    #[serde(default)]
    pub options: Option<ConversionOptions>,
    #[serde(default)]
    pub extra_files: BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateJobResponse {
    pub job_id: String,
    pub status: JobStatus,
    pub stage: JobStage,
    pub created_at_iso: String,
}

#[derive(Debug, Deserialize)]
pub struct ListJobsQuery {
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListJobsResponse {
    pub jobs: Vec<JobSummary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelJobResponse {
    pub job_id: String,
    pub cancelled: bool,
}

pub async fn post_jobs(
    State(state): State<Arc<AppState>>,
    Json(body): Json<CreateJobRequest>,
) -> Result<(StatusCode, Json<CreateJobResponse>), ApiError> {
    if body.source_code.trim().is_empty() {
        return Err(ApiError::bad_request("sourceCode must not be empty"));
    }
    let raw_name = body.file_name.as_deref().or(body.entry_file.as_deref());
    let entry_file = sanitize_entry_rel_path(raw_name);
    let options = body.options.unwrap_or_default();
    let record = state
        .jobs
        .enqueue_with_files(
            JobEnqueueRequest {
                source_code: body.source_code,
                entry_file,
                options,
                extra_files: BTreeMap::new(),
            },
            body.extra_files,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreateJobResponse {
            job_id: record.job_id,
            status: record.status,
            stage: record.stage,
            created_at_iso: record.created_at_iso,
        }),
    ))
}

pub async fn list_jobs(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ListJobsQuery>,
) -> Result<Json<ListJobsResponse>, ApiError> {
    let jobs = state.jobs.list_job_summaries(query.limit)?;
    Ok(Json(ListJobsResponse { jobs }))
}

pub async fn get_job(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<EnrichedJobRecord>, ApiError> {
    let enriched = state
        .jobs
        .get_enriched_job(&id)?
        .ok_or_else(|| ApiError::not_found(format!("job '{id}' not found")))?;
    Ok(Json(enriched))
}

pub async fn cancel_job(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<CancelJobResponse>, ApiError> {
    let exists = state.jobs.get_job(&id).await?.is_some();
    if !exists {
        return Err(ApiError::not_found(format!("job '{id}' not found")));
    }
    let cancelled = state.jobs.cancel(&id).await?;
    Ok(Json(CancelJobResponse {
        job_id: id,
        cancelled,
    }))
}

struct SseStreamState {
    job_id: String,
    store: Arc<SqliteJobStore>,
    pending: VecDeque<JobEvent>,
    rx: Option<broadcast::Receiver<JobEvent>>,
    last_seq: u64,
    finished: bool,
}

fn event_to_sse(ev: &JobEvent) -> Event {
    let payload = serde_json::to_string(ev).unwrap_or_else(|_| "{}".to_string());
    Event::default()
        .id(ev.seq.to_string())
        .event("job-event")
        .data(payload)
}

async fn next_sse_event(mut st: SseStreamState) -> Option<(Result<Event, Infallible>, SseStreamState)> {
    loop {
        if let Some(ev) = st.pending.pop_front() {
            if ev.seq <= st.last_seq {
                continue;
            }
            st.last_seq = ev.seq;
            if is_terminal_status(ev.status) {
                st.finished = true;
            }
            return Some((Ok(event_to_sse(&ev)), st));
        }
        if st.finished {
            return None;
        }
        let rx = st.rx.as_mut()?;
        match rx.recv().await {
            Ok(ev) => {
                if ev.seq <= st.last_seq {
                    continue;
                }
                st.last_seq = ev.seq;
                if is_terminal_status(ev.status) {
                    st.finished = true;
                }
                return Some((Ok(event_to_sse(&ev)), st));
            }
            Err(broadcast::error::RecvError::Lagged(_)) => {
                if let Ok(missed) = st.store.get_events(&st.job_id, Some(st.last_seq)) {
                    for ev in missed {
                        st.pending.push_back(ev);
                    }
                }
            }
            Err(broadcast::error::RecvError::Closed) => {
                if let Ok(missed) = st.store.get_events(&st.job_id, Some(st.last_seq)) {
                    for ev in missed {
                        st.pending.push_back(ev);
                    }
                }
                st.rx = None;
            }
        }
    }
}

pub async fn get_job_events(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ApiError> {
    let Some(sub) = state.jobs.subscribe_events(&id)? else {
        return Err(ApiError::not_found(format!("job '{id}' not found")));
    };
    let initial = SseStreamState {
        job_id: id,
        store: Arc::clone(state.jobs.store()),
        pending: VecDeque::from(sub.stored),
        rx: sub.live_rx,
        last_seq: 0,
        finished: sub.is_terminal,
    };
    let stream = stream::unfold(initial, next_sse_event);
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

fn has_raw_traversal_hint(uri_path: &str) -> bool {
    let low = uri_path.to_ascii_lowercase();
    low.contains("..")
        || low.contains("%2e%2e")
        || low.contains("%5c")
        || low.contains('\\')
        || low.contains('\0')
}

pub async fn get_job_artifact(
    State(state): State<Arc<AppState>>,
    OriginalUri(orig_uri): OriginalUri,
    Path((id, rel_path)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    if has_raw_traversal_hint(orig_uri.path()) {
        return Err(ApiError::forbidden(format!(
            "path traversal rejected in '{}'",
            orig_uri.path()
        )));
    }
    let resolved = state
        .jobs
        .artifact_store()
        .resolve_job_artifact(&id, &rel_path)?;
    let bytes = tokio::fs::read(&resolved)
        .await
        .map_err(|err| ApiError::internal(format!("failed reading artifact: {err}")))?;
    let mime = mime_type_for_path(&resolved);
    let mut resp = bytes.into_response();
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(resp)
}

pub async fn fallback_route(OriginalUri(orig_uri): OriginalUri) -> ApiError {
    if has_raw_traversal_hint(orig_uri.path()) {
        return ApiError::forbidden(format!(
            "path traversal rejected in '{}'",
            orig_uri.path()
        ));
    }
    ApiError::not_found(format!("route '{}' not found", orig_uri.path()))
}

#[cfg(test)]
#[tokio::test]
async fn audit_empty_closed_stream_ends() {
    let (tx, rx) = broadcast::channel(1);
    drop(tx);
    let state = SseStreamState {
        job_id: "closed".into(),
        store: Arc::new(SqliteJobStore::open_in_memory().unwrap()),
        pending: VecDeque::new(),
        rx: Some(rx),
        last_seq: 0,
        finished: false,
    };
    assert!(next_sse_event(state).await.is_none());
}
