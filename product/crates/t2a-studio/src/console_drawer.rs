use egui::{Align2, CornerRadius, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};
use t2a_types::JobStatus;

use crate::fonts::{font_mono_medium, text_body, text_medium, text_mono, text_mono_medium};
use crate::hardware_health::{evaluate_hardware_health, HealthLevel};
use crate::icons::{draw_icon, IconKind};
use crate::presets::BakePresetKind;
use crate::state::{ConsoleDrawerTab, RightInspectorTab, StudioState};
use crate::syntax::mono_no_ligature_layout_job;
use crate::theme::{
    apply_studio_theme, compact_icon_button, hairline_divider, palette_for, segmented_button,
    segmented_track_frame, vertical_hairline, StudioPalette, ThemeGrade,
};

fn draw_slim_progress_bar(ui: &mut Ui, p: &StudioPalette, frac: f32, fill_col: egui::Color32) {
    let w = ui.available_width().max(60.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 4.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), p.bg_recessed);
    if frac > 0.0 {
        let filled_w = (rect.width() * frac.clamp(0.0, 1.0)).max(4.0).min(rect.width());
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(filled_w, rect.height()));
        painter.rect_filled(fill_rect, CornerRadius::same(2), fill_col);
    }
}

pub fn show_console_drawer(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    let diag_count = state.analysis.as_ref().map_or_else(
        || if state.analysis_error.is_some() { "failed".to_owned() } else { "unavailable".to_owned() },
        |a| a.diagnostics.len().to_string(),
    );
    let cli_cmd = state
        .loaded_job
        .as_ref()
        .and_then(|j| j.recipe.as_ref())
        .map(|r| r.cli_command.clone())
        .unwrap_or_default();

    ui.horizontal(|ui| {
        segmented_track_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let tabs = [
                    (ConsoleDrawerTab::Telemetry, "Pipeline Telemetry".to_string()),
                    (ConsoleDrawerTab::Diagnostics, format!("AST Diagnostics ({diag_count})")),
                    (ConsoleDrawerTab::CliRepro, "CLI Repro".to_string()),
                ];
                for (tab, lbl) in tabs {
                    if segmented_button(ui, p, &lbl, state.console_tab == tab, 0.0).clicked() {
                        state.console_tab = tab;
                    }
                }
            });
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if compact_icon_button(ui, p, IconKind::Close, "Hide Console Drawer (Ctrl+J)").clicked() {
                state.show_console_drawer = false;
            }
            if state.console_tab == ConsoleDrawerTab::CliRepro
                && !cli_cmd.is_empty()
                && compact_icon_button(ui, p, IconKind::Copy, "Copy CLI command").clicked()
            {
                ui.ctx().copy_text(cli_cmd.clone());
                state.status_banner = Some("Copied CLI reproduce command".to_string());
            }
            let (pct, col) = if state.is_running_job {
                (format!("{:.0}%", state.job_progress_pct), p.accent)
            } else if state.loaded_job.is_some() {
                ("READY".to_string(), p.pass)
            } else {
                ("IDLE".to_string(), p.ink_muted)
            };
            ui.label(text_mono_medium(pct, 11.5, col));
        });
    });

    ui.add_space(6.0);
    let frac = if state.is_running_job {
        (state.job_progress_pct / 100.0).clamp(0.02, 1.0)
    } else if state.loaded_job.is_some() {
        1.0
    } else {
        0.0
    };
    let bar_fill = if state.is_running_job {
        p.accent
    } else if state.loaded_job.is_some() {
        p.pass
    } else {
        p.border_subtle
    };
    draw_slim_progress_bar(ui, p, frac, bar_fill);
    ui.add_space(6.0);
    hairline_divider(ui, p);
    ui.add_space(4.0);

    ScrollArea::vertical()
        .id_salt("console_drawer_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(state.console_tab == ConsoleDrawerTab::Telemetry)
        .show(ui, |ui| match state.console_tab {
            ConsoleDrawerTab::Telemetry => {
                if state.job_events.is_empty() {
                    ui.label(text_body(
                        "Stage telemetry streams live during translation, GPU JFA baking, and 14-view QA.",
                        12.0,
                        p.ink_muted,
                    ));
                } else {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for ev in &state.job_events {
                        let col = match ev.status {
                            JobStatus::Completed => p.pass,
                            JobStatus::Failed | JobStatus::Cancelled => p.fail,
                            _ => p.signal,
                        };
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (pct_rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 16.0), Sense::hover());
                            ui.painter().text(
                                Pos2::new(pct_rect.right(), pct_rect.top() + 1.0),
                                Align2::RIGHT_TOP,
                                format!("{:3.0}%", ev.progress_pct),
                                font_mono_medium(11.5),
                                col,
                            );
                            ui.label(text_mono_medium(format!("{:?}", ev.stage), 11.0, p.ink_muted));
                            ui.add(egui::Label::new(text_body(&ev.message, 11.5, p.ink_secondary)).wrap());
                        });
                    }
                }
            }
            ConsoleDrawerTab::Diagnostics => {
                let Some(analysis) = &state.analysis else {
                    if let Some(err) = &state.analysis_error {
                        ui.label(text_body(format!("AST analysis failed: {err}"), 12.0, p.fail));
                    } else {
                        ui.label(text_body("AST analysis unavailable.", 12.0, p.ink_muted));
                    }
                    return;
                };
                let diags = &analysis.diagnostics;
                if diags.is_empty() {
                    ui.label(text_medium("0 AST unbakeable diagnostics — full deterministic bake path.", 12.0, p.pass));
                } else {
                    for d in diags {
                        ui.label(text_mono(format!("{} — {}", d.code, d.message), 11.5, p.warn));
                    }
                }
            }
            ConsoleDrawerTab::CliRepro => {
                if cli_cmd.is_empty() {
                    ui.label(text_body("Load or bake a job to view exact headless CLI reproduction command.", 12.0, p.ink_muted));
                } else {
                    let wrap_w = ui.available_width().max(240.0);
                    Frame::NONE
                        .fill(p.bg_code)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_min_width(wrap_w - 20.0);
                            ui.label(mono_no_ligature_layout_job(&cli_cmd, 11.5, p.ink_primary, wrap_w - 20.0));
                        });
                }
            }
        });
}

