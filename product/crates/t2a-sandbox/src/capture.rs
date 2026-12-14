use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use t2a_types::{Box3Bounds, CapturePassKind, CaptureViewsResponse, T2aError, T2aResult};

use crate::glb_split::register_split_glb_assets;
use crate::page::SandboxPage;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
static GLB_ASSET_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureViewsOptions {
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passes: Option<Vec<CapturePassKind>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_hex: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_node_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude_node_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framing_bounds: Option<Box3Bounds>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub use_web_gpu: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disable_synthetic_ao: bool,
    #[serde(skip_serializing)]
    pub timeout_ms: u64,
}

impl Default for CaptureViewsOptions {
    fn default() -> Self {
        Self {
            width: 512,
            height: 512,
            passes: None,
            background_hex: None,
            include_node_ids: None,
            exclude_node_ids: None,
            framing_bounds: None,
            use_web_gpu: false,
            disable_synthetic_ao: false,
            timeout_ms: 90_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CapturedViewFiles {
    pub width: u32,
    pub height: u32,
    pub asset_bounds: Box3Bounds,
    pub files_by_pass: BTreeMap<CapturePassKind, Vec<PathBuf>>,
}

pub fn pass_dir_name(pass: CapturePassKind) -> &'static str {
    match pass {
        CapturePassKind::Lit => "lit",
        CapturePassKind::Alpha => "alpha",
        CapturePassKind::Albedo => "albedo",
        CapturePassKind::Normal => "normal",
    }
}

fn decode_png_data_url(data_url: &str) -> T2aResult<Vec<u8>> {
    let (_, b64) = data_url.split_once(";base64,").ok_or_else(|| {
        T2aError::Sandbox("captured view frame is not a base64 PNG data URL".to_string())
    })?;
    let bytes = BASE64_STANDARD
        .decode(b64.trim())
        .map_err(|err| T2aError::Sandbox(format!("failed to base64-decode PNG frame: {err}")))?;
    if bytes.len() < PNG_MAGIC.len() || &bytes[..8] != PNG_MAGIC {
        return Err(T2aError::Sandbox(
            "decoded capture frame does not have valid PNG magic bytes".to_string(),
        ));
    }
    Ok(bytes)
}

fn safe_frame_file_name(raw: &str) -> T2aResult<&str> {
    let name = raw.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(T2aError::Sandbox(format!(
            "unsafe captured frame file name: {raw}"
        )));
    }
    Ok(name)
}

pub(crate) async fn write_captured_views(
    response: CaptureViewsResponse,
    out_dir: &Path,
) -> T2aResult<CapturedViewFiles> {
    tokio::fs::create_dir_all(out_dir).await?;
    let mut files_by_pass: BTreeMap<CapturePassKind, Vec<PathBuf>> = BTreeMap::new();

    for (pass, frames) in response.images_by_pass {
        let pass_dir = out_dir.join(pass_dir_name(pass));
        tokio::fs::create_dir_all(&pass_dir).await?;
        let mut paths = Vec::with_capacity(frames.len());
        for frame in frames {
            let file_name = safe_frame_file_name(&frame.file_name)?;
            let png_bytes = decode_png_data_url(&frame.data_url)?;
            let target_path = pass_dir.join(file_name);
            tokio::fs::write(&target_path, png_bytes).await?;
            paths.push(target_path);
        }
        files_by_pass.insert(pass, paths);
    }

    Ok(CapturedViewFiles {
        width: response.width,
        height: response.height,
        asset_bounds: response.asset_bounds,
        files_by_pass,
    })
}

pub(crate) async fn capture_live_on_page(
    page: &SandboxPage,
    out_dir: &Path,
    opts: &CaptureViewsOptions,
) -> T2aResult<CapturedViewFiles> {
    let opts_json = serde_json::to_string(opts)?;
    let expr = format!("globalThis.__T2A_RUST_BRIDGE__.captureLiveViews({opts_json})");
    let response: CaptureViewsResponse = page
        .cdp
        .evaluate_json(&expr, Duration::from_millis(opts.timeout_ms.max(10_000)))
        .await?;
    write_captured_views(response, out_dir).await
}

pub(crate) async fn capture_glb_on_page(
    page: &SandboxPage,
    glb_bytes: Vec<u8>,
    out_dir: &Path,
    opts: &CaptureViewsOptions,
) -> T2aResult<CapturedViewFiles> {
    if glb_bytes.is_empty() {
        return Err(T2aError::Validation(
            "GLB payload for view capture must not be empty".to_string(),
        ));
    }
    let prefix = format!(
        "capture-{}",
        GLB_ASSET_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let (url, asset_keys) = register_split_glb_assets(&page.server, glb_bytes, &prefix);
    let url_json = serde_json::to_string(&url)?;
    let opts_json = serde_json::to_string(opts)?;
    let expr = format!("globalThis.__T2A_RUST_BRIDGE__.captureGlbViews({url_json}, {opts_json})");
    let eval_res: T2aResult<CaptureViewsResponse> = page
        .cdp
        .evaluate_json(&expr, Duration::from_millis(opts.timeout_ms.max(10_000)))
        .await;
    for k in &asset_keys {
        page.server.remove_asset(k);
    }
    let response = eval_res?;
    write_captured_views(response, out_dir).await
}

pub async fn capture_glb_views(
    glb_path: &Path,
    out_dir: &Path,
    opts: &CaptureViewsOptions,
) -> T2aResult<CapturedViewFiles> {
    let glb_bytes = tokio::fs::read(glb_path).await.map_err(|err| {
        T2aError::Sandbox(format!(
            "failed to read GLB for capture ({}): {err}",
            glb_path.display()
        ))
    })?;
    let page = SandboxPage::boot(opts.width, opts.height, opts.timeout_ms, HashMap::new()).await?;
    let res = capture_glb_on_page(&page, glb_bytes, out_dir, opts).await;
    page.close().await;
    res
}

pub async fn capture_glb_showcase_renders(
    glb_path: &Path,
    out_dir: &Path,
    resolution: u32,
    framing_bounds: Option<Box3Bounds>,
) -> T2aResult<Vec<PathBuf>> {
    let glb_bytes = tokio::fs::read(glb_path).await.map_err(|err| {
        T2aError::Sandbox(format!(
            "failed to read GLB for showcase render ({}): {err}",
            glb_path.display()
        ))
    })?;
    let dim = resolution.clamp(256, 4096);
    let page = SandboxPage::boot(dim, dim, 120_000, HashMap::new()).await?;
    let prefix = format!(
        "showcase-{}",
        GLB_ASSET_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let (url, asset_keys) = register_split_glb_assets(&page.server, glb_bytes, &prefix);
    let opts = CaptureViewsOptions {
        width: dim,
        height: dim,
        framing_bounds,
        timeout_ms: 120_000,
        ..CaptureViewsOptions::default()
    };
    let url_json = serde_json::to_string(&url)?;
    let opts_json = serde_json::to_string(&opts)?;
    let expr = format!(
        "globalThis.__T2A_RUST_BRIDGE__.captureShowcaseViews({url_json}, {opts_json})"
    );
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ShowcaseFrame {
        file_name: String,
        data_url: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ShowcaseCaptureResponse {
        images_by_pass: BTreeMap<CapturePassKind, Vec<ShowcaseFrame>>,
    }
    let eval_res: T2aResult<ShowcaseCaptureResponse> = page
        .cdp
        .evaluate_json(&expr, Duration::from_secs(120))
        .await;
    for k in &asset_keys {
        page.server.remove_asset(k);
    }
    page.close().await;
    let response = eval_res?;
    tokio::fs::create_dir_all(out_dir).await?;
    let mut written = Vec::new();
    if let Some(frames) = response.images_by_pass.get(&CapturePassKind::Lit) {
        for frame in frames {
            let file_name = safe_frame_file_name(&frame.file_name)?;
            let png_bytes = decode_png_data_url(&frame.data_url)?;
            let target = out_dir.join(file_name);
            tokio::fs::write(&target, png_bytes).await?;
            written.push(target);
        }
    }
    Ok(written)
}
