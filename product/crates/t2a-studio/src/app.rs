use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use egui::{CentralPanel, Color32, CornerRadius, Frame, Margin, Panel, Stroke, Ui};

use crate::backend::StudioBackend;
use crate::code_pane::show_code_pane;
use crate::diff_pane::show_diff_pane;
use crate::fonts::{text_body, text_medium};
use crate::modals::show_colab_modal;
use crate::outputs_pane::show_outputs_pane;
use crate::pipeline_rail::show_pipeline_rail_and_tabs;
use crate::right_pane::show_right_pane;
use crate::state::{StudioState, WorkbenchTab};
use crate::theme::{
    apply_dcc_theme, canvas_frame, header_frame, panel_frame, AMBER_WARN, AMBER_WARN_BG,
    BG_ELEVATED, BORDER, CRIMSON, CRIMSON_BG, ICE, TEXT_MUTED,
};
use crate::top_bar::{show_hardware_popover, show_top_bar};
use crate::uv_pane::show_uv_pane;
use crate::viewport_pane::show_3d_viewport_pane;
use crate::wgpu_callback::ViewportGpuResources;

fn render_status_banner(ui: &mut Ui, state: &mut StudioState) {
    let Some(msg) = state.status_banner.clone() else {
        return;
    };
    let lower = msg.to_ascii_lowercase();
    let (bg, border, fg) = if lower.contains("fail") || lower.contains("error") {
        (CRIMSON_BG, CRIMSON.linear_multiply(0.65), CRIMSON)
    } else if lower.contains("warn") || lower.contains("cancel") {
        (AMBER_WARN_BG, AMBER_WARN.linear_multiply(0.65), AMBER_WARN)
    } else {
        (BG_ELEVATED, BORDER, ICE)
    };
    let mut dismiss = false;
    Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(text_body(&msg, 12.0, fg));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(text_medium("Dismiss", 11.5, TEXT_MUTED))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        dismiss = true;
                    }
                });
            });
        });
    if dismiss {
        state.status_banner = None;
    }
}

pub fn render_workbench_ui(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let total_w = ui.available_width();
    let left_default = if total_w < 1200.0 { 286.0 } else { 372.0 };
    let right_default = if total_w < 1200.0 { 286.0 } else { 334.0 };

    Panel::top("t2a_top_header")
        .exact_size(44.0)
        .frame(header_frame())
        .show(ui, |ui| {
            show_top_bar(ui, state, backend);
        });

    Panel::left("t2a_left_code_pane")
        .resizable(true)
        .default_size(left_default)
        .min_size(250.0)
        .max_size(500.0)
        .frame(panel_frame())
        .show(ui, |ui| {
            show_code_pane(ui, state);
        });

    Panel::right("t2a_right_controls_pane")
        .resizable(true)
        .default_size(right_default)
        .min_size(268.0)
        .max_size(440.0)
        .frame(panel_frame())
        .show(ui, |ui| {
            show_right_pane(ui, state, backend);
        });

    CentralPanel::default()
        .frame(canvas_frame())
        .show(ui, |ui| {
            show_pipeline_rail_and_tabs(ui, state);
            if state.status_banner.is_some() {
                ui.add_space(6.0);
                render_status_banner(ui, state);
            }
            ui.add_space(8.0);
            match state.active_tab {
                WorkbenchTab::Viewport3D | WorkbenchTab::SkeletonXRay => {
                    show_3d_viewport_pane(ui, state);
                }
                WorkbenchTab::ParityDiff => show_diff_pane(ui, state),
                WorkbenchTab::UvAtlasPbr => show_uv_pane(ui, state),
                WorkbenchTab::OutputsRecipe => show_outputs_pane(ui, state),
            }
        });

    show_hardware_popover(ui.ctx(), state, backend);
    show_colab_modal(ui.ctx(), state);
}

pub struct StudioLaunchConfig {
    pub data_dir: PathBuf,
    pub initial_job_dir: Option<PathBuf>,
    pub initial_fixture: Option<String>,
}

pub struct StudioApp {
    pub state: StudioState,
    pub backend: StudioBackend,
}

impl StudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: StudioLaunchConfig) -> Self {
        apply_dcc_theme(&cc.egui_ctx);

        if let Some(ref rs) = cc.wgpu_render_state {
            let gpu_res = ViewportGpuResources::new(
                Arc::new(rs.device.clone()),
                Arc::new(rs.queue.clone()),
                rs.target_format,
            );
            rs.renderer.write().callback_resources.insert(gpu_res);
        }

        let backend = StudioBackend::new(cfg.data_dir);
        let mut state = StudioState::new(cfg.initial_fixture.as_deref());
        if let Some(ref dir) = cfg.initial_job_dir {
            state.load_job_from_dir(dir);
        }
        state.probe_in_flight = true;
        backend.spawn_probe();
        backend.spawn_refresh_history();

        Self { state, backend }
    }

    fn drain_background_messages(&mut self) {
        while let Ok(msg) = self.backend.rx.try_recv() {
            self.state.handle_bg_message(msg);
        }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.drain_background_messages();
        render_workbench_ui(ui, &mut self.state, &self.backend);
        if self.state.is_running_job || self.state.probe_in_flight {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }
}
