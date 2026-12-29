use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use t2a_ir::{transpile_to_browser_esm, TranspileOptions, TranspileResult};
use t2a_types::{
    BlockedRequestRecord, EntryCodeShape, GpuAdapterInfo, HostGpuProbeResult, MountUserCodeResult,
    PrepareBakeGroupsPayload, RawBakedAovBuffers, RawBakedAovMeta, RawSceneExtract, RendererMode,
    SandboxConsoleEntry, SandboxSceneSummary, StudioFilterOverrides, T2aError, T2aResult,
};

use crate::bake::{
    bake_material_raw_aov_on_page, dispose_bake_groups_on_page, prepare_bake_groups_on_page,
};
use crate::capture::{
    capture_glb_on_page, capture_live_on_page, CaptureViewsOptions, CapturedViewFiles,
};
use crate::{page::SandboxPage, server_assets::sanitize_user_rel_path};

#[path = "session_motion.rs"]
mod motion;

#[derive(Debug, Clone, PartialEq)]
pub struct SandboxLaunchOptions {
    pub width: u32,
    pub height: u32,
    pub renderer_mode: Option<RendererMode>,
    pub freeze_time_sec: f64,
    pub freeze_frame_index: u32,
    pub seed: i64,
    pub settle_frames: u32,
    pub quiet_window_ms: u32,
    pub timeout_ms: u64,
    pub studio_filter_overrides: Option<StudioFilterOverrides>,
    pub allow_unpinned_imports: bool,
    pub extra_files: BTreeMap<String, String>,
    pub local_assets: Option<PathBuf>,
}

