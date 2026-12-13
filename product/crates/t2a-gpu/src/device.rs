use std::sync::{mpsc, Arc};

use t2a_types::{GpuAdapterInfo, GpuBackendKind, T2aError, T2aResult};

#[derive(Clone)]
pub struct GpuContext {
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    pub adapter_info: GpuAdapterInfo,
    pub wgpu_backend: wgpu::Backend,
    pub adapter_name: String,
    pub limits: wgpu::Limits,
    pub features: wgpu::Features,
    pub failed_adapters: Vec<String>,
}

fn vendor_label(vendor_id: u32) -> String {
    match vendor_id {
        0x10DE => "NVIDIA".to_string(),
        0x1002 | 0x1022 => "AMD".to_string(),
        0x8086 => "Intel".to_string(),
        0x1414 => "Microsoft".to_string(),
        0x106B => "Apple".to_string(),
        other => format!("0x{other:04x}"),
    }
}

fn is_software_adapter(info: &wgpu::AdapterInfo) -> bool {
    if info.device_type == wgpu::DeviceType::Cpu {
        return true;
    }
    let lower = info.name.to_ascii_lowercase();
    lower.contains("llvmpipe")
        || lower.contains("swiftshader")
        || lower.contains("basic render")
        || lower.contains("software")
}

fn adapter_rank(info: &wgpu::AdapterInfo) -> i32 {
    let mut score = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => 1000,
        wgpu::DeviceType::IntegratedGpu => 500,
        wgpu::DeviceType::VirtualGpu => 250,
        wgpu::DeviceType::Other => 100,
        wgpu::DeviceType::Cpu => 10,
    };
    score += match info.backend {
        wgpu::Backend::Vulkan => 80,
        wgpu::Backend::Dx12 => 60,
        wgpu::Backend::Metal => 80,
        wgpu::Backend::Gl => 20,
        _ => 0,
    };
    let lower = info.name.to_ascii_lowercase();
    if lower.contains("5080") || lower.contains("rtx") || info.vendor == 0x10DE {
        score += 40;
    }
    if is_software_adapter(info) {
        score -= 900;
    }
    score
}

pub fn backend_label(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Dx12 => "Dx12",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Gl => "Gl",
        wgpu::Backend::BrowserWebGpu => "BrowserWebGpu",
        wgpu::Backend::Noop => "Noop",
    }
}

pub fn adapter_info_to_t2a(info: &wgpu::AdapterInfo, limits: &wgpu::Limits) -> GpuAdapterInfo {
    let sw = is_software_adapter(info);
    let backend_name = backend_label(info.backend);
    let driver_suffix = if info.driver_info.is_empty() {
        info.driver.clone()
    } else {
        info.driver_info.clone()
    };
    let description = if driver_suffix.is_empty() {
        format!("{} ({backend_name})", info.name)
    } else {
        format!("{} ({backend_name}, {driver_suffix})", info.name)
    };
    GpuAdapterInfo {
        backend: GpuBackendKind::Webgpu,
        vendor: vendor_label(info.vendor),
        architecture: if info.driver.is_empty() {
            backend_name.to_string()
        } else {
            info.driver.clone()
        },
        device: info.name.clone(),
        description,
        renderer_string: format!("{backend_name}: {}", info.name),
        is_software_fallback: sw,
        max_texture_dimension_2d: limits.max_texture_dimension_2d,
        max_color_attachments: limits.max_color_attachments,
    }
}

fn enumerate_ranked_adapters() -> Vec<wgpu::Adapter> {
    let preferred_backends = match std::env::var("T2A_WGPU_BACKEND")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "dx12" => wgpu::Backends::DX12,
        "vulkan" => wgpu::Backends::VULKAN,
        "metal" => wgpu::Backends::METAL,
        "gl" => wgpu::Backends::GL,
        _ => wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL,
    };
    // WHY(platform): Windows debug builds enable Vulkan/DX12 validation layers that reject Blackwell GPUs.
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: preferred_backends,
        flags: wgpu::InstanceFlags::empty(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let mut adapters = pollster::block_on(instance.enumerate_adapters(preferred_backends));
    if adapters.is_empty() {
        let fallback_instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            flags: wgpu::InstanceFlags::empty(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        adapters = pollster::block_on(fallback_instance.enumerate_adapters(wgpu::Backends::all()));
        if adapters.is_empty() {
            if let Ok(a) = pollster::block_on(fallback_instance.request_adapter(
                &wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                },
            )) {
                adapters.push(a);
            } else if let Ok(a) = pollster::block_on(fallback_instance.request_adapter(
                &wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: None,
                    force_fallback_adapter: true,
                    apply_limit_buckets: false,
                },
            )) {
                adapters.push(a);
            }
        }
    }
    adapters.sort_by_key(|a| std::cmp::Reverse(adapter_rank(&a.get_info())));
    adapters
}

fn select_best_adapter() -> Option<wgpu::Adapter> {
    enumerate_ranked_adapters().into_iter().next()
}

