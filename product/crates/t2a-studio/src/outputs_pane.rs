use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use egui::{CornerRadius, Frame, Margin, ScrollArea, Stroke, TextEdit, Ui};

use crate::channel_ops::truncate_chars;
use crate::fonts::{text_body, text_medium, text_mono, text_mono_medium};
use crate::state::StudioState;
use crate::syntax::{highlight_code_layout_job, mono_no_ligature_layout_job};
use crate::theme::{
    hairline_divider, section_heading, tab_button, BG_CODE, BG_ELEVATED, BG_PANEL, BORDER, BRONZE,
    EMERALD, ICE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.2} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(parent) = path.parent() {
            let _ = Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

pub fn show_outputs_pane(ui: &mut Ui, state: &mut StudioState) {
    let Some(ref job) = state.loaded_job else {
        ui.centered_and_justified(|ui| {
            ui.label(text_body(
                "No job outputs loaded yet. Run Translate & Bake or pick a job from History.",
                13.0,
                TEXT_MUTED,
            ));
        });
        return;
    };

    let job_dir = job.job_dir.clone();
    let files = job.output_files.clone();
    let recipe_json = job.recipe_json_text.clone();
    let ps1_text = job.reproduce_ps1_text.clone();
    let sh_text = job.reproduce_sh_text.clone();
    let manifest_json = job
        .manifest
        .as_ref()
        .and_then(|m| serde_json::to_string_pretty(m).ok());
    let cli_cmd = job
        .recipe
        .as_ref()
        .map(|r| r.cli_command.clone())
        .unwrap_or_default();

    ui.horizontal(|ui| {
        section_heading(ui, "Exported Artifacts & Presets");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(text_medium("Open Folder", 12.0, ICE))
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(4)),
                )
                .clicked()
            {
                reveal_in_file_manager(&job_dir);
            }
            if ui
                .add(
                    egui::Button::new(text_medium("Copy Path", 12.0, TEXT_SECONDARY))
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(4)),
                )
                .clicked()
            {
                ui.ctx().copy_text(job_dir.display().to_string());
                state.status_banner = Some("Copied job directory path".to_string());
            }
            ui.label(text_mono_medium(format!("{} files", files.len()), 12.0, EMERALD));
        });
    });
    ui.add_space(6.0);

    let mut grouped: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for entry in files {
        grouped.entry(entry.group.clone()).or_default().push(entry);
    }

    let list_h = (ui.available_height() * 0.44).max(140.0);
    Frame::NONE
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("outputs_files_scroll")
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (group, entries) in &grouped {
                        ui.label(text_medium(group, 12.5, BRONZE));
                        ui.add_space(2.0);
                        for entry in entries {
                            ui.horizontal(|ui| {
                                let short_path = if entry.relative_path.chars().count() <= 46 {
                                    entry.relative_path.clone()
                                } else {
                                    format!("{}…", truncate_chars(&entry.relative_path, 45))
                                };
                                ui.label(text_mono(short_path, 12.0, TEXT_PRIMARY))
                                    .on_hover_text(&entry.relative_path);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button(text_medium("Reveal", 11.5, ICE)).clicked() {
                                        reveal_in_file_manager(&entry.full_path);
                                    }
                                    if ui.small_button(text_medium("Copy", 11.5, TEXT_SECONDARY)).clicked() {
                                        ui.ctx().copy_text(entry.full_path.display().to_string());
                                        state.status_banner = Some(format!("Copied {}", entry.relative_path));
                                    }
                                    ui.label(text_mono(format_bytes(entry.byte_size), 11.5, TEXT_MUTED));
                                });
                            });
                        }
                        ui.add_space(6.0);
                    }
                });
        });

    ui.add_space(8.0);
    hairline_divider(ui);
    ui.add_space(6.0);
    if !cli_cmd.is_empty() {
        let cli_box_w = ui.available_width().max(180.0);
        ui.horizontal(|ui| {
            ui.label(text_medium("CLI Repro", 12.0, TEXT_MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(text_medium("Copy", 11.5, TEXT_SECONDARY)).clicked() {
                    ui.ctx().copy_text(cli_cmd.clone());
                    state.status_banner = Some("Copied CLI reproduce command".to_string());
                }
            });
        });
        ui.add_space(3.0);
        Frame::NONE
            .fill(BG_CODE)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                let inner_w = (cli_box_w - 16.0).max(120.0);
                ui.set_max_width(inner_w);
                ui.set_min_width(inner_w);
                ui.label(mono_no_ligature_layout_job(&cli_cmd, 11.5, EMERALD, inner_w));
            });
        ui.add_space(6.0);
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let tabs = ["recipe.json", "manifest.json", "reproduce.ps1", "reproduce.sh"];
        for (idx, lbl) in tabs.iter().enumerate() {
            if tab_button(ui, lbl, state.selected_recipe_tab == idx).clicked() {
                state.selected_recipe_tab = idx;
            }
        }
    });
    ui.add_space(6.0);

    let mut viewer_text = match state.selected_recipe_tab {
        0 => recipe_json.unwrap_or_else(|| "recipe.json not present in job directory.".to_string()),
        1 => manifest_json.unwrap_or_else(|| "manifest.json not present in job directory.".to_string()),
        2 => ps1_text.unwrap_or_else(|| "reproduce.ps1 not present in job directory.".to_string()),
        _ => sh_text.unwrap_or_else(|| "reproduce.sh not present in job directory.".to_string()),
    };

    Frame::NONE
        .fill(BG_CODE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt("recipe_code_viewer")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                        let job = highlight_code_layout_job(text.as_str(), 12.0, f32::INFINITY);
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    ui.add(
                        TextEdit::multiline(&mut viewer_text)
                            .code_editor()
                            .frame(Frame::NONE)
                            .interactive(false)
                            .desired_width(f32::INFINITY)
                            .layouter(&mut layouter),
                    );
                });
        });
}
