use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use egui::{
    CentralPanel, Color32, CornerRadius, Frame, Key, Margin, Panel, Pos2, Rect, Stroke, Ui,
};

use crate::activity_bar::{show_activity_bar, show_fixtures_browser, show_history_browser};
use crate::backend::StudioBackend;
use crate::code_pane::show_code_pane;
use crate::command_palette::show_command_palette;
use crate::console_drawer::{show_console_drawer, show_status_bar};
use crate::dialogs::{
    show_about_modal, show_confirm_prompt, show_new_script_modal, show_shortcuts_modal,
};
use crate::diff_pane::show_diff_pane;
use crate::fonts::{text_body, text_medium};
use crate::menu_bar::show_menu_bar;
use crate::modals::show_colab_modal;
use crate::outputs_pane::show_outputs_pane;
use crate::pipeline_rail::show_pipeline_rail_and_tabs;
use crate::presets::CameraPreset;
use crate::right_pane::show_right_pane;
use crate::scene_tree_pane::show_scene_tree_pane;
use crate::settings_modal::show_settings_modal;
use crate::state::{LeftActivityTab, StudioState, WorkbenchTab};
use crate::theme::{
    activity_bar_frame, apply_studio_theme, canvas_frame, menu_bar_frame, palette_for,
    side_panel_frame, status_bar_frame, toolbar_frame, StudioPalette, ThemeGrade,
};
use crate::top_bar::{show_hardware_popover, show_top_bar};
use crate::uv_pane::show_uv_pane;
use crate::viewport_pane::show_3d_viewport_pane;
use crate::wgpu_callback::ViewportGpuResources;

fn render_status_banner(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    let Some(msg) = state.status_banner.clone() else {
        return;
    };
    let lower = msg.to_ascii_lowercase();
    let (bg, border, rail, fg) = if lower.contains("fail") || lower.contains("error") {
        (p.fail_bg, p.fail_border, p.fail, p.fail)
    } else if lower.contains("warn") || lower.contains("cancel") {
        (p.warn_bg, p.warn_border, p.warn, p.warn)
    } else {
        (p.accent_tint, p.border, p.accent, p.ink_primary)
    };
    let mut dismiss = false;
    let resp = Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let label_w = (ui.available_width() - 68.0).max(40.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(label_w, 18.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.add(egui::Label::new(text_body(&msg, 12.0, fg)).truncate())
                            .on_hover_text(&msg);
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(text_medium("Dismiss", 11.5, p.ink_muted))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        dismiss = true;
                    }
                });
            });
        })
        .response;
    let r = resp.rect;
    let rail_rect = Rect::from_min_max(
        Pos2::new(r.left() + 1.0, r.top() + 2.0),
        Pos2::new(r.left() + 3.5, r.bottom() - 2.0),
    );
    ui.painter()
        .rect_filled(rail_rect, CornerRadius::same(1), rail);
    if dismiss {
        state.status_banner = None;
    }
}

fn trigger_tab_shortcut(state: &mut StudioState, tab: WorkbenchTab) {
    state.active_tab = tab;
}

