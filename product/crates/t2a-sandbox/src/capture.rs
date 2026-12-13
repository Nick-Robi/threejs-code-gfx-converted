use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use t2a_types::{Box3Bounds, CapturePassKind, CaptureViewsResponse, T2aError, T2aResult};

use crate::page::SandboxPage;
use crate::server::LoopbackServer;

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

fn register_split_glb_assets(
    server: &LoopbackServer,
    glb_bytes: Vec<u8>,
    prefix: &str,
) -> (String, Vec<String>) {
    if let Some((stripped_glb, images)) = try_split_glb_images(&glb_bytes, prefix) {
        let mut keys = Vec::with_capacity(images.len() + 1);
        let mut urls_by_key = HashMap::with_capacity(images.len());
        for (key, mime, data) in images {
            let url = server.register_asset(key.clone(), data, &mime);
            urls_by_key.insert(key.clone(), url);
            keys.push(key);
        }
        if let Some(final_glb) = rewrite_glb_image_uris(&stripped_glb, &urls_by_key) {
            let main_key = format!("{prefix}.glb");
            let main_url = server.register_asset(main_key.clone(), final_glb, "model/gltf-binary");
            keys.push(main_key);
            return (main_url, keys);
        }
        for k in &keys {
            server.remove_asset(k);
        }
    }
    let main_key = format!("{prefix}.glb");
    let main_url = server.register_asset(main_key.clone(), glb_bytes, "model/gltf-binary");
    (main_url, vec![main_key])
}

fn try_split_glb_images(
    glb: &[u8],
    prefix: &str,
) -> Option<(serde_json::Value, Vec<(String, String, Vec<u8>)>)> {
    if glb.len() < 28 || &glb[0..4] != b"glTF" || u32::from_le_bytes(glb[4..8].try_into().ok()?) != 2 {
        return None;
    }
    let json_len = u32::from_le_bytes(glb[12..16].try_into().ok()?) as usize;
    if &glb[16..20] != b"JSON" || 20 + json_len + 8 > glb.len() {
        return None;
    }
    let c1 = 20 + json_len;
    let bin_len = u32::from_le_bytes(glb[c1..c1 + 4].try_into().ok()?) as usize;
    if &glb[c1 + 4..c1 + 8] != b"BIN\0" || c1 + 8 + bin_len > glb.len() {
        return None;
    }
    let bin = &glb[c1 + 8..c1 + 8 + bin_len];
    let mut root: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).ok()?;
    let used_by_acc: HashSet<usize> = root
        .get("accessors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("bufferView").and_then(|x| x.as_u64()).map(|n| n as usize))
                .collect()
        })
        .unwrap_or_default();
    let bvs_snapshot = root.get("bufferViews")?.as_array()?.clone();
    let mut img_bvs = HashSet::new();
    let mut extracted = Vec::new();
    {
        let imgs = root.get_mut("images")?.as_array_mut()?;
        for (idx, img) in imgs.iter_mut().enumerate() {
            let Some(bv_idx) = img.get("bufferView").and_then(|x| x.as_u64()).map(|n| n as usize) else {
                continue;
            };
            if used_by_acc.contains(&bv_idx) || bv_idx >= bvs_snapshot.len() {
                continue;
            }
            let bv = &bvs_snapshot[bv_idx];
            let off = bv.get("byteOffset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let len = bv.get("byteLength").and_then(|x| x.as_u64())? as usize;
            if off + len > bin.len() {
                return None;
            }
            let mime = img.get("mimeType").and_then(|x| x.as_str()).unwrap_or("image/png").to_string();
            let ext = if mime.contains("webp") { "webp" } else if mime.contains("jpeg") { "jpg" } else { "png" };
            let key = format!("{prefix}-img-{idx}.{ext}");
            extracted.push((key.clone(), mime, bin[off..off + len].to_vec()));
            img_bvs.insert(bv_idx);
            if let Some(obj) = img.as_object_mut() {
                obj.remove("bufferView");
                obj.insert("uri".to_string(), serde_json::Value::String(format!("__t2a_key__:{key}")));
            }
        }
    }
    if extracted.is_empty() {
        return None;
    }
    let mut new_bin = Vec::new();
    if let Some(bvs) = root.get_mut("bufferViews").and_then(|v| v.as_array_mut()) {
        for (idx, bv) in bvs.iter_mut().enumerate() {
            let Some(obj) = bv.as_object_mut() else { continue };
            if img_bvs.contains(&idx) {
                obj.insert("byteOffset".to_string(), serde_json::json!(0));
                obj.insert("byteLength".to_string(), serde_json::json!(0));
                continue;
            }
            let off = obj.get("byteOffset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let len = obj.get("byteLength").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            if off + len > bin.len() {
                return None;
            }
            let pad = (4 - (new_bin.len() % 4)) % 4;
            new_bin.resize(new_bin.len() + pad, 0);
            let new_off = new_bin.len();
            new_bin.extend_from_slice(&bin[off..off + len]);
            obj.insert("byteOffset".to_string(), serde_json::json!(new_off));
        }
    }
    let bin_pad = (4 - (new_bin.len() % 4)) % 4;
    new_bin.resize(new_bin.len() + bin_pad, 0);
    if let Some(buf0) = root.get_mut("buffers").and_then(|v| v.as_array_mut()).and_then(|a| a.get_mut(0)).and_then(|b| b.as_object_mut()) {
        buf0.insert("byteLength".to_string(), serde_json::json!(new_bin.len()));
    }
    root.as_object_mut()?.insert("__t2a_bin_b64".to_string(), serde_json::Value::String(BASE64_STANDARD.encode(&new_bin)));
    Some((root, extracted))
}

fn rewrite_glb_image_uris(
    template: &serde_json::Value,
    urls_by_key: &HashMap<String, String>,
) -> Option<Vec<u8>> {
    let mut root = template.clone();
    let bin_b64 = root.as_object_mut()?.remove("__t2a_bin_b64")?.as_str()?.to_string();
    let bin = BASE64_STANDARD.decode(bin_b64).ok()?;
    if let Some(imgs) = root.get_mut("images").and_then(|v| v.as_array_mut()) {
        for img in imgs {
            if let Some(uri) = img.get("uri").and_then(|u| u.as_str()).and_then(|s| s.strip_prefix("__t2a_key__:")) {
                let url = urls_by_key.get(uri)?.clone();
                img.as_object_mut()?.insert("uri".to_string(), serde_json::Value::String(url));
            }
        }
    }
    let mut json_bytes = serde_json::to_vec(&root).ok()?;
    let json_pad = (4 - (json_bytes.len() % 4)) % 4;
    json_bytes.resize(json_bytes.len() + json_pad, b' ');
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Some(out)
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