fn build_safe_limits(adapter_limits: &wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits {
        max_texture_dimension_2d: adapter_limits.max_texture_dimension_2d.min(16_384),
        max_buffer_size: adapter_limits.max_buffer_size.min(2 * 1024 * 1024 * 1024),
        max_storage_buffer_binding_size: adapter_limits
            .max_storage_buffer_binding_size
            .min(2_147_483_644),
        max_compute_workgroups_per_dimension: adapter_limits.max_compute_workgroups_per_dimension,
        ..wgpu::Limits::default()
    }
}

pub fn probe_wgpu_adapter() -> GpuAdapterInfo {
    if let Ok(ctx) = GpuContext::new_headless() {
        return ctx.adapter_info;
    }
    match select_best_adapter() {
        Some(adapter) => {
            let info = adapter.get_info();
            let limits = adapter.limits();
            adapter_info_to_t2a(&info, &limits)
        }
        None => GpuAdapterInfo {
            backend: GpuBackendKind::Unavailable,
            vendor: "unknown".to_string(),
            architecture: "unavailable".to_string(),
            device: "none".to_string(),
            description: "No wgpu adapter available".to_string(),
            renderer_string: "Unavailable".to_string(),
            is_software_fallback: true,
            max_texture_dimension_2d: 0,
            max_color_attachments: 0,
        },
    }
}

fn optional_supported_features(supported: wgpu::Features) -> wgpu::Features {
    let mut selected = wgpu::Features::empty();
    for feat in [
        wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES,
        wgpu::Features::FLOAT32_FILTERABLE,
        wgpu::Features::POLYGON_MODE_LINE,
    ] {
        if supported.contains(feat) {
            selected |= feat;
        }
    }
    selected
}

impl GpuContext {
    pub fn new_headless() -> T2aResult<Self> {
        let adapters = enumerate_ranked_adapters();
        if adapters.is_empty() {
            return Err(T2aError::Gpu(
                "no compatible wgpu hardware or fallback adapter found".to_string(),
            ));
        }

        let mut errors = Vec::new();
        for adapter in adapters {
            let raw_info = adapter.get_info();
            let safe_limits = build_safe_limits(&adapter.limits());
            let requested_features = optional_supported_features(adapter.features());
            let desc = wgpu::DeviceDescriptor {
                label: Some("t2a-gpu-headless-device"),
                required_features: requested_features,
                required_limits: safe_limits,
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                // WHY(platform): MemoryUsage avoids 256 MB Vulkan slabs on Windows and Linux that OOM 512 MB iGPUs on 2048px+ AOVs.
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                trace: wgpu::Trace::Off,
            };
            match pollster::block_on(adapter.request_device(&desc)) {
                Ok((device, queue)) => {
                    let device = Arc::new(device);
                    let queue = Arc::new(queue);
                    let limits = device.limits();
                    let features = device.features();
                    let adapter_info = adapter_info_to_t2a(&raw_info, &limits);
                    return Ok(Self {
                        device,
                        queue,
                        adapter_info,
                        wgpu_backend: raw_info.backend,
                        adapter_name: raw_info.name,
                        limits,
                        features,
                        failed_adapters: errors,
                    });
                }
                Err(err) => {
                    let msg = format!("{} ({:?}): {err}", raw_info.name, raw_info.backend);
                    tracing::warn!("wgpu adapter request_device failed: {msg}");
                    errors.push(msg);
                }
            }
        }

        Err(T2aError::Gpu(format!(
            "failed to create wgpu device across all adapters: {}",
            errors.join("; ")
        )))
    }

    pub fn from_shared(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        raw_info: wgpu::AdapterInfo,
    ) -> Self {
        let limits = device.limits();
        let features = device.features();
        let adapter_info = adapter_info_to_t2a(&raw_info, &limits);
        Self {
            device,
            queue,
            adapter_info,
            wgpu_backend: raw_info.backend,
            adapter_name: raw_info.name,
            limits,
            features,
            failed_adapters: Vec::new(),
        }
    }

    pub fn read_buffer_bytes(&self, src: &wgpu::Buffer, size: u64) -> T2aResult<Vec<u8>> {
        if size == 0 {
            return Ok(Vec::new());
        }
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("t2a-gpu-readback-staging"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("t2a-gpu-readback-encoder"),
            });
        encoder.copy_buffer_to_buffer(src, 0, &staging, 0, size);
        let submission = self.queue.submit(std::iter::once(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .map_err(|err| T2aError::Gpu(format!("device poll failed: {err:?}")))?;
        rx.recv()
            .map_err(|err| T2aError::Gpu(format!("map_async channel closed: {err}")))?
            .map_err(|err| T2aError::Gpu(format!("buffer map failed: {err}")))?;

        let view = slice
            .get_mapped_range()
            .map_err(|err| T2aError::Gpu(format!("buffer map range failed: {err}")))?;
        let out = view.to_vec();
        drop(view);
        staging.unmap();
        staging.destroy();
        Ok(out)
    }

    pub fn read_buffer_f32(&self, src: &wgpu::Buffer, count: usize) -> T2aResult<Vec<f32>> {
        let byte_len = (count * std::mem::size_of::<f32>()) as u64;
        let bytes = self.read_buffer_bytes(src, byte_len)?;
        let floats: &[f32] = bytemuck::cast_slice(&bytes);
        Ok(floats.to_vec())
    }
}
