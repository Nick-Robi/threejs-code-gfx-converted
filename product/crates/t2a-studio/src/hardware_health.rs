use egui::{Area, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use t2a_runtime::EnvironmentProbeReport;
use t2a_types::GpuBackendKind;

use crate::channel_ops::truncate_chars;
use crate::fonts::{font_medium, text_body, text_medium, text_mono, text_mono_medium, text_title};
use crate::icons::{draw_icon, IconKind};
use crate::state::{StudioBackend, StudioState};
use crate::theme::{hairline_divider, palette_for, popover_frame, StudioPalette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthLevel {
    Ready,
    Warning,
    Error,
    Probing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareHealthSummary {
    pub level: HealthLevel,
    pub badge_label: String,
    pub detail: String,
    pub browser_is_software: bool,
}

pub fn compact_gpu_device_name(device: &str) -> String {
    let trimmed = device.trim();
    let stripped = [
        "NVIDIA GeForce ",
        "NVIDIA ",
        "AMD Radeon(TM) ",
        "AMD Radeon ",
        "Intel(R) ",
        "Intel® ",
        "Apple ",
    ]
    .iter()
    .find_map(|prefix| trimmed.strip_prefix(prefix))
    .unwrap_or(trimmed);
    truncate_chars(stripped, 14)
}

pub fn evaluate_hardware_health(
    probe: Option<&EnvironmentProbeReport>,
    in_flight: bool,
) -> HardwareHealthSummary {
    let Some(p) = probe else {
        return if in_flight {
            HardwareHealthSummary {
                level: HealthLevel::Probing,
                badge_label: "Probing GPU...".to_string(),
                detail: "Checking native wgpu, Chromium WebGPU, Blender, and gltfpack".to_string(),
                browser_is_software: false,
            }
        } else {
            HardwareHealthSummary {
                level: HealthLevel::Warning,
                badge_label: "Hardware Unprobed".to_string(),
                detail: "Click to inspect or reprobe local toolchain".to_string(),
                browser_is_software: false,
            }
        };
    };

    let native_unavail = p.native_gpu.backend == GpuBackendKind::Unavailable;
    let native_sw = p.native_gpu.is_software_fallback;
    let browser_sw = p
        .browser_gpu
        .as_ref()
        .is_some_and(|b| b.adapter.is_software_fallback || b.webgpu_fallback_adapter);
    let browser_unavail = p
        .browser_gpu
        .as_ref()
        .is_none_or(|b| b.adapter.backend == GpuBackendKind::Unavailable);

    if native_unavail {
        return HardwareHealthSummary {
            level: HealthLevel::Error,
            badge_label: "wgpu Offline".to_string(),
            detail: p.native_gpu.description.clone(),
            browser_is_software: browser_sw,
        };
    }
    if browser_sw {
        let desc = p
            .browser_gpu
            .as_ref()
            .map(|b| b.adapter.description.clone())
            .unwrap_or_else(|| "Chromium WebGPU software fallback adapter".to_string());
        return HardwareHealthSummary {
            level: HealthLevel::Warning,
            badge_label: "WebGPU (SW)".to_string(),
            detail: format!("Software fallback active: {desc}"),
            browser_is_software: true,
        };
    }
    if native_sw {
        return HardwareHealthSummary {
            level: HealthLevel::Warning,
            badge_label: "wgpu (SW)".to_string(),
            detail: format!("Native software adapter: {}", p.native_gpu.description),
            browser_is_software: false,
        };
    }
    if browser_unavail {
        return HardwareHealthSummary {
            level: HealthLevel::Error,
            badge_label: "WebGPU Offline".to_string(),
            detail: p
                .browser_gpu_error
                .clone()
                .unwrap_or_else(|| "Chromium WebGPU adapter unavailable".to_string()),
            browser_is_software: false,
        };
    }
    if !p.blender_available || !p.gltfpack_available {
        return HardwareHealthSummary {
            level: HealthLevel::Warning,
            badge_label: "Tools Partial".to_string(),
            detail: "GPU ready; Blender or gltfpack missing for optional presets".to_string(),
            browser_is_software: false,
        };
    }

    HardwareHealthSummary {
        level: HealthLevel::Ready,
        badge_label: format!("wgpu {} · Ready", compact_gpu_device_name(&p.native_gpu.device)),
        detail: format!("{} · Hardware WebGPU active", p.native_gpu.description),
        browser_is_software: false,
    }
}

pub fn render_health_trigger(
    ui: &mut Ui,
    summary: &HardwareHealthSummary,
    open: bool,
    p: &StudioPalette,
) -> egui::Response {
    let (bg, border, icon, fg) = match summary.level {
        HealthLevel::Ready => (p.pass_bg, p.pass_border, IconKind::HealthOk, p.pass),
        HealthLevel::Warning => (p.warn_bg, p.warn_border, IconKind::HealthWarn, p.warn),
        HealthLevel::Error => (p.fail_bg, p.fail_border, IconKind::HealthError, p.fail),
        HealthLevel::Probing => (p.bg_recessed, p.border_strong, IconKind::HealthProbe, p.signal),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(summary.badge_label.clone(), font_medium(12.0), fg);
    let size = Vec2::new(10.0 + 12.0 + 6.0 + galley.rect.width() + 10.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let stroke = if open || resp.hovered() {
        Stroke::new(1.0, fg)
    } else {
        Stroke::new(1.0, border)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.rect_stroke(rect, CornerRadius::same(4), stroke, StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 15.0, rect.center().y), Vec2::splat(12.0));
    draw_icon(painter, icon_rect, icon, fg);
    painter.galley(
        Pos2::new(rect.left() + 27.0, rect.center().y - galley.rect.height() * 0.5),
        galley,
        fg,
    );
    resp.on_hover_text(&summary.detail)
}

fn render_hw_row(
    ui: &mut Ui,
    p: &StudioPalette,
    name: &str,
    status_text: &str,
    detail: &str,
    level: HealthLevel,
) {
    let col = match level {
        HealthLevel::Ready => p.pass,
        HealthLevel::Warning => p.warn,
        HealthLevel::Error => p.fail,
        HealthLevel::Probing => p.signal,
    };
    ui.horizontal(|ui| {
        ui.label(text_medium(name, 12.5, p.ink_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(text_mono_medium(status_text, 11.5, col));
        });
    });
    if !detail.is_empty() {
        ui.label(text_mono(detail, 11.5, p.ink_muted));
    }
}

pub fn show_hardware_popover(ctx: &egui::Context, state: &mut StudioState, backend: &StudioBackend) {
    if !state.show_hw_popover {
        return;
    }
    let p = palette_for(state.theme_grade);
    let raw_anchor = state.hw_popover_anchor.unwrap_or(Pos2::new(420.0, 52.0));
    let screen = ctx.content_rect();
    let anchor = Pos2::new(
        raw_anchor.x.clamp(8.0, (screen.right() - 384.0).max(8.0)),
        raw_anchor.y.clamp(50.0, (screen.bottom() - 328.0).max(50.0)),
    );
    let area_resp = Area::new(egui::Id::NULL.with("t2a_hw_health_popover"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(anchor)
        .show(ctx, |ui| {
            popover_frame(p).show(ui, |ui| {
                ui.set_width(352.0);
                ui.horizontal(|ui| {
                    ui.label(text_title("Hardware & Toolchain Health", 13.5, p.ink_primary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(text_medium("Close", 11.5, p.ink_muted))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            state.show_hw_popover = false;
                        }
                    });
                });
                ui.add_space(6.0);
                hairline_divider(ui, p);
                ui.add_space(8.0);

                if let Some(ref report) = state.env_probe {
                    let native_lvl = if report.native_gpu.backend == GpuBackendKind::Unavailable {
                        HealthLevel::Error
                    } else if report.native_gpu.is_software_fallback {
                        HealthLevel::Warning
                    } else {
                        HealthLevel::Ready
                    };
                    let native_lbl = if report.native_gpu.backend == GpuBackendKind::Unavailable {
                        "OFFLINE"
                    } else if report.native_gpu.is_software_fallback {
                        "SW FALLBACK"
                    } else {
                        "HARDWARE"
                    };
                    render_hw_row(ui, p, "Native wgpu", native_lbl, &report.native_gpu.description, native_lvl);
                    ui.add_space(6.0);
                    hairline_divider(ui, p);
                    ui.add_space(6.0);

                    let (b_lbl, b_det, b_lvl) = match &report.browser_gpu {
                        Some(b) if b.adapter.backend == GpuBackendKind::Unavailable => {
                            ("UNAVAILABLE", b.adapter.description.as_str(), HealthLevel::Error)
                        }
                        Some(b) if b.adapter.is_software_fallback || b.webgpu_fallback_adapter => {
                            ("WebGPU (SW)", b.adapter.description.as_str(), HealthLevel::Warning)
                        }
                        Some(b) => ("HARDWARE", b.adapter.description.as_str(), HealthLevel::Ready),
                        None => (
                            "OFFLINE",
                            report.browser_gpu_error.as_deref().unwrap_or("Chromium probe pending"),
                            HealthLevel::Error,
                        ),
                    };
                    render_hw_row(ui, p, "Chromium WebGPU", b_lbl, b_det, b_lvl);
                    ui.add_space(6.0);
                    hairline_divider(ui, p);
                    ui.add_space(6.0);

                    render_hw_row(
                        ui,
                        p,
                        "Blender LTS",
                        if report.blender_available { "READY" } else { "MISSING" },
                        report.blender_version.as_deref().unwrap_or("Not detected"),
                        if report.blender_available { HealthLevel::Ready } else { HealthLevel::Warning },
                    );
                    ui.add_space(6.0);
                    hairline_divider(ui, p);
                    ui.add_space(6.0);

                    render_hw_row(
                        ui,
                        p,
                        "gltfpack 1.3",
                        if report.gltfpack_available { "READY" } else { "MISSING" },
                        report.gltfpack_version.as_deref().unwrap_or("Not detected"),
                        if report.gltfpack_available { HealthLevel::Ready } else { HealthLevel::Warning },
                    );
                    ui.add_space(6.0);
                    hairline_divider(ui, p);
                    ui.add_space(6.0);

                    render_hw_row(
                        ui,
                        p,
                        "14-View FLIP QA",
                        if report.pure_rust_qa_available { "PURE RUST" } else { "OFFLINE" },
                        "NVIDIA FLIP · IoU · dE00 · SSIM · World Normal",
                        if report.pure_rust_qa_available { HealthLevel::Ready } else { HealthLevel::Error },
                    );
                } else {
                    ui.label(text_body(
                        "Probing local GPU, Chromium WebGPU, and export binaries...",
                        12.5,
                        p.ink_secondary,
                    ));
                }

                ui.add_space(10.0);
                hairline_divider(ui, p);
                ui.add_space(8.0);
                let btn_lbl = if state.probe_in_flight { "Probing..." } else { "Reprobe Hardware" };
                if ui
                    .add_enabled(
                        !state.probe_in_flight,
                        egui::Button::new(text_medium(btn_lbl, 12.0, p.ink_primary))
                            .fill(p.bg_recessed)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(Vec2::new(0.0, 28.0)),
                    )
                    .clicked()
                {
                    state.probe_in_flight = true;
                    backend.spawn_probe();
                }
            });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.show_hw_popover = false;
        return;
    }
    if ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
            let inside_popover = area_resp.response.rect.contains(pos);
            let inside_trigger = state.hw_trigger_rect.is_some_and(|r| r.contains(pos));
            if !inside_popover && !inside_trigger {
                state.show_hw_popover = false;
            }
        }
    }
}