pub fn handle_global_shortcuts(
    ctx: &egui::Context,
    state: &mut StudioState,
    backend: &StudioBackend,
) {
    let wants_kbd = ctx.egui_wants_keyboard_input();
    let modal_open = state.has_open_modal();
    if state.design.is_some() || state.creator.mcp_open {
        return;
    }

    let action = ctx.input(|i| {
        for ev in &i.events {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = ev
            else {
                continue;
            };
            let cmd = modifiers.command || modifiers.ctrl || i.modifiers.command;
            let shift = modifiers.shift || i.modifiers.shift;
            match key {
                Key::K if cmd => return Some("palette"),
                Key::N if cmd && shift => return Some("new_design"),
                Key::N if cmd => return Some("new_script"),
                Key::O if cmd && shift => return Some("open_job"),
                Key::O if cmd => return Some("open_script"),
                Key::S if cmd && shift => return Some("save_as"),
                Key::S if cmd => return Some("save"),
                Key::F if cmd => return Some("find"),
                Key::B if cmd => return Some("toggle_left"),
                Key::I if cmd => return Some("toggle_right"),
                Key::J if cmd => return Some("toggle_console"),
                Key::Comma if cmd => return Some("settings"),
                Key::T if cmd && shift => return Some("toggle_theme"),
                Key::Num1 if cmd => return Some("tab1"),
                Key::Num2 if cmd => return Some("tab2"),
                Key::Num3 if cmd => return Some("tab3"),
                Key::Num4 if cmd => return Some("tab4"),
                Key::Num5 if cmd => return Some("tab5"),
                Key::F1 => return Some("shortcuts"),
                Key::F5 => return Some("bake"),
                Key::F6 => return Some("analyze"),
                Key::F8 => return Some("hw"),
                Key::Home if !cmd && !shift && !wants_kbd && !modal_open => return Some("cam_iso"),
                Key::F if !cmd && !shift && !wants_kbd && !modal_open => return Some("cam_fit"),
                _ => {}
            }
        }
        None
    });

    match action {
        Some("palette") => {
            state.command_palette_open = !state.command_palette_open;
            if state.command_palette_open {
                state.command_palette_just_opened = true;
                state.command_palette_idx = 0;
            }
        }
        Some("new_design") => state.request_design(),
        Some("new_script") => state.request_new_script(),
        Some("open_script") => state.request_open_script(),
        Some("open_job") => state.open_job_folder_dialog(),
        Some("save") => {
            state.save_active_script(false);
        }
        Some("save_as") => {
            state.save_active_script(true);
        }
        Some("find") => {
            state.show_left_panel = true;
            state.left_activity = LeftActivityTab::Code;
            state.code_find_open = true;
        }
        Some("toggle_left") => state.show_left_panel = !state.show_left_panel,
        Some("toggle_right") => state.show_right_panel = !state.show_right_panel,
        Some("toggle_console") => state.show_console_drawer = !state.show_console_drawer,
        Some("settings") => state.show_settings_modal = !state.show_settings_modal,
        Some("toggle_theme") => {
            state.theme_grade = state.theme_grade.toggle();
            apply_studio_theme(ctx, state.theme_grade);
        }
        Some("tab1") => trigger_tab_shortcut(state, WorkbenchTab::Viewport3D),
        Some("tab2") => trigger_tab_shortcut(state, WorkbenchTab::SkeletonXRay),
        Some("tab3") => trigger_tab_shortcut(state, WorkbenchTab::ParityDiff),
        Some("tab4") => trigger_tab_shortcut(state, WorkbenchTab::UvAtlasPbr),
        Some("tab5") => trigger_tab_shortcut(state, WorkbenchTab::OutputsRecipe),
        Some("shortcuts") => state.show_shortcuts_modal = true,
        Some("bake") => {
            if !state.is_running_job {
                state.trigger_bake(backend);
            }
        }
        Some("analyze") => {
            state.reanalyze_code();
            state.status_banner = Some("AST capabilities re-analyzed".to_string());
        }
        Some("hw") => {
            state.show_hw_popover = !state.show_hw_popover;
        }
        Some("cam_iso") => state.apply_camera_preset(CameraPreset::Iso),
        Some("cam_fit") => state.apply_camera_preset(CameraPreset::Fit),
        _ => {}
    }
}

pub fn render_workbench_ui(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let want_dark = state.theme_grade == ThemeGrade::Dark;
    if ui.style().visuals.dark_mode != want_dark {
        apply_studio_theme(ui.ctx(), state.theme_grade);
    }
    crate::creator_pane::poll(ui.ctx(), state, backend);
    crate::turnaround_mcp_pane::poll_bridge(ui.ctx(), state, backend);
    handle_global_shortcuts(ui.ctx(), state, backend);

    if let Some(mut dialog) = state.design.take() {
        if dialog.show(ui.ctx(), state, backend) {
            state.design = Some(dialog);
        }
    } else {
        show_panels(ui, state, backend);
    }
    state.show_history = state.show_left_panel && state.left_activity == LeftActivityTab::History;
}

