use egui::{Align2, CornerRadius, MenuBar, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::fonts::{font_medium, font_mono_medium, text_medium};
use crate::icons::{draw_icon, IconKind};
use crate::presets::{BakePresetKind, CameraPreset};
use crate::state::{ConsoleDrawerTab, LeftActivityTab, StudioBackend, StudioState, WorkbenchTab};
use crate::theme::{
    apply_studio_theme, menu_action_item, menu_separator, menu_toggle_item, palette_for,
    StudioPalette, ThemeGrade,
};

pub use crate::app::handle_global_shortcuts;

fn menu_trigger_button(ui: &mut Ui, p: &StudioPalette, label: &str, content: impl FnOnce(&mut Ui)) {
    let text = text_medium(label, 12.5, p.ink_primary);
    ui.menu_button(text, |ui| {
        ui.set_min_width(228.0);
        content(ui);
    });
}

fn show_file_menu(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    menu_trigger_button(ui, p, "File", |ui| {
        ui.set_min_width(266.0);
        if menu_action_item(
            ui,
            p,
            Some(IconKind::FileNew),
            "New from Prompt...",
            "Ctrl+Shift+N",
            true,
        ) {
            state.request_design();
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::FileNew),
            "New Script from Template...",
            "Ctrl+N",
            true,
        ) {
            state.request_new_script();
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::FolderOpen),
            "Open Script...",
            "Ctrl+O",
            true,
        ) {
            state.request_open_script();
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::FolderJob),
            "Open Job Folder...",
            "Ctrl+Shift+O",
            true,
        ) {
            state.open_job_folder_dialog();
        }
        menu_separator(ui, p);
        if menu_action_item(ui, p, Some(IconKind::Save), "Save Script", "Ctrl+S", true) {
            state.save_active_script(false);
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Save),
            "Save Script As...",
            "Ctrl+Shift+S",
            true,
        ) {
            state.save_active_script(true);
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Refresh),
            "Revert to Fixture Baseline",
            "",
            !state.selected_fixture_id.is_empty(),
        ) {
            state.request_revert_fixture();
        }
        menu_separator(ui, p);
        ui.menu_button(
            text_medium("Load Gold Fixture", 12.5, p.ink_primary),
            |ui| {
                ui.set_min_width(248.0);
                let fixtures = state.fixtures.clone();
                for desc in fixtures {
                    let checked = desc.id == state.selected_fixture_id;
                    if menu_toggle_item(ui, p, checked, &desc.id, "") {
                        state.request_load_fixture(&desc.id);
                    }
                }
            },
        );
    });
}

fn show_edit_menu(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    menu_trigger_button(ui, p, "Edit", |ui| {
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Search),
            "Find in Code Editor...",
            "Ctrl+F",
            true,
        ) {
            state.show_left_panel = true;
            state.left_activity = LeftActivityTab::Code;
            state.code_find_open = true;
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Refresh),
            "Re-Analyze Code AST",
            "F6",
            true,
        ) {
            state.reanalyze_code();
            state.status_banner = Some("AST capabilities re-analyzed".to_string());
        }
        if menu_action_item(ui, p, Some(IconKind::Copy), "Copy Active Script", "", true) {
            let (name, text) = state.active_document();
            ui.ctx().copy_text(text.to_owned());
            state.status_banner = Some(format!("Copied {name} to clipboard"));
        }
        menu_separator(ui, p);
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Settings),
            "Bake & Export Settings...",
            "Ctrl+,",
            true,
        ) {
            state.show_settings_modal = true;
        }
    });
}

fn show_view_menu(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    menu_trigger_button(ui, p, "View", |ui| {
        if menu_toggle_item(ui, p, state.show_left_panel, "Left Sidebar", "Ctrl+B") {
            state.show_left_panel = !state.show_left_panel;
        }
        if menu_toggle_item(ui, p, state.show_right_panel, "Right Inspector", "Ctrl+I") {
            state.show_right_panel = !state.show_right_panel;
        }
        if menu_toggle_item(
            ui,
            p,
            state.show_console_drawer,
            "Telemetry & Diagnostics Drawer",
            "Ctrl+J",
        ) {
            state.show_console_drawer = !state.show_console_drawer;
        }
        menu_separator(ui, p);
        let tabs = [
            (WorkbenchTab::Viewport3D, "Ctrl+1"),
            (WorkbenchTab::SkeletonXRay, "Ctrl+2"),
            (WorkbenchTab::ParityDiff, "Ctrl+3"),
            (WorkbenchTab::UvAtlasPbr, "Ctrl+4"),
            (WorkbenchTab::OutputsRecipe, "Ctrl+5"),
        ];
        for (tab, sc) in tabs {
            if menu_toggle_item(ui, p, state.active_tab == tab, tab.label(), sc) {
                state.active_tab = tab;
            }
        }
        menu_separator(ui, p);
        ui.menu_button(text_medium("Camera Presets", 12.5, p.ink_primary), |ui| {
            ui.set_min_width(210.0);
            for preset in CameraPreset::ALL {
                if menu_action_item(
                    ui,
                    p,
                    Some(IconKind::Camera),
                    preset.label(),
                    preset.shortcut(),
                    true,
                ) {
                    state.apply_camera_preset(preset);
                }
            }
        });
        if menu_toggle_item(
            ui,
            p,
            state.render_params.show_grid,
            "Show Viewport Floor Grid",
            "",
        ) {
            state.render_params.show_grid = !state.render_params.show_grid;
        }
        menu_separator(ui, p);
        let is_dark = state.theme_grade == ThemeGrade::Dark;
        if menu_toggle_item(ui, p, is_dark, "Dark Companion Theme", "Ctrl+Shift+T") {
            state.theme_grade = state.theme_grade.toggle();
            apply_studio_theme(ui.ctx(), state.theme_grade);
        }
    });
}

