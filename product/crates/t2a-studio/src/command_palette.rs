use egui::{
    Align2, Area, Color32, CornerRadius, Id, Key, Margin, Order, Pos2, Rect, ScrollArea, Sense,
    Stroke, StrokeKind, TextEdit, Vec2,
};

use crate::fonts::{font_body, font_medium, font_mono_medium, text_body, text_medium};
use crate::icons::{draw_icon, IconKind};
use crate::presets::{BakePresetKind, CameraPreset};
use crate::state::{LeftActivityTab, StudioBackend, StudioState, WorkbenchTab};
use crate::theme::{apply_studio_theme, compact_icon_button, hairline_divider, palette_for};

#[derive(Clone)]
enum PaletteAction {
    NewScript,
    OpenScript,
    OpenJobDir,
    SaveScript,
    Bake,
    Reanalyze,
    OpenSettings,
    OpenColab,
    ToggleHw,
    ToggleLeftPanel,
    ToggleRightPanel,
    ToggleConsole,
    ToggleTheme,
    ToggleGrid,
    ShowShortcuts,
    ShowTab(WorkbenchTab),
    ShowActivity(LeftActivityTab),
    ApplyPreset(BakePresetKind),
    ApplyCamera(CameraPreset),
    LoadFixture(String),
}

struct PaletteEntry {
    icon: IconKind,
    category: &'static str,
    label: String,
    shortcut: &'static str,
    action: PaletteAction,
}

fn collect_entries(state: &StudioState) -> Vec<PaletteEntry> {
    let mut items = vec![
        PaletteEntry { icon: IconKind::Play, category: "Pipeline", label: "Translate & Bake Active Script".into(), shortcut: "F5", action: PaletteAction::Bake },
        PaletteEntry { icon: IconKind::Refresh, category: "Pipeline", label: "Re-Analyze Code AST Capabilities".into(), shortcut: "F6", action: PaletteAction::Reanalyze },
        PaletteEntry { icon: IconKind::FileNew, category: "File", label: "New Script from Template...".into(), shortcut: "Ctrl+N", action: PaletteAction::NewScript },
        PaletteEntry { icon: IconKind::FolderOpen, category: "File", label: "Open Script File...".into(), shortcut: "Ctrl+O", action: PaletteAction::OpenScript },
        PaletteEntry { icon: IconKind::FolderJob, category: "File", label: "Open Baked Job Directory...".into(), shortcut: "Ctrl+Shift+O", action: PaletteAction::OpenJobDir },
        PaletteEntry { icon: IconKind::Save, category: "File", label: "Save Active Script".into(), shortcut: "Ctrl+S", action: PaletteAction::SaveScript },
        PaletteEntry { icon: IconKind::Settings, category: "Settings", label: "Bake & Export Settings...".into(), shortcut: "Ctrl+,", action: PaletteAction::OpenSettings },
        PaletteEntry { icon: IconKind::CloudCompute, category: "Pipeline", label: "Colab G4 / L4 Batch Offload...".into(), shortcut: "", action: PaletteAction::OpenColab },
        PaletteEntry { icon: IconKind::HealthProbe, category: "System", label: "Hardware & Toolchain Health...".into(), shortcut: "F8", action: PaletteAction::ToggleHw },
        PaletteEntry { icon: IconKind::PanelLeft, category: "View", label: "Toggle Left Sidebar".into(), shortcut: "Ctrl+B", action: PaletteAction::ToggleLeftPanel },
        PaletteEntry { icon: IconKind::PanelRight, category: "View", label: "Toggle Right Inspector".into(), shortcut: "Ctrl+I", action: PaletteAction::ToggleRightPanel },
        PaletteEntry { icon: IconKind::PanelBottom, category: "View", label: "Toggle Telemetry Console Drawer".into(), shortcut: "Ctrl+J", action: PaletteAction::ToggleConsole },
        PaletteEntry { icon: IconKind::Grid, category: "View", label: "Toggle Viewport Floor Grid".into(), shortcut: "", action: PaletteAction::ToggleGrid },
        PaletteEntry { icon: IconKind::ThemeDark, category: "Theme", label: "Toggle Light / Dark Studio Theme".into(), shortcut: "Ctrl+Shift+T", action: PaletteAction::ToggleTheme },
        PaletteEntry { icon: IconKind::Help, category: "Help", label: "Keyboard Shortcuts Reference...".into(), shortcut: "F1", action: PaletteAction::ShowShortcuts },
        PaletteEntry { icon: IconKind::Cube, category: "Tab", label: "Switch to 3D Asset Viewport".into(), shortcut: "Ctrl+1", action: PaletteAction::ShowTab(WorkbenchTab::Viewport3D) },
        PaletteEntry { icon: IconKind::Skeleton, category: "Tab", label: "Switch to Proto-Skeleton X-Ray".into(), shortcut: "Ctrl+2", action: PaletteAction::ShowTab(WorkbenchTab::SkeletonXRay) },
        PaletteEntry { icon: IconKind::SplitDiff, category: "Tab", label: "Switch to 1:1 Parity Diff".into(), shortcut: "Ctrl+3", action: PaletteAction::ShowTab(WorkbenchTab::ParityDiff) },
        PaletteEntry { icon: IconKind::UvGrid, category: "Tab", label: "Switch to UV Atlas & PBR".into(), shortcut: "Ctrl+4", action: PaletteAction::ShowTab(WorkbenchTab::UvAtlasPbr) },
        PaletteEntry { icon: IconKind::Outputs, category: "Tab", label: "Switch to Outputs & Recipe".into(), shortcut: "Ctrl+5", action: PaletteAction::ShowTab(WorkbenchTab::OutputsRecipe) },
        PaletteEntry { icon: IconKind::Library, category: "Sidebar", label: "Browse Gold Fixtures Library".into(), shortcut: "", action: PaletteAction::ShowActivity(LeftActivityTab::Fixtures) },
        PaletteEntry { icon: IconKind::SceneTree, category: "Sidebar", label: "Inspect Scene Filter Nodes".into(), shortcut: "", action: PaletteAction::ShowActivity(LeftActivityTab::Scene) },
        PaletteEntry { icon: IconKind::History, category: "Sidebar", label: "Browse Baked Job History".into(), shortcut: "", action: PaletteAction::ShowActivity(LeftActivityTab::History) },
    ];
    for preset in BakePresetKind::ALL_NAMED {
        items.push(PaletteEntry {
            icon: IconKind::SparkPreset,
            category: "Preset",
            label: format!("Apply Bake Preset: {}", preset.label()),
            shortcut: "",
            action: PaletteAction::ApplyPreset(preset),
        });
    }
    for cam in CameraPreset::ALL {
        items.push(PaletteEntry {
            icon: IconKind::Camera,
            category: "Camera",
            label: format!("Camera View: {}", cam.label()),
            shortcut: cam.shortcut(),
            action: PaletteAction::ApplyCamera(cam),
        });
    }
    for desc in &state.fixtures {
        items.push(PaletteEntry {
            icon: IconKind::CodeFile,
            category: "Fixture",
            label: format!("Load Fixture: {} — {}", desc.id, desc.title),
            shortcut: "",
            action: PaletteAction::LoadFixture(desc.id.clone()),
        });
    }
    items
}

