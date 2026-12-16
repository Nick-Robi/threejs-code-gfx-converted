use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;
use t2a_runtime::{ColabOffloadAdapter, EnvironmentProbeReport, JobManager, JobManagerConfig};
use t2a_types::{T2aError, T2aResult};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio::task::JoinHandle;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::error::ApiError;
use crate::mcp_bridge::{
    BridgeCommandRequest, BridgeCommandResponse, BridgePermission, BridgeRole,
    BridgeStatusResponse, McpBridge, PairRequest,
};
use crate::routes_jobs::{
    cancel_job, fallback_route, get_job, get_job_artifact, get_job_events, list_jobs, post_jobs,
};
use crate::routes_misc::{get_fixtures, get_health, post_analyze, post_colab_batch_script};

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub data_dir: PathBuf,
    pub enable_blender: bool,
    pub capture_width: u32,
    pub capture_height: u32,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 4170,
            data_dir: PathBuf::from(".t2a-data"),
            enable_blender: true,
            capture_width: 512,
            capture_height: 512,
        }
    }
}

pub struct AppState {
    pub jobs: JobManager,
    pub colab: ColabOffloadAdapter,
    pub cached_probe: RwLock<Option<EnvironmentProbeReport>>,
    pub mcp_bridge: McpBridge,
}

impl AppState {
    pub fn from_config(config: &ServerConfig) -> T2aResult<Self> {
        let mut jm_cfg = JobManagerConfig::from_data_dir(&config.data_dir);
        jm_cfg.enable_blender = config.enable_blender;
        jm_cfg.capture_width = config.capture_width;
        jm_cfg.capture_height = config.capture_height;
        let jobs = JobManager::new(jm_cfg)?;
        Ok(Self {
            jobs,
            colab: ColabOffloadAdapter::default(),
            cached_probe: RwLock::new(None),
            mcp_bridge: McpBridge::new(),
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpMcpPairRequest {
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub role: Option<BridgeRole>,
    #[serde(default)]
    pub nonce: Option<String>,
    #[serde(default)]
    pub proof_hex: Option<String>,
    #[serde(default)]
    pub permission: Option<BridgePermission>,
    #[serde(default)]
    pub busy: Option<bool>,
}

pub async fn get_mcp_status(State(state): State<Arc<AppState>>) -> Json<BridgeStatusResponse> {
    Json(state.mcp_bridge.status())
}

pub async fn post_mcp_pair(
    State(state): State<Arc<AppState>>,
    Json(body): Json<HttpMcpPairRequest>,
) -> Result<Json<Value>, ApiError> {
    let action = body.action.as_deref().unwrap_or(if body.proof_hex.is_some() { "pair" } else { "start" });
    match action {
        "start" => {
            let challenge = state.mcp_bridge.start_pairing(body.permission.unwrap_or(BridgePermission::Inspect));
            Ok(Json(serde_json::to_value(challenge).unwrap_or(Value::Null)))
        }
        "pair" => {
            let nonce = body.nonce.ok_or_else(|| ApiError::bad_request("nonce is required"))?;
            let proof_hex = body.proof_hex.ok_or_else(|| ApiError::bad_request("proofHex is required"))?;
            let res = state.mcp_bridge.pair(PairRequest { role: body.role.unwrap_or(BridgeRole::Bridge), nonce, proof_hex })?;
            Ok(Json(serde_json::to_value(res).unwrap_or(Value::Null)))
        }
        "set_permission" => {
            let perm = body.permission.ok_or_else(|| ApiError::bad_request("permission is required"))?;
            Ok(Json(serde_json::to_value(state.mcp_bridge.set_permission(perm)).unwrap_or(Value::Null)))
        }
        "set_busy" => {
            let busy = body.busy.ok_or_else(|| ApiError::bad_request("busy is required"))?;
            Ok(Json(serde_json::to_value(state.mcp_bridge.set_studio_busy(busy)).unwrap_or(Value::Null)))
        }
        other => Err(ApiError::bad_request(format!("unsupported pair action '{other}'"))),
    }
}

pub async fn post_mcp_command(
    State(state): State<Arc<AppState>>,
    Json(body): Json<BridgeCommandRequest>,
) -> Result<Json<BridgeCommandResponse>, ApiError> {
    Ok(Json(state.mcp_bridge.execute_command(body).await?))
}

pub async fn post_mcp_disconnect(State(state): State<Arc<AppState>>) -> Json<BridgeStatusResponse> {
    Json(state.mcp_bridge.disconnect())
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/api/health", get(get_health))
        .route("/api/fixtures", get(get_fixtures))
        .route("/api/analyze", post(post_analyze))
        .route("/api/jobs", post(post_jobs).get(list_jobs))
        .route("/api/jobs/{id}", get(get_job))
        .route("/api/jobs/{id}/events", get(get_job_events))
        .route("/api/jobs/{id}/artifacts/{*path}", get(get_job_artifact))
        .route("/api/jobs/{id}/cancel", post(cancel_job))
        .route("/api/colab/batch-script", post(post_colab_batch_script))
        .route("/api/mcp/status", get(get_mcp_status))
        .route("/api/mcp/pair", post(post_mcp_pair))
        .route("/api/mcp/command", post(post_mcp_command))
        .route("/api/mcp/disconnect", post(post_mcp_disconnect))
        .fallback(fallback_route)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

pub struct RunningServer {
    pub addr: SocketAddr,
    pub state: Arc<AppState>,
    handle: JoinHandle<Result<(), std::io::Error>>,
}

impl RunningServer {
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn shutdown(self) {
        self.handle.abort();
    }
}

pub async fn start_server(config: ServerConfig) -> T2aResult<RunningServer> {
    let state = Arc::new(AppState::from_config(&config)?);
    let router = build_router(Arc::clone(&state));
    let bind_addr = format!("{}:{}", config.host, config.port);
    let listener = TcpListener::bind(&bind_addr)
        .await
        .map_err(|err| T2aError::Storage(format!("failed to bind {bind_addr}: {err}")))?;
    let addr = listener.local_addr()?;
    let handle = tokio::spawn(async move { axum::serve(listener, router).await });
    Ok(RunningServer { addr, state, handle })
}

pub async fn serve(config: ServerConfig) -> T2aResult<()> {
    let state = Arc::new(AppState::from_config(&config)?);
    let router = build_router(state);
    let bind_addr = format!("{}:{}", config.host, config.port);
    let listener = TcpListener::bind(&bind_addr)
        .await
        .map_err(|err| T2aError::Storage(format!("failed to bind {bind_addr}: {err}")))?;
    let addr = listener.local_addr()?;
    tracing::info!("t2a-server listening on http://{addr}");
    axum::serve(listener, router).await.map_err(T2aError::Io)
}