fn show_pipeline_menu(
    ui: &mut Ui,
    state: &mut StudioState,
    backend: &StudioBackend,
    p: &StudioPalette,
) {
    menu_trigger_button(ui, p, "Pipeline", |ui| {
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Play),
            "Translate & Bake",
            "F5",
            !state.is_running_job,
        ) {
            state.trigger_bake(backend);
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Stop),
            "Cancel Running Bake",
            "",
            state.cancellable_job_id().is_some(),
        ) {
            if let Some(job_id) = state.cancellable_job_id() {
                backend.spawn_cancel(job_id.to_owned());
            }
        }
        menu_separator(ui, p);
        ui.menu_button(
            text_medium("Quick Bake Presets", 12.5, p.ink_primary),
            |ui| {
                ui.set_min_width(236.0);
                let active_preset = BakePresetKind::detect(&state.options);
                for preset in BakePresetKind::ALL_NAMED {
                    if menu_toggle_item(ui, p, active_preset == preset, preset.label(), "") {
                        preset.apply_to(&mut state.options);
                        state.status_banner = Some(format!("Applied preset: {}", preset.label()));
                    }
                }
            },
        );
        if menu_action_item(
            ui,
            p,
            Some(IconKind::CloudCompute),
            "Colab G4 / L4 Batch Offload...",
            "",
            true,
        ) {
            state.colab_modal.open = true;
            state.colab_modal.regenerate_preview();
        }
        menu_separator(ui, p);
        if menu_action_item(
            ui,
            p,
            Some(IconKind::HealthProbe),
            "Hardware & Toolchain Health...",
            "F8",
            true,
        ) {
            state.show_hw_popover = !state.show_hw_popover;
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Terminal),
            "Show Diagnostics Console",
            "",
            true,
        ) {
            state.show_console_drawer = true;
            state.console_tab = ConsoleDrawerTab::Diagnostics;
        }
        if menu_action_item(ui, p, Some(IconKind::History), "Open Job History", "", true) {
            state.show_left_panel = true;
            state.left_activity = LeftActivityTab::History;
            backend.spawn_refresh_history();
        }
    });
}

fn show_help_menu(ui: &mut Ui, state: &mut StudioState, p: &StudioPalette) {
    menu_trigger_button(ui, p, "Help", |ui| {
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Search),
            "Command Palette...",
            "Ctrl+K",
            true,
        ) {
            state.command_palette_open = true;
            state.command_palette_just_opened = true;
        }
        if menu_action_item(
            ui,
            p,
            Some(IconKind::Help),
            "Keyboard Shortcuts Reference...",
            "F1",
            true,
        ) {
            state.show_shortcuts_modal = true;
        }
        menu_separator(ui, p);
        if menu_action_item(ui, p, None, "About Three2Asset Studio", "", true) {
            state.show_about_modal = true;
        }
    });
}

fn render_command_trigger(ui: &mut Ui, p: &StudioPalette, compact: bool) -> egui::Response {
    let w = if compact { 164.0 } else { 244.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    let fill = if resp.hovered() {
        p.bg_hover
    } else {
        p.bg_card
    };
    let border = if resp.hovered() {
        p.border_strong
    } else {
        p.border
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    draw_icon(
        painter,
        Rect::from_center_size(
            Pos2::new(rect.left() + 12.0, rect.center().y),
            Vec2::splat(11.5),
        ),
        IconKind::Search,
        p.ink_muted,
    );
    let prompt = if compact {
        "Commands..."
    } else {
        "Search commands & fixtures..."
    };
    let g = painter.layout_no_wrap(prompt.to_string(), font_medium(11.5), p.ink_muted);
    painter.galley(
        Pos2::new(rect.left() + 23.0, rect.center().y - g.rect.height() * 0.5),
        g,
        p.ink_muted,
    );
    painter.text(
        Pos2::new(rect.right() - 7.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "Ctrl+K",
        font_mono_medium(10.5),
        p.ink_dim,
    );
    resp.on_hover_text("Open Command Palette (Ctrl+K)")
}

pub fn show_menu_bar(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let p = palette_for(state.theme_grade);
    ui.set_height(28.0);
    let compact = ui.available_width() < 1120.0;
    ui.horizontal_centered(|ui| {
        MenuBar::new().ui(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            show_file_menu(ui, state, p);
            show_edit_menu(ui, state, p);
            show_view_menu(ui, state, p);
            show_pipeline_menu(ui, state, backend, p);
            show_help_menu(ui, state, p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if render_command_trigger(ui, p, compact).clicked() {
                    state.command_palette_open = true;
                    state.command_palette_just_opened = true;
                    state.command_palette_idx = 0;
                }
            });
        });
    });
}
