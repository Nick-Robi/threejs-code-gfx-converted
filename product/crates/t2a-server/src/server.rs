use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use t2a_runtime::{ColabOffloadAdapter, EnvironmentProbeReport, JobManager, JobManagerConfig};
use t2a_types::{T2aError, T2aResult};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio::task::JoinHandle;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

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
        })
    }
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
    Ok(RunningServer {
        addr,
        state,
        handle,
    })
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
    axum::serve(listener, router)
        .await
        .map_err(T2aError::Io)
}