fn execute_palette_action(
    ctx: &egui::Context,
    state: &mut StudioState,
    backend: &StudioBackend,
    action: PaletteAction,
) {
    match action {
        PaletteAction::NewScript => state.request_new_script(),
        PaletteAction::OpenScript => state.request_open_script(),
        PaletteAction::OpenJobDir => state.open_job_folder_dialog(),
        PaletteAction::SaveScript => {
            state.save_active_script(false);
        }
        PaletteAction::Bake => {
            if !state.is_running_job {
                state.trigger_bake(backend);
            }
        }
        PaletteAction::Reanalyze => {
            state.reanalyze_code();
            state.status_banner = Some("AST capabilities re-analyzed".to_string());
        }
        PaletteAction::OpenSettings => state.show_settings_modal = true,
        PaletteAction::OpenColab => {
            state.colab_modal.open = true;
            state.colab_modal.regenerate_preview();
        }
        PaletteAction::ToggleHw => state.show_hw_popover = !state.show_hw_popover,
        PaletteAction::ToggleLeftPanel => state.show_left_panel = !state.show_left_panel,
        PaletteAction::ToggleRightPanel => state.show_right_panel = !state.show_right_panel,
        PaletteAction::ToggleConsole => state.show_console_drawer = !state.show_console_drawer,
        PaletteAction::ToggleTheme => {
            state.theme_grade = state.theme_grade.toggle();
            apply_studio_theme(ctx, state.theme_grade);
        }
        PaletteAction::ToggleGrid => state.render_params.show_grid = !state.render_params.show_grid,
        PaletteAction::ShowShortcuts => state.show_shortcuts_modal = true,
        PaletteAction::ShowTab(tab) => state.active_tab = tab,
        PaletteAction::ShowActivity(act) => {
            state.left_activity = act;
            state.show_left_panel = true;
            if act == LeftActivityTab::History {
                backend.spawn_refresh_history();
            }
        }
        PaletteAction::ApplyPreset(preset) => {
            preset.apply_to(&mut state.options);
            state.status_banner = Some(format!("Applied preset: {}", preset.label()));
        }
        PaletteAction::ApplyCamera(cam) => state.apply_camera_preset(cam),
        PaletteAction::LoadFixture(id) => state.request_load_fixture(&id),
    }
}