fn show_panels(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let p = palette_for(state.theme_grade);
    let total_w = ui.available_width();
    let left_default = if total_w < 1200.0 { 268.0 } else { 352.0 };
    let right_default = if total_w < 1200.0 { 264.0 } else { 318.0 };

    Panel::top("t2a_menu_bar")
        .exact_size(28.0)
        .frame(menu_bar_frame(p))
        .show(ui, |ui| show_menu_bar(ui, state, backend));

    Panel::top("t2a_main_toolbar")
        .exact_size(40.0)
        .frame(toolbar_frame(p))
        .show(ui, |ui| show_top_bar(ui, state, backend));

    Panel::bottom("t2a_status_bar")
        .exact_size(26.0)
        .frame(status_bar_frame(p))
        .show(ui, |ui| show_status_bar(ui, state));

    Panel::left("t2a_activity_bar")
        .exact_size(44.0)
        .frame(activity_bar_frame(p))
        .show(ui, |ui| show_activity_bar(ui, state, backend));

    let compact = total_w < 880.0;
    if state.show_left_panel {
        Panel::left("t2a_left_sidebar")
            .resizable(true)
            .default_size(left_default)
            .min_size(236.0)
            .max_size((total_w * 0.35).clamp(236.0, 490.0))
            .frame(side_panel_frame(p))
            .show(ui, |ui| match state.left_activity {
                LeftActivityTab::Create => crate::creator_pane::show(ui, state, backend),
                LeftActivityTab::Code => show_code_pane(ui, state),
                LeftActivityTab::Fixtures => show_fixtures_browser(ui, state),
                LeftActivityTab::Scene => show_scene_tree_pane(ui, state),
                LeftActivityTab::History => show_history_browser(ui, state, backend),
            });
    }

    if state.show_right_panel && (!compact || !state.show_left_panel) {
        Panel::right("t2a_right_inspector")
            .resizable(true)
            .default_size(right_default)
            .min_size(252.0)
            .max_size((total_w * 0.30).clamp(252.0, 420.0))
            .frame(side_panel_frame(p))
            .show(ui, |ui| show_right_pane(ui, state, backend));
    }

    if state.show_console_drawer {
        Panel::bottom("t2a_console_drawer")
            .resizable(true)
            .default_size(144.0)
            .min_size(96.0)
            .max_size(280.0)
            .frame(side_panel_frame(p))
            .show(ui, |ui| show_console_drawer(ui, state));
    }

    CentralPanel::default()
        .frame(canvas_frame(p))
        .show(ui, |ui| {
            show_pipeline_rail_and_tabs(ui, state);
            if state.status_banner.is_some() {
                ui.add_space(6.0);
                render_status_banner(ui, state, p);
            }
            ui.add_space(8.0);
            match state.active_tab {
                WorkbenchTab::Viewport3D | WorkbenchTab::SkeletonXRay => {
                    show_3d_viewport_pane(ui, state)
                }
                WorkbenchTab::Turnaround => crate::turnaround_mcp_pane::show_turnaround(ui, state, backend),
                WorkbenchTab::ParityDiff => show_diff_pane(ui, state),
                WorkbenchTab::UvAtlasPbr => show_uv_pane(ui, state),
                WorkbenchTab::OutputsRecipe => show_outputs_pane(ui, state),
            }
        });

    crate::turnaround_mcp_pane::show_bridge(ui.ctx(), state, backend);
    show_hardware_popover(ui.ctx(), state, backend);
    show_colab_modal(ui.ctx(), state);
    show_settings_modal(ui.ctx(), state);
    show_new_script_modal(ui.ctx(), state);
    show_shortcuts_modal(ui.ctx(), state);
    show_about_modal(ui.ctx(), state);
    show_command_palette(ui.ctx(), state, backend);
    show_confirm_prompt(ui.ctx(), state);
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
        apply_studio_theme(&cc.egui_ctx, ThemeGrade::Light);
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
            state.left_activity = LeftActivityTab::Code;
            state.right_inspector = crate::RightInspectorTab::BakeExport;
            state.load_job_from_dir(dir);
        } else if cfg.initial_fixture.is_none() {
            crate::creator_pane::generate(&mut state, &backend);
            state.code_dirty = false;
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
