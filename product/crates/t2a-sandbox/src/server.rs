use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use t2a_types::{T2aError, T2aResult};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::server_assets::{
    load_sandbox_bundles, lookup_user_module, resolve_local_file, sanitize_user_rel_path,
    SANDBOX_HTML,
};

pub use crate::server_assets::resolve_sandbox_assets_dir;

const MAX_UPLOAD_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone)]
struct StoredAsset {
    bytes: Arc<Vec<u8>>,
    content_type: String,
}

struct ServerState {
    vendor_js: Arc<Vec<u8>>,
    runtime_js: Arc<Vec<u8>>,
    basis_js: Option<Arc<Vec<u8>>>,
    basis_wasm: Option<Arc<Vec<u8>>>,
    user_modules: RwLock<HashMap<String, String>>,
    assets: RwLock<HashMap<String, StoredAsset>>,
    uploads: RwLock<HashMap<String, Vec<u8>>>,
    local_root: RwLock<Option<PathBuf>>,
}

pub struct LoopbackServer {
    port: u16,
    state: Arc<ServerState>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    server_task: JoinHandle<()>,
}

fn bytes_response(bytes: Vec<u8>, content_type: &str, no_store: bool) -> Response {
    let mut res = (StatusCode::OK, bytes).into_response();
    let headers = res.headers_mut();
    if let Ok(ct) = HeaderValue::from_str(content_type) {
        headers.insert(header::CONTENT_TYPE, ct);
    }
    if no_store {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

async fn handle_index() -> Response {
    bytes_response(
        SANDBOX_HTML.as_bytes().to_vec(),
        "text/html; charset=utf-8",
        true,
    )
}

async fn handle_favicon() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn handle_vendor(State(state): State<Arc<ServerState>>) -> Response {
    bytes_response(
        (*state.vendor_js).clone(),
        "application/javascript; charset=utf-8",
        false,
    )
}

async fn handle_runtime(State(state): State<Arc<ServerState>>) -> Response {
    bytes_response(
        (*state.runtime_js).clone(),
        "application/javascript; charset=utf-8",
        false,
    )
}

async fn handle_basis_js(State(state): State<Arc<ServerState>>) -> Response {
    match &state.basis_js {
        Some(bytes) => bytes_response(
            (**bytes).clone(),
            "application/javascript; charset=utf-8",
            false,
        ),
        None => (StatusCode::NOT_FOUND, "basis_transcoder.js not found").into_response(),
    }
}

async fn handle_basis_wasm(State(state): State<Arc<ServerState>>) -> Response {
    match &state.basis_wasm {
        Some(bytes) => bytes_response((**bytes).clone(), "application/wasm", false),
        None => (StatusCode::NOT_FOUND, "basis_transcoder.wasm not found").into_response(),
    }
}

async fn handle_user_path(
    State(state): State<Arc<ServerState>>,
    AxumPath(path): AxumPath<String>,
) -> Response {
    let Some(rel) = sanitize_user_rel_path(&path) else {
        return (StatusCode::BAD_REQUEST, "invalid user module path").into_response();
    };
    let guard = state
        .user_modules
        .read()
        .unwrap_or_else(|e| e.into_inner());
    match lookup_user_module(&guard, &rel) {
        Some(code) => bytes_response(code.into_bytes(), "application/javascript; charset=utf-8", true),
        None => (StatusCode::NOT_FOUND, "user module not found").into_response(),
    }
}

async fn handle_asset(
    State(state): State<Arc<ServerState>>,
    AxumPath(key): AxumPath<String>,
) -> Response {
    let normalized = key.trim_start_matches('/');
    let asset = state
        .assets
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(normalized)
        .cloned();
    match asset {
        Some(item) => bytes_response((*item.bytes).clone(), &item.content_type, true),
        None => (StatusCode::NOT_FOUND, "asset not found").into_response(),
    }
}

async fn handle_local(
    State(state): State<Arc<ServerState>>,
    AxumPath(path): AxumPath<String>,
) -> Response {
    let root = state
        .local_root
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some((file, content_type)) = root.and_then(|dir| resolve_local_file(&dir, &path)) else {
        return (StatusCode::NOT_FOUND, "local asset not found").into_response();
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => bytes_response(bytes, content_type, true),
        Err(_) => (StatusCode::NOT_FOUND, "local asset not found").into_response(),
    }
}

async fn handle_upload(
    State(state): State<Arc<ServerState>>,
    AxumPath(token): AxumPath<String>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let key = token.trim_start_matches('/').to_string();
    let append = headers
        .get("x-t2a-upload-append")
        .and_then(|v| v.to_str().ok())
        == Some("1");
    let mut guard = state
        .uploads
        .write()
        .unwrap_or_else(|e| e.into_inner());
    if append {
        guard.entry(key).or_default().extend_from_slice(&body);
    } else {
        guard.insert(key, body.to_vec());
    }
    StatusCode::OK
}

impl LoopbackServer {
    pub async fn start() -> T2aResult<Self> {
        let bundles = load_sandbox_bundles()?;
        let state = Arc::new(ServerState {
            vendor_js: Arc::clone(&bundles.vendor_js),
            runtime_js: Arc::clone(&bundles.runtime_js),
            basis_js: bundles.basis_js.as_ref().map(Arc::clone),
            basis_wasm: bundles.basis_wasm.as_ref().map(Arc::clone),
            user_modules: RwLock::new(HashMap::new()),
            assets: RwLock::new(HashMap::new()),
            uploads: RwLock::new(HashMap::new()),
            local_root: RwLock::new(None),
        });

        let app = Router::new()
            .route("/", get(handle_index))
            .route("/favicon.ico", get(handle_favicon))
            .route("/vendor.min.js", get(handle_vendor))
            .route("/runtime.min.js", get(handle_runtime))
            .route("/basis/basis_transcoder.js", get(handle_basis_js))
            .route("/basis/basis_transcoder.wasm", get(handle_basis_wasm))
            .route("/user/{*path}", get(handle_user_path))
            .route("/assets/{*key}", get(handle_asset))
            .route("/local/{*path}", get(handle_local))
            .route(
                "/upload/{*token}",
                post(handle_upload).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES)),
            )
            .with_state(Arc::clone(&state));

        let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        let listener = TcpListener::bind(bind_addr).await?;
        let port = listener.local_addr()?.port();
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        Ok(Self {
            port,
            state,
            shutdown_tx: Some(shutdown_tx),
            server_task,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn set_user_module(&self, js_code: String) {
        let mut guard = self
            .state
            .user_modules
            .write()
            .unwrap_or_else(|e| e.into_inner());
        guard.insert("module.js".to_string(), js_code);
    }

    pub fn set_user_files(&self, files: HashMap<String, String>) {
        let mut guard = self
            .state
            .user_modules
            .write()
            .unwrap_or_else(|e| e.into_inner());
        guard.clear();
        for (raw_path, code) in files {
            if let Some(clean) = sanitize_user_rel_path(&raw_path) {
                guard.insert(clean, code);
            }
        }
    }

    pub fn set_local_root(&self, dir: &Path) -> T2aResult<()> {
        let root = std::fs::canonicalize(dir)?;
        if !root.is_dir() {
            return Err(T2aError::Validation(format!(
                "local asset root '{}' is not a directory",
                dir.display()
            )));
        }
        *self
            .state
            .local_root
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(root);
        Ok(())
    }

    pub fn register_asset(
        &self,
        key: impl Into<String>,
        bytes: Vec<u8>,
        content_type: impl Into<String>,
    ) -> String {
        let normalized = key.into().trim_start_matches('/').to_string();
        self.state
            .assets
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                normalized.clone(),
                StoredAsset {
                    bytes: Arc::new(bytes),
                    content_type: content_type.into(),
                },
            );
        format!("{}/assets/{normalized}", self.base_url())
    }

    pub fn remove_asset(&self, key: &str) {
        let normalized = key.trim_start_matches('/');
        self.state
            .assets
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(normalized);
    }

    pub fn take_upload(&self, token: &str) -> Option<Vec<u8>> {
        let normalized = token.trim_start_matches('/');
        self.state
            .uploads
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(normalized)
    }

    pub fn clear_uploads_with_prefix(&self, prefix: &str) {
        let normalized = prefix.trim_start_matches('/');
        let mut guard = self
            .state
            .uploads
            .write()
            .unwrap_or_else(|e| e.into_inner());
        guard.retain(|k, _| !k.starts_with(normalized));
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        self.server_task.abort();
    }
}