impl Default for SandboxLaunchOptions {
    fn default() -> Self {
        Self {
            width: 512,
            height: 512,
            renderer_mode: None,
            freeze_time_sec: 0.0,
            freeze_frame_index: 0,
            seed: 1337,
            settle_frames: 3,
            quiet_window_ms: 60,
            timeout_ms: 30_000,
            studio_filter_overrides: None,
            allow_unpinned_imports: false,
            extra_files: BTreeMap::new(),
            local_assets: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractSceneOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_node_ids: Option<Vec<String>>,
    pub crease_angle_deg: f32,
    pub surface_motion: bool,
    pub target_requires_unpacked_instances: bool,
    pub expand_all_instances: bool,
    pub preserve_instancing: bool,
    #[serde(skip_serializing)]
    pub timeout_ms: u64,
}

impl Default for ExtractSceneOptions {
    fn default() -> Self {
        Self {
            asset_node_ids: None,
            crease_angle_deg: 40.0,
            surface_motion: false,
            target_requires_unpacked_instances: false,
            expand_all_instances: false,
            preserve_instancing: false,
            timeout_ms: 60_000,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BridgeMountPayload {
    width: u32,
    height: u32,
    renderer_mode: RendererMode,
    entry_shape: EntryCodeShape,
    uses_webgpu_tsl: bool,
    freeze_time_sec: f64,
    freeze_frame_index: u32,
    seed: i64,
    settle_frames: u32,
    quiet_window_ms: u32,
    timeout_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    studio_filter_overrides: Option<StudioFilterOverrides>,
}

pub async fn probe_browser_gpu_detailed(timeout_ms: u64) -> T2aResult<HostGpuProbeResult> {
    let effective_ms = timeout_ms.max(5_000);
    let page = SandboxPage::boot(64, 64, effective_ms, HashMap::new()).await?;
    let res: T2aResult<HostGpuProbeResult> = page
        .cdp
        .evaluate_json(
            "globalThis.__T2A_RUST_BRIDGE__.probeGpu()",
            Duration::from_millis(effective_ms),
        )
        .await;
    page.close().await;
    res
}

pub async fn probe_browser_gpu(timeout_ms: u64) -> T2aResult<GpuAdapterInfo> {
    probe_browser_gpu_detailed(timeout_ms)
        .await
        .map(|probe| probe.adapter)
}

fn merge_unique_strings(target: &mut Vec<String>, extra: Vec<String>) {
    for item in extra {
        if !target.contains(&item) {
            target.push(item);
        }
    }
}

struct LaunchModules {
    transpile: TranspileResult,
    entry_rel: String,
    user_files: HashMap<String, String>,
    renderer_mode: RendererMode,
}

fn prepare_modules(
    source_code: &str,
    file_name: &str,
    opts: &SandboxLaunchOptions,
) -> T2aResult<LaunchModules> {
    let transpile = transpile_to_browser_esm(
        source_code,
        &TranspileOptions {
            entry_file: file_name.to_string(),
            allow_unpinned_imports: opts.allow_unpinned_imports,
        },
    )?;
    let mut uses_webgpu_tsl = transpile.analysis.features.has_web_gpu_tsl;
    let mut user_files: HashMap<String, String> = HashMap::new();
    let entry_rel = if opts.extra_files.is_empty() {
        "module.js".to_string()
    } else {
        sanitize_user_rel_path(file_name).unwrap_or_else(|| "module.js".to_string())
    };
    user_files.insert("module.js".to_string(), transpile.code.clone());
    user_files.insert(entry_rel.clone(), transpile.code.clone());
    for (rel_path, extra_src) in &opts.extra_files {
        let Some(clean_rel) = sanitize_user_rel_path(rel_path) else {
            continue;
        };
        if clean_rel == entry_rel {
            return Err(T2aError::Validation(format!(
                "extra module '{rel_path}' conflicts with entry '{entry_rel}'"
            )));
        }
        let extra_tx = transpile_to_browser_esm(
            extra_src,
            &TranspileOptions {
                entry_file: clean_rel.clone(),
                allow_unpinned_imports: opts.allow_unpinned_imports,
            },
        )?;
        uses_webgpu_tsl |= extra_tx.analysis.features.has_web_gpu_tsl;
        user_files.insert(clean_rel, extra_tx.code);
    }

    let renderer_mode = if uses_webgpu_tsl {
        RendererMode::WebgpuTsl
    } else {
        opts.renderer_mode
            .unwrap_or(transpile.analysis.renderer_mode)
    };
    Ok(LaunchModules {
        transpile,
        entry_rel,
        user_files,
        renderer_mode,
    })
}

#[derive(Default)]
struct BakeState {
    upload_prefix: Option<String>,
    material_ids: Vec<String>,
}

impl BakeState {
    fn invalidate(&mut self) -> Option<String> {
        self.material_ids.clear();
        self.upload_prefix.take()
    }
}

pub struct SandboxSession {
    page: SandboxPage,
    transpile: TranspileResult,
    pub summary: SandboxSceneSummary,
    pub gpu_adapter: HostGpuProbeResult,
    pub console_errors: Vec<String>,
    pub blocked_requests: Vec<BlockedRequestRecord>,
    bake: BakeState,
    default_timeout_ms: u64,
}

impl SandboxSession {
    pub async fn launch(
        source_code: &str,
        file_name: &str,
        opts: &SandboxLaunchOptions,
    ) -> T2aResult<Self> {
        let LaunchModules {
            transpile,
            entry_rel,
            user_files,
            renderer_mode,
        } = prepare_modules(source_code, file_name, opts)?;
        let page = SandboxPage::boot(opts.width, opts.height, opts.timeout_ms, user_files).await?;
        if let Some(dir) = &opts.local_assets {
            if let Err(err) = page.server.set_local_root(dir) {
                page.close().await;
                return Err(err);
            }
        }

        let mount_payload = BridgeMountPayload {
            width: opts.width,
            height: opts.height,
            renderer_mode,
            entry_shape: transpile.entry_shape,
            uses_webgpu_tsl: renderer_mode == RendererMode::WebgpuTsl,
            freeze_time_sec: opts.freeze_time_sec,
            freeze_frame_index: opts.freeze_frame_index,
            seed: opts.seed,
            settle_frames: opts.settle_frames,
            quiet_window_ms: opts.quiet_window_ms,
            timeout_ms: opts.timeout_ms,
            studio_filter_overrides: opts.studio_filter_overrides.clone(),
        };
        let payload_json = serde_json::to_string(&mount_payload)?;
        let entry_url_json = serde_json::to_string(&format!("/user/{entry_rel}"))?;
        let mount_expr = format!(
            "(async () => {{ \
                const opts = {payload_json}; \
                const entryUrl = {entry_url_json}; \
                if (globalThis.__T2A_IMPORT_MAP_READY__) {{ \
                    opts.moduleUrl = entryUrl; \
                    return globalThis.__T2A_RUST_BRIDGE__.mountUserCode('', opts); \
                }} \
                const res = await fetch(entryUrl); \
                if (!res.ok) throw new Error('Failed to load ' + entryUrl + ': ' + res.status); \
                const code = await res.text(); \
                return globalThis.__T2A_RUST_BRIDGE__.mountUserCode(code, opts); \
            }})()"
        );

        let mount_res: T2aResult<MountUserCodeResult> = page
            .cdp
            .evaluate_json(
                &mount_expr,
                Duration::from_millis(opts.timeout_ms.saturating_add(10_000)),
            )
            .await;

        let mut mounted = match mount_res {
            Ok(m) => m,
            Err(err) => {
                page.close().await;
                return Err(err);
            }
        };

        let blocked = page.cdp.blocked_requests();
        mounted.summary.blocked_requests = blocked.clone();
        let cdp_errors = page.cdp.console_errors();
        merge_unique_strings(&mut mounted.summary.console_errors, cdp_errors.clone());
        merge_unique_strings(&mut mounted.console_errors, cdp_errors);
        let cdp_logs: Vec<SandboxConsoleEntry> = page.cdp.console_logs();
        for entry in cdp_logs {
            if !mounted.summary.console_logs.contains(&entry) {
                mounted.summary.console_logs.push(entry);
            }
        }

        Ok(Self {
            page,
            transpile,
            summary: mounted.summary,
            gpu_adapter: mounted.gpu_adapter,
            console_errors: mounted.console_errors,
            blocked_requests: blocked,
            bake: BakeState::default(),
            default_timeout_ms: opts.timeout_ms.max(30_000),
        })
    }

    pub fn transpile_result(&self) -> &TranspileResult {
        &self.transpile
    }

    pub fn bake_material_ids(&self) -> &[String] {
        &self.bake.material_ids
    }

    pub fn live_console_errors(&self) -> Vec<String> {
        let mut out = self.console_errors.clone();
        merge_unique_strings(&mut out, self.page.cdp.console_errors());
        out
    }

    pub fn live_blocked_requests(&self) -> Vec<BlockedRequestRecord> {
        self.page.cdp.blocked_requests()
    }

    pub async fn capture_live_views(
        &self,
        out_dir: &Path,
        opts: &CaptureViewsOptions,
    ) -> T2aResult<CapturedViewFiles> {
        capture_live_on_page(&self.page, out_dir, opts).await
    }

    pub async fn capture_glb_views(
        &self,
        glb_path: &Path,
        out_dir: &Path,
        opts: &CaptureViewsOptions,
    ) -> T2aResult<CapturedViewFiles> {
        let glb_bytes = tokio::fs::read(glb_path).await?;
        capture_glb_on_page(&self.page, glb_bytes, out_dir, opts).await
    }

    pub async fn extract_raw_scene(
        &self,
        opts: &ExtractSceneOptions,
    ) -> T2aResult<RawSceneExtract> {
        let opts_json = serde_json::to_string(opts)?;
        let expr = format!("globalThis.__T2A_RUST_BRIDGE__.extractRawScene({opts_json})");
        self.page
            .cdp
            .evaluate_json(&expr, Duration::from_millis(opts.timeout_ms.max(15_000)))
            .await
    }

    pub async fn prepare_bake_groups(
        &mut self,
        payload: &PrepareBakeGroupsPayload,
    ) -> T2aResult<usize> {
        if let Some(prev) = self.bake.invalidate() {
            self.page.server.clear_uploads_with_prefix(&prev);
        }
        let (batch_token, resp) =
            prepare_bake_groups_on_page(&self.page, payload, self.default_timeout_ms).await?;
        self.bake.upload_prefix = Some(batch_token);
        self.bake.material_ids = resp.material_ids;
        Ok(resp.group_count)
    }

    pub async fn bake_material_raw_aov(
        &self,
        index: usize,
    ) -> T2aResult<(RawBakedAovMeta, RawBakedAovBuffers)> {
        let prefix = self.bake.upload_prefix.as_deref().ok_or_else(|| {
            T2aError::Sandbox(
                "prepare_bake_groups must be called before bake_material_raw_aov".to_string(),
            )
        })?;
        bake_material_raw_aov_on_page(&self.page, prefix, index, self.default_timeout_ms).await
    }

    pub async fn dispose_bake_groups(&mut self) -> T2aResult<()> {
        if let Some(prev) = self.bake.invalidate() {
            self.page.server.clear_uploads_with_prefix(&prev);
        }
        dispose_bake_groups_on_page(&self.page).await
    }

    pub async fn close(self) -> T2aResult<()> {
        self.page.close().await;
        Ok(())
    }
}

#[cfg(test)]
mod audit_sandbox;