pub fn show_command_palette(
    ctx: &egui::Context,
    state: &mut StudioState,
    backend: &StudioBackend,
) {
    if !state.command_palette_open {
        return;
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.command_palette_open = false;
        return;
    }

    let p = palette_for(state.theme_grade);
    let screen = ctx.content_rect();
    let scrim = if p.is_dark {
        Color32::from_rgba_unmultiplied(6, 7, 9, 168)
    } else {
        Color32::from_rgba_unmultiplied(11, 12, 14, 96)
    };
    let backdrop = Area::new(Id::NULL.with("t2a_cmd_palette_scrim"))
        .order(Order::Middle)
        .fade_in(false)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, scrim);
            resp
        })
        .inner;
    if backdrop.clicked() {
        state.command_palette_open = false;
        return;
    }

    let (move_down, move_up, accept) = ctx.input(|i| {
        (
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::Enter),
        )
    });
    let mut chosen: Option<PaletteAction> = None;
    let box_w = 560.0_f32.min((screen.width() - 32.0).max(360.0));
    let pos = Pos2::new((screen.center().x - box_w * 0.5).max(16.0), (screen.top() + 72.0).max(24.0));

    Area::new(Id::NULL.with("t2a_cmd_palette_modal"))
        .order(Order::Foreground)
        .fade_in(false)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            crate::theme::popover_frame(p).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(box_w);
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    draw_icon(ui.painter(), ir, IconKind::Search, p.accent);
                    let input_w = (box_w - 60.0).max(200.0);
                    let resp = ui.add_sized(
                        Vec2::new(input_w, 28.0),
                        TextEdit::singleline(&mut state.command_palette_query)
                            .hint_text("Type a command, preset, camera view, or fixture...")
                            .font(font_body(13.0)),
                    );
                    if state.command_palette_just_opened {
                        resp.request_focus();
                        state.command_palette_just_opened = false;
                    }
                    if resp.changed() {
                        state.command_palette_idx = 0;
                    }
                    if compact_icon_button(ui, p, IconKind::Close, "Close (Esc)").clicked() {
                        state.command_palette_open = false;
                    }
                });

                let q = state.command_palette_query.trim().to_ascii_lowercase();
                let filtered: Vec<PaletteEntry> = collect_entries(state)
                    .into_iter()
                    .filter(|e| {
                        q.is_empty()
                            || e.label.to_ascii_lowercase().contains(&q)
                            || e.category.to_ascii_lowercase().contains(&q)
                    })
                    .collect();

                if !filtered.is_empty() {
                    state.command_palette_idx = state.command_palette_idx.min(filtered.len() - 1);
                } else {
                    state.command_palette_idx = 0;
                }

                if move_down && !filtered.is_empty() {
                    state.command_palette_idx = (state.command_palette_idx + 1) % filtered.len();
                }
                if move_up && !filtered.is_empty() {
                    state.command_palette_idx = (state.command_palette_idx + filtered.len() - 1) % filtered.len();
                }

                if accept && !filtered.is_empty() {
                    chosen = Some(filtered[state.command_palette_idx].action.clone());
                }

                ui.add_space(6.0);
                hairline_divider(ui, p);
                ui.add_space(6.0);

                ScrollArea::vertical()
                    .id_salt("cmd_palette_list")
                    .max_height(320.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            ui.label(text_body("No matching commands or fixtures.", 12.5, p.ink_muted));
                            return;
                        }
                        for (idx, entry) in filtered.iter().enumerate() {
                            let selected = idx == state.command_palette_idx;
                            let row_w = ui.available_width().max(260.0);
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 30.0), Sense::click());
                            let painter = ui.painter();
                            if selected {
                                painter.rect_filled(rect, CornerRadius::same(4), p.accent_tint);
                                painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, p.accent), StrokeKind::Inside);
                            } else if resp.hovered() {
                                painter.rect_filled(rect, CornerRadius::same(4), p.bg_hover);
                            }
                            draw_icon(
                                painter,
                                Rect::from_center_size(Pos2::new(rect.left() + 16.0, rect.center().y), Vec2::splat(13.0)),
                                entry.icon,
                                if selected { p.accent } else { p.ink_secondary },
                            );
                            painter.text(
                                Pos2::new(rect.left() + 34.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                entry.category,
                                font_mono_medium(10.5),
                                p.ink_muted,
                            );
                            let label_left = rect.left() + 94.0;
                            let shortcut_reserve = if entry.shortcut.is_empty() { 12.0 } else { 88.0 };
                            let label_max_x = (rect.right() - shortcut_reserve).max(label_left + 40.0);
                            let clip_r = Rect::from_min_max(
                                Pos2::new(label_left, rect.top()),
                                Pos2::new(label_max_x, rect.bottom()),
                            );
                            let lbl_g = painter.layout_no_wrap(
                                entry.label.clone(),
                                font_medium(12.5),
                                if selected { p.ink_primary } else { p.ink_secondary },
                            );
                            ui.painter().with_clip_rect(clip_r).galley(
                                Pos2::new(label_left, rect.center().y - lbl_g.rect.height() * 0.5),
                                lbl_g,
                                p.ink_primary,
                            );
                            if !entry.shortcut.is_empty() {
                                painter.text(
                                    Pos2::new(rect.right() - 10.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    entry.shortcut,
                                    font_mono_medium(11.0),
                                    p.ink_muted,
                                );
                            }
                            if resp.clicked() {
                                chosen = Some(entry.action.clone());
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.label(text_medium(
                    "Up/Down select  ·  Enter run  ·  Esc close",
                    11.0,
                    p.ink_dim,
                ));
            });
        });

    if let Some(action) = chosen {
        state.command_palette_open = false;
        execute_palette_action(ctx, state, backend, action);
    }
}
