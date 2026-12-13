use std::sync::Arc;

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use t2a_ir::{
    analyze_code_capabilities, build_recommended_options, discover_fixtures_in, hash_source_code,
    resolve_fixtures_dir, sanitize_entry_file_name, StaticCodeAnalysisResult,
};
use t2a_runtime::{
    probe_environment, ColabBatchScriptOutput, ColabBatchScriptRequest, EnvironmentProbeReport,
};
use t2a_types::{ConversionOptions, RendererMode, SourceInputKind, UnbakeableTermKind};

use crate::error::ApiError;
use crate::server::AppState;

#[derive(Debug, Deserialize)]
pub struct HealthQuery {
    #[serde(default)]
    pub refresh: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub environment: EnvironmentProbeReport,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixtureListItem {
    pub id: String,
    pub title: String,
    pub file_name: String,
    pub expected_renderer_mode: RendererMode,
    pub expected_source_kind: SourceInputKind,
    pub expects_canvas_wrap: bool,
    pub expected_unbakeable_terms: Vec<UnbakeableTermKind>,
    pub description: String,
    pub source_code: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixturesResponse {
    pub fixtures: Vec<FixtureListItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeRequest {
    pub source_code: String,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default)]
    pub entry_file: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeResponse {
    pub entry_file: String,
    pub source_hash: String,
    pub analysis: StaticCodeAnalysisResult,
    pub recommended_options: ConversionOptions,
}

pub async fn get_health(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HealthQuery>,
) -> Result<Json<HealthResponse>, ApiError> {
    if !query.refresh {
        if let Some(cached) = state.cached_probe.read().await.clone() {
            return Ok(Json(HealthResponse {
                status: "ok",
                version: env!("CARGO_PKG_VERSION"),
                environment: cached,
            }));
        }
    }
    let report = probe_environment(20_000).await;
    *state.cached_probe.write().await = Some(report.clone());
    Ok(Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        environment: report,
    }))
}

pub async fn get_fixtures() -> Result<Json<FixturesResponse>, ApiError> {
    let loaded = tokio::task::spawn_blocking(|| {
        let dir = resolve_fixtures_dir()?;
        discover_fixtures_in(&dir)
    })
    .await
    .map_err(|err| ApiError::internal(format!("fixtures discovery failed: {err}")))??;

    let fixtures = loaded
        .into_iter()
        .map(|item| FixtureListItem {
            id: item.descriptor.id,
            title: item.descriptor.title,
            file_name: item.descriptor.file_name,
            expected_renderer_mode: item.descriptor.expected_renderer_mode,
            expected_source_kind: item.descriptor.expected_source_kind,
            expects_canvas_wrap: item.descriptor.expects_canvas_wrap,
            expected_unbakeable_terms: item.descriptor.expected_unbakeable_terms,
            description: item.descriptor.description,
            source_code: item.source,
        })
        .collect();
    Ok(Json(FixturesResponse { fixtures }))
}

pub async fn post_analyze(
    Json(body): Json<AnalyzeRequest>,
) -> Result<Json<AnalyzeResponse>, ApiError> {
    if body.source_code.trim().is_empty() {
        return Err(ApiError::bad_request("sourceCode must not be empty"));
    }
    let raw_name = body.file_name.as_deref().or(body.entry_file.as_deref());
    let entry_file = sanitize_entry_file_name(raw_name);
    let analysis = analyze_code_capabilities(&body.source_code, &entry_file)?;
    let source_hash = hash_source_code(&body.source_code, &entry_file)?;
    let recommended_options = build_recommended_options(&analysis);
    Ok(Json(AnalyzeResponse {
        entry_file,
        source_hash,
        analysis,
        recommended_options,
    }))
}

pub async fn post_colab_batch_script(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ColabBatchScriptRequest>,
) -> Result<Json<ColabBatchScriptOutput>, ApiError> {
    let out = state.colab.generate_batch_script(&body)?;
    Ok(Json(out))
}