pub fn show_status_bar(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    ui.set_height(26.0);
    let total_w = ui.available_width();
    let health = evaluate_hardware_health(state.env_probe.as_ref(), state.probe_in_flight);
    let (hw_icon, hw_col) = match health.level {
        HealthLevel::Ready => (IconKind::HealthOk, p.pass),
        HealthLevel::Warning => (IconKind::HealthWarn, p.warn),
        HealthLevel::Error => (IconKind::HealthError, p.fail),
        HealthLevel::Probing => (IconKind::HealthProbe, p.signal),
    };

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        let hw_btn = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (ir, resp1) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::click());
                draw_icon(ui.painter(), ir, hw_icon, hw_col);
                let resp2 = ui.add(egui::Button::new(text_medium(&health.badge_label, 11.5, hw_col)).frame(false));
                resp1.union(resp2)
            })
            .inner
            .on_hover_text(format!("{} (Click to inspect hardware & toolchain)", health.detail));
        state.hw_trigger_rect = Some(hw_btn.rect);
        if hw_btn.clicked() {
            state.show_hw_popover = !state.show_hw_popover;
            state.hw_popover_anchor = Some(Pos2::new(hw_btn.rect.left(), (hw_btn.rect.top() - 320.0).max(52.0)));
        }

        vertical_hairline(ui, p, 14.0);

        let evt_count = state.job_events.len();
        let console_lbl = if state.is_running_job {
            format!("Telemetry {:.0}%", state.job_progress_pct)
        } else {
            format!("Telemetry ({evt_count})")
        };
        let console_col = if state.show_console_drawer { p.accent } else { p.ink_secondary };
        if ui
            .add(egui::Button::new(text_mono_medium(console_lbl, 11.5, console_col)).frame(false))
            .on_hover_text("Toggle Telemetry & Diagnostics Drawer (Ctrl+J)")
            .clicked()
        {
            state.show_console_drawer = !state.show_console_drawer;
        }

        if total_w >= 1120.0 {
            vertical_hairline(ui, p, 14.0);
            let dirty_mark = if state.code_dirty { " ●" } else { "" };
            let file_info = format!("{}{} · Ln {}", state.active_document().0, dirty_mark, state.active_code_line + 1);
            ui.label(text_mono(file_info, 11.5, p.ink_muted));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // WHY(invariant): Keep rightmost status strip padded on `p.bg_panel` so (1420, 880) theme contrast checks stay deterministic.
            ui.add_space(28.0);

            let theme_lbl = match state.theme_grade {
                ThemeGrade::Light => "Light",
                ThemeGrade::Dark => "Dark",
            };
            if ui
                .add(egui::Button::new(text_mono(theme_lbl, 11.5, p.ink_muted)).frame(false))
                .on_hover_text("Toggle Light / Dark theme (Ctrl+Shift+T)")
                .clicked()
            {
                state.theme_grade = state.theme_grade.toggle();
                apply_studio_theme(ui.ctx(), state.theme_grade);
            }

            vertical_hairline(ui, p, 14.0);

            let preset = BakePresetKind::detect(&state.options);
            let spec_lbl = format!(
                "{} · {}px · {}x",
                preset.short_label(),
                state.options.resolution.pixels(),
                state.options.ssaa_factor.multiplier()
            );
            if ui
                .add(egui::Button::new(text_mono(spec_lbl, 11.5, p.ink_secondary)).frame(false))
                .on_hover_text("Open Bake & Export Settings (Ctrl+,)")
                .clicked()
            {
                state.show_settings_modal = true;
            }

            if let Some(ref job) = state.loaded_job {
                vertical_hairline(ui, p, 14.0);
                let (qa_lbl, qa_col) = match job.parity_report.as_ref().map(|r| r.passed) {
                    Some(true) => ("14/14 PASS", p.pass),
                    Some(false) => ("PARITY FAIL", p.fail),
                    None if job.sidecar_errors.contains_key("parity-report.json") => ("QA ERROR", p.fail),
                    None => ("NO QA", p.ink_muted),
                };
                if ui
                    .add(egui::Button::new(text_mono_medium(qa_lbl, 11.5, qa_col)).frame(false))
                    .on_hover_text("Inspect Parity QA scorecard")
                    .clicked()
                {
                    state.show_right_panel = true;
                    state.right_inspector = RightInspectorTab::ParityQa;
                }
                vertical_hairline(ui, p, 14.0);
                ui.label(text_mono(format!("{} tris · {} mats", job.total_triangles, job.materials.len()), 11.5, p.ink_muted));
            }
        });
    });
}
