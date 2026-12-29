use std::path::Path;
use std::process::Command;

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use t2a_export::{discover_blender, discover_gltfpack};
use t2a_gpu::probe_wgpu_adapter;
use t2a_sandbox::{discover_chromium_binary, probe_browser_gpu_detailed};
use t2a_types::{GpuAdapterInfo, GpuBackendKind, HostGpuProbeResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentProbeReport {
    pub native_gpu: GpuAdapterInfo,
    pub browser_gpu: Option<HostGpuProbeResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_gpu_error: Option<String>,
    pub chromium_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chromium_path: Option<String>,
    pub gltfpack_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gltfpack_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gltfpack_version: Option<String>,
    pub blender_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blender_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blender_version: Option<String>,
    pub pure_rust_qa_available: bool,
    pub pure_rust_laplacian_available: bool,
    pub ready_for_local_conversion: bool,
    pub probed_at_iso: String,
}

fn capture_first_line(bin: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(bin).args(args).output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = if stdout.trim().is_empty() {
        stderr.as_ref()
    } else {
        stdout.as_ref()
    };
    combined
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

struct SyncToolProbe {
    native_device_ready: bool,
    native_gpu: GpuAdapterInfo,
    chromium_path: Option<String>,
    gltfpack_path: Option<String>,
    gltfpack_version: Option<String>,
    blender_path: Option<String>,
    blender_version: Option<String>,
}

fn probe_sync_tools() -> SyncToolProbe {
    let device = t2a_gpu::GpuContext::new_headless();
    let native_device_ready = device.is_ok();
    let native_gpu = device.map(|ctx| ctx.adapter_info).unwrap_or_else(|_| probe_wgpu_adapter());
    let chromium_path = discover_chromium_binary()
        .ok()
        .map(|p| p.to_string_lossy().to_string());
    let gltfpack = discover_gltfpack(None);
    let gltfpack_version = gltfpack
        .as_deref()
        .and_then(|p| capture_first_line(p, &["-h"]));
    let gltfpack_path = gltfpack.map(|p| p.to_string_lossy().to_string());
    let blender = discover_blender(None);
    let blender_version = blender
        .as_deref()
        .and_then(|p| capture_first_line(p, &["--version"]));
    let blender_path = blender.map(|p| p.to_string_lossy().to_string());
    SyncToolProbe {
        native_device_ready,
        native_gpu,
        chromium_path,
        gltfpack_path,
        gltfpack_version,
        blender_path,
        blender_version,
    }
}

pub async fn probe_environment(browser_timeout_ms: u64) -> EnvironmentProbeReport {
    let tools = tokio::task::spawn_blocking(probe_sync_tools)
        .await
        .unwrap_or_else(|_| SyncToolProbe {
            native_device_ready: false,
            native_gpu: GpuAdapterInfo {
                backend: GpuBackendKind::Unavailable,
                vendor: "unknown".to_string(),
                architecture: "unavailable".to_string(),
                device: "none".to_string(),
                description: "native wgpu probe task panicked".to_string(),
                renderer_string: "Unavailable".to_string(),
                is_software_fallback: true,
                max_texture_dimension_2d: 0,
                max_color_attachments: 0,
            },
            chromium_path: None,
            gltfpack_path: None,
            gltfpack_version: None,
            blender_path: None,
            blender_version: None,
        });

    let (browser_gpu, browser_gpu_error) = if tools.chromium_path.is_some() {
        match probe_browser_gpu_detailed(browser_timeout_ms.max(5_000)).await {
            Ok(info) => (Some(info), None),
            Err(err) => (None, Some(err.to_string())),
        }
    } else {
        (None, Some("Chromium binary not found".to_string()))
    };

    let native_ok = native_ready(tools.native_gpu.backend, tools.native_device_ready);
    let browser_ok = browser_gpu
        .as_ref()
        .is_some_and(|b| b.adapter.backend != GpuBackendKind::Unavailable);

    EnvironmentProbeReport {
        native_gpu: tools.native_gpu,
        browser_gpu,
        browser_gpu_error,
        chromium_available: tools.chromium_path.is_some(),
        chromium_path: tools.chromium_path,
        gltfpack_available: tools.gltfpack_path.is_some(),
        gltfpack_path: tools.gltfpack_path,
        gltfpack_version: tools.gltfpack_version,
        blender_available: tools.blender_path.is_some(),
        blender_path: tools.blender_path,
        blender_version: tools.blender_version,
        pure_rust_qa_available: true,
        pure_rust_laplacian_available: true,
        ready_for_local_conversion: native_ok && browser_ok,
        probed_at_iso: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
    }
}

fn native_ready(backend: GpuBackendKind, device_ready: bool) -> bool {
    device_ready && backend != GpuBackendKind::Unavailable
}

#[test]
fn audit_adapter_without_device() {
    assert!(!native_ready(GpuBackendKind::Webgpu, false));
    assert!(native_ready(GpuBackendKind::Webgpu, true));
    assert!(!native_ready(GpuBackendKind::Unavailable, false));
}
