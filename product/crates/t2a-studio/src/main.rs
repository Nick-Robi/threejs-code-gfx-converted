use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use t2a_studio::app::{StudioApp, StudioLaunchConfig};
use t2a_studio::headless_capture::{capture_studio_proof_views, HeadlessCaptureConfig};

#[derive(Debug, Parser)]
#[command(name = "t2a-studio", version, about = "Three2Asset Native Rust DCC Studio Workbench")]
struct StudioCli {
    #[arg(long)]
    capture_dir: Option<PathBuf>,
    #[arg(long)]
    job_dir: Option<PathBuf>,
    #[arg(long)]
    fixture: Option<String>,
    #[arg(long, default_value_t = 1440)]
    width: u32,
    #[arg(long, default_value_t = 900)]
    height: u32,
    #[arg(long, default_value_t = 1.0)]
    scale: f32,
    #[arg(long)]
    data_dir: Option<PathBuf>,
}

fn default_data_dir() -> PathBuf {
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".t2a-studio-data")
}

fn build_wgpu_configuration() -> WgpuConfiguration {
    let mut create = WgpuSetupCreateNew::without_display_handle();
    // WHY(platform): Windows debug builds enable Vulkan/DX12 validation layers that reject Blackwell GPUs.
    create.instance_descriptor.flags = wgpu::InstanceFlags::empty();
    create.instance_descriptor.backends =
        wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL;
    create.power_preference = wgpu::PowerPreference::HighPerformance;
    create.device_descriptor = Arc::new(|adapter| {
        let mut features = wgpu::Features::empty();
        if adapter.features().contains(wgpu::Features::POLYGON_MODE_LINE) {
            features |= wgpu::Features::POLYGON_MODE_LINE;
        }
        let lim = adapter.limits();
        wgpu::DeviceDescriptor {
            label: Some("t2a-studio-wgpu-device"),
            required_features: features,
            required_limits: wgpu::Limits {
                max_texture_dimension_2d: lim.max_texture_dimension_2d.min(8192),
                ..wgpu::Limits::default()
            },
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }
    });
    WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(create),
        ..Default::default()
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = StudioCli::parse();
    if let Some(capture_dir) = cli.capture_dir {
        let report = capture_studio_proof_views(&HeadlessCaptureConfig {
            capture_dir,
            job_dir: cli.job_dir,
            fixture_id: cli.fixture,
            width: cli.width,
            height: cli.height,
            scale: cli.scale,
            probe_hardware: true,
        })?;
        println!(
            "Captured 4 native Rust Studio views ({}x{}):\n  {}\n  {}\n  {}\n  {}",
            report.width,
            report.height,
            report.viewport_png.display(),
            report.skeleton_png.display(),
            report.diff_png.display(),
            report.uv_png.display()
        );
        return Ok(());
    }

    let launch_cfg = StudioLaunchConfig {
        data_dir: cli.data_dir.unwrap_or_else(default_data_dir),
        initial_job_dir: cli.job_dir,
        initial_fixture: cli.fixture,
    };
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([cli.width as f32, cli.height as f32])
            .with_min_inner_size([1080.0, 680.0])
            .with_title("Three2Asset — Native Rust DCC Studio"),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: build_wgpu_configuration(),
        ..Default::default()
    };

    eframe::run_native(
        "Three2Asset Studio",
        native_options,
        Box::new(move |cc| Ok(Box::new(StudioApp::new(cc, launch_cfg)))),
    )
    .map_err(|err| anyhow::anyhow!("eframe native launch failed: {err}"))
}
