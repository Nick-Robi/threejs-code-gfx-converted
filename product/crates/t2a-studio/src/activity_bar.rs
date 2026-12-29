use egui::{
    CornerRadius, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};
use t2a_types::{JobStatus, RendererMode};

use crate::channel_ops::truncate_chars;
use crate::fonts::{text_body, text_medium, text_mono_medium};
use crate::hardware_health::{evaluate_hardware_health, HealthLevel};
use crate::icons::{draw_icon, IconKind};
use crate::state::{LeftActivityTab, StudioBackend, StudioState};
use crate::theme::{
    badge_chip, card_frame, compact_icon_button, hairline_divider, palette_for,
    secondary_icon_button, section_heading, segmented_button, segmented_track_frame, StudioPalette,
};
use crate::top_bar::fixture_badge;

fn activity_icon_button(
    ui: &mut Ui,
    p: &StudioPalette,
    icon: IconKind,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 36.0), Sense::click());
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, CornerRadius::same(4), p.accent_tint);
        let bar = Rect::from_min_max(
            Pos2::new(rect.left() - 2.0, rect.top() + 5.0),
            Pos2::new(rect.left() + 0.5, rect.bottom() - 5.0),
        );
        painter.rect_filled(bar, CornerRadius::same(1), p.accent);
    } else if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), p.bg_hover);
    }
    let col = if active {
        p.accent
    } else if resp.hovered() {
        p.ink_primary
    } else {
        p.ink_muted
    };
    draw_icon(
        painter,
        Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        icon,
        col,
    );
    resp.on_hover_text(tooltip)
}

pub fn show_activity_bar(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let p = palette_for(state.theme_grade);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let items = [
            (LeftActivityTab::Create, IconKind::SparkPreset, "Create from a prompt"),
            (LeftActivityTab::Code, IconKind::CodeFile, "Code Studio (AST & Shader Editor)"),
            (
                LeftActivityTab::Fixtures,
                IconKind::Library,
                "Gold Fixtures Library (18 Curated Assets)",
            ),
            (
                LeftActivityTab::Scene,
                IconKind::SceneTree,
                "Scene Filter & Node Overrides",
            ),
            (
                LeftActivityTab::History,
                IconKind::History,
                "Baked Job History (SQLite)",
            ),
        ];
        for (tab, icon, tip) in items {
            let is_active = state.show_left_panel && state.left_activity == tab;
            if activity_icon_button(ui, p, icon, is_active, tip).clicked() {
                if is_active {
                    state.show_left_panel = false;
                } else {
                    state.left_activity = tab;
                    state.show_left_panel = true;
                    if tab == LeftActivityTab::Create { crate::creator_pane::open(state); }
                    if tab == LeftActivityTab::History {
                        backend.spawn_refresh_history();
                    }
                }
            }
        }

        let reserve = 114.0;
        let spacer = (ui.available_height() - reserve).max(8.0);
        ui.add_space(spacer);

        let health = evaluate_hardware_health(state.env_probe.as_ref(), state.probe_in_flight);
        let (hw_icon, hw_col) = match health.level {
            HealthLevel::Ready => (IconKind::HealthOk, p.pass),
            HealthLevel::Warning => (IconKind::HealthWarn, p.warn),
            HealthLevel::Error => (IconKind::HealthError, p.fail),
            HealthLevel::Probing => (IconKind::HealthProbe, p.signal),
        };
        let (hw_rect, hw_resp) = ui.allocate_exact_size(Vec2::new(40.0, 34.0), Sense::click());
        if state.show_hw_popover {
            ui.painter()
                .rect_filled(hw_rect, CornerRadius::same(4), p.accent_tint);
        } else if hw_resp.hovered() {
            ui.painter()
                .rect_filled(hw_rect, CornerRadius::same(4), p.bg_hover);
        }
        draw_icon(
            ui.painter(),
            Rect::from_center_size(hw_rect.center(), Vec2::splat(15.0)),
            hw_icon,
            hw_col,
        );
        state.hw_trigger_rect = Some(hw_resp.rect);
        if hw_resp
            .on_hover_text(format!(
                "Hardware Health: {} ({})",
                health.badge_label, health.detail
            ))
            .clicked()
        {
            state.show_hw_popover = !state.show_hw_popover;
            state.hw_popover_anchor = Some(Pos2::new(hw_rect.right() + 6.0, hw_rect.top() - 220.0));
        }

        if activity_icon_button(
            ui,
            p,
            IconKind::Settings,
            state.show_settings_modal,
            "Bake & Export Settings (Ctrl+,)",
        )
        .clicked()
        {
            state.show_settings_modal = !state.show_settings_modal;
        }
        if activity_icon_button(
            ui,
            p,
            IconKind::Help,
            state.show_shortcuts_modal,
            "Keyboard Shortcuts (F1)",
        )
        .clicked()
        {
            state.show_shortcuts_modal = true;
        }
    });
}

pub fn show_fixtures_browser(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    ui.horizontal(|ui| {
        section_heading(ui, p, "Gold Fixtures");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(text_mono_medium(
                format!("{} assets", state.fixtures.len()),
                11.5,
                p.ink_muted,
            ));
        });
    });
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        let search_w = (ui.available_width() - 32.0).max(120.0);
        ui.add_sized(
            Vec2::new(search_w, 26.0),
            TextEdit::singleline(&mut state.fixture_search)
                .hint_text("Filter fixtures by name or engine...")
                .font(crate::fonts::font_body(12.0)),
        );
        if !state.fixture_search.is_empty()
            && compact_icon_button(ui, p, IconKind::Close, "Clear search").clicked()
        {
            state.fixture_search.clear();
        }
    });
    ui.add_space(6.0);

    segmented_track_frame(p).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let modes = [
                (None, "All"),
                (Some(RendererMode::WebgpuTsl), "TSL"),
                (Some(RendererMode::R3f), "R3F"),
                (Some(RendererMode::Webgl2), "GL2"),
            ];
            for (mode_opt, lbl) in modes {
                if segmented_button(ui, p, lbl, state.fixture_filter_mode == mode_opt, 42.0)
                    .clicked()
                {
                    state.fixture_filter_mode = mode_opt;
                }
            }
        });
    });
    ui.add_space(8.0);

    let query = state.fixture_search.trim().to_ascii_lowercase();
    let mode_filter = state.fixture_filter_mode;
    let fixtures: Vec<_> = state
        .fixtures
        .iter()
        .filter(|desc| {
            let mode_ok = mode_filter.is_none_or(|m| m == desc.expected_renderer_mode);
            let q_ok = query.is_empty()
                || desc.id.to_ascii_lowercase().contains(&query)
                || desc.title.to_ascii_lowercase().contains(&query);
            mode_ok && q_ok
        })
        .cloned()
        .collect();

    let mut picked: Option<String> = None;
    ScrollArea::vertical()
        .id_salt("fixtures_browser_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if fixtures.is_empty() {
                ui.label(text_body("No matching gold fixtures.", 12.0, p.ink_muted));
                return;
            }
            for desc in fixtures {
                let is_sel =
                    desc.id == state.selected_fixture_id && state.source_file_path.is_none();
                let resp = egui::Frame::NONE
                    .fill(if is_sel { p.accent_tint } else { p.bg_card })
                    .stroke(Stroke::new(1.0, if is_sel { p.accent } else { p.border }))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let badge = fixture_badge(&desc);
                            let short_id = if desc.id.chars().count() <= 23 {
                                desc.id.clone()
                            } else {
                                format!("{}…", truncate_chars(&desc.id, 22))
                            };
                            ui.label(text_mono_medium(
                                short_id,
                                11.5,
                                if is_sel { p.accent } else { p.ink_primary },
                            ))
                            .on_hover_text(&desc.id);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    badge_chip(
                                        ui,
                                        badge,
                                        p.bg_recessed,
                                        p.ink_secondary,
                                        p.border_subtle,
                                    );
                                },
                            );
                        });
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(text_body(&desc.title, 11.5, p.ink_secondary)).wrap(),
                        );
                    })
                    .response
                    .interact(Sense::click());
                if resp.clicked() {
                    picked = Some(desc.id.clone());
                }
            }
        });
    if let Some(id) = picked {
        state.request_load_fixture(&id);
    }
}

pub fn show_history_browser(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let p = palette_for(state.theme_grade);
    ui.horizontal(|ui| {
        section_heading(ui, p, "Job History");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if compact_icon_button(ui, p, IconKind::Refresh, "Refresh SQLite job history").clicked()
            {
                backend.spawn_refresh_history();
            }
            if secondary_icon_button(ui, p, IconKind::FolderJob, "Load Dir", false)
                .on_hover_text("Load baked job directory from disk")
                .clicked()
            {
                state.open_job_folder_dialog();
            }
        });
    });
    ui.add_space(8.0);

    if let Some(err) = &state.history_error {
        ui.label(text_body(err, 12.0, p.fail));
        if state.job_history.is_empty() { return; }
        ui.label(text_body("Showing previously loaded jobs.", 12.0, p.ink_muted));
    } else if backend.manager.is_none() {
        ui.label(text_body("Job history is offline.", 12.0, p.ink_muted));
        if state.job_history.is_empty() { return; }
    }
    if state.job_history.is_empty() {
        card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(text_body("No recorded SQLite jobs yet.", 12.0, p.ink_muted));
            ui.add_space(6.0);
            if secondary_icon_button(ui, p, IconKind::Play, "Run First Bake", false).clicked() {
                state.trigger_bake(backend);
            }
        });
        return;
    }

    let mut load_dir = None;
    card_frame(p)
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("history_browser_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, row) in state.job_history.iter().enumerate() {
                        if idx > 0 {
                            ui.add_space(4.0);
                            hairline_divider(ui, p);
                            ui.add_space(4.0);
                        }
                        let badge_col = match row.parity_passed {
                            Some(true) => p.pass,
                            Some(false) => p.fail,
                            None if row.status == JobStatus::Completed => p.signal,
                            None => p.accent,
                        };
                        let flip_str = row
                            .flip_mean
                            .map(|f| format!("FLIP {f:.4}"))
                            .unwrap_or_else(|| format!("{:?}", row.status));
                        ui.horizontal(|ui| {
                            let short_name = if row.asset_name.chars().count() <= 18 {
                                row.asset_name.clone()
                            } else {
                                format!("{}…", truncate_chars(&row.asset_name, 17))
                            };
                            ui.label(text_medium(short_name, 12.0, p.ink_primary))
                                .on_hover_text(&row.asset_name);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(text_medium(
                                                "Load",
                                                11.5,
                                                p.ink_primary,
                                            ))
                                            .fill(p.bg_recessed)
                                            .stroke(Stroke::new(1.0, p.border))
                                            .corner_radius(CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        if let Some(ref mgr) = backend.manager {
                                            if let Ok(dir) =
                                                mgr.artifact_store().job_dir(&row.job_id)
                                            {
                                                load_dir = Some(dir);
                                            }
                                        }
                                    }
                                    ui.label(text_mono_medium(flip_str, 11.5, badge_col));
                                },
                            );
                        });
                    }
                });
        });
    if let Some(dir) = load_dir {
        state.load_job_from_dir(&dir);
    }
}
