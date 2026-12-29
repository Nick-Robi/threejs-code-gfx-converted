use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use egui::{CornerRadius, Frame, Margin, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2};

use crate::channel_ops::truncate_chars;
use crate::fonts::{font_body, text_body, text_medium, text_mono, text_mono_medium};
use crate::icons::IconKind;
use crate::state::StudioState;
use crate::syntax::{highlight_code_layout_job_with_palette, mono_no_ligature_layout_job};
use crate::theme::{
    card_frame, compact_icon_button, hairline_divider, palette_for, section_heading,
    secondary_icon_button, segmented_button, segmented_track_frame,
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

fn file_manager_command(path: &Path, reveal: bool) -> Command {
    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("explorer.exe");
        if reveal {
            let mut selection = std::ffi::OsString::from("/select,");
            selection.push(path);
            command.arg(selection);
        } else {
            command.arg(path);
        }
        command
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        if reveal { command.arg("-R"); }
        command.arg(path);
        command
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let mut command = Command::new("xdg-open");
        command.arg(if reveal { path.parent().unwrap_or(path) } else { path });
        command
    }
}

pub fn show_outputs_pane(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    let Some(ref job) = state.loaded_job else {
        ui.centered_and_justified(|ui| {
            ui.label(text_body(
                "No job outputs loaded yet. Run Translate & Bake or pick a job from History.",
                13.0,
                p.ink_muted,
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
    let total_files = files.len();

    ui.horizontal(|ui| {
        section_heading(ui, p, "Exported Artifacts & Presets");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if secondary_icon_button(ui, p, IconKind::FolderOpen, "Open Folder", false).clicked() {
                let _ = file_manager_command(&job_dir, false).spawn();
            }
            if secondary_icon_button(ui, p, IconKind::Copy, "Copy Path", false).clicked() {
                ui.ctx().copy_text(job_dir.display().to_string());
                state.status_banner = Some("Copied job directory path".to_string());
            }
            ui.label(text_mono_medium(format!("{total_files} files"), 12.0, p.pass));
        });
    });
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        ui.add_sized(
            Vec2::new(188.0, 24.0),
            TextEdit::singleline(&mut state.outputs_search)
                .hint_text("Filter artifact files...")
                .font(font_body(12.0)),
        );
        if !state.outputs_search.is_empty()
            && compact_icon_button(ui, p, IconKind::Close, "Clear artifact filter").clicked()
        {
            state.outputs_search.clear();
        }
        segmented_track_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (grp_opt, lbl) in [
                    (None, "All"),
                    (Some("Canonical"), "Canonical"),
                    (Some("Engine Presets"), "Exports"),
                    (Some("14-View QA"), "QA"),
                ] {
                    let sel = state.outputs_group_filter.as_deref() == grp_opt;
                    if segmented_button(ui, p, lbl, sel, 0.0).clicked() {
                        state.outputs_group_filter = grp_opt.map(str::to_string);
                    }
                }
            });
        });
    });
    ui.add_space(6.0);

    let query = state.outputs_search.trim().to_ascii_lowercase();
    let grp_filter = state.outputs_group_filter.as_deref();
    let mut grouped: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for entry in files {
        let g_ok = grp_filter.is_none_or(|g| g == entry.group);
        let q_ok = query.is_empty() || entry.relative_path.to_ascii_lowercase().contains(&query);
        if g_ok && q_ok {
            grouped.entry(entry.group.clone()).or_default().push(entry);
        }
    }

    let list_h = (ui.available_height() * 0.36).max(120.0);
    card_frame(p).show(ui, |ui| {
        ScrollArea::vertical()
            .id_salt("outputs_files_scroll")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if grouped.is_empty() {
                    ui.label(text_body("No artifacts match the active filter.", 12.0, p.ink_muted));
                    return;
                }
                for (group_idx, (group, entries)) in grouped.iter().enumerate() {
                    if group_idx > 0 {
                        ui.add_space(6.0);
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (pip_rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                        ui.painter().rect_filled(pip_rect, CornerRadius::same(1), p.accent);
                        ui.label(text_medium(format!("{group} ({})", entries.len()), 12.5, p.ink_primary));
                    });
                    ui.add_space(3.0);
                    for entry in entries {
                        ui.horizontal(|ui| {
                            let short_path = if entry.relative_path.chars().count() <= 46 {
                                entry.relative_path.clone()
                            } else {
                                format!("{}…", truncate_chars(&entry.relative_path, 45))
                            };
                            ui.label(text_mono(short_path, 12.0, p.ink_secondary))
                                .on_hover_text(&entry.relative_path);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button(text_medium("Reveal", 11.5, p.accent)).clicked() {
                                    let _ = file_manager_command(&entry.full_path, true).spawn();
                                }
                                if ui.small_button(text_medium("Copy", 11.5, p.ink_secondary)).clicked() {
                                    ui.ctx().copy_text(entry.full_path.display().to_string());
                                    state.status_banner = Some(format!("Copied {}", entry.relative_path));
                                }
                                ui.label(text_mono(format_bytes(entry.byte_size), 11.5, p.ink_muted));
                            });
                        });
                    }
                }
            });
    });

    ui.add_space(6.0);
    hairline_divider(ui, p);
    ui.add_space(6.0);
    if !cli_cmd.is_empty() {
        let cli_box_w = ui.available_width().max(180.0);
        ui.horizontal(|ui| {
            ui.label(text_medium("CLI Repro", 12.0, p.ink_muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(text_medium("Copy", 11.5, p.ink_secondary)).clicked() {
                    ui.ctx().copy_text(cli_cmd.clone());
                    state.status_banner = Some("Copied CLI reproduce command".to_string());
                }
            });
        });
        ui.add_space(3.0);
        Frame::NONE
            .fill(p.bg_code)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                let inner_w = (cli_box_w - 20.0).max(120.0);
                ui.set_max_width(inner_w);
                ui.set_min_width(inner_w);
                ui.label(mono_no_ligature_layout_job(&cli_cmd, 11.5, p.ink_primary, inner_w));
            });
        ui.add_space(6.0);
    }

    segmented_track_frame(p).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let tabs = ["recipe.json", "manifest.json", "reproduce.ps1", "reproduce.sh"];
            for (idx, lbl) in tabs.iter().enumerate() {
                if segmented_button(ui, p, lbl, state.selected_recipe_tab == idx, 0.0).clicked() {
                    state.selected_recipe_tab = idx;
                }
            }
        });
    });
    ui.add_space(6.0);

    for error in job.sidecar_errors.values() {
        ui.label(text_body(error, 12.0, p.fail));
    }
    let unavailable = |file: &str| {
        job.sidecar_errors.get(file).cloned()
            .unwrap_or_else(|| format!("{file} not present in job directory."))
    };
    let mut viewer_text = match state.selected_recipe_tab {
        0 => recipe_json.unwrap_or_else(|| unavailable("recipe.json")),
        1 => manifest_json.unwrap_or_else(|| unavailable("manifest.json")),
        2 => ps1_text.unwrap_or_else(|| unavailable("reproduce.ps1")),
        _ => sh_text.unwrap_or_else(|| unavailable("reproduce.sh")),
    };

    Frame::NONE
        .fill(p.bg_code)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt("recipe_code_viewer")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                        let job = highlight_code_layout_job_with_palette(text.as_str(), 12.0, f32::INFINITY, p);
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

#[test]
fn audit_studio_open_folder_differs_from_reveal() {
    let dir = Path::new("parent").join("job with spaces");
    let file = dir.join("asset.glb");
    let folder = file_manager_command(&dir, false);
    assert_eq!(folder.get_args().collect::<Vec<_>>(), [dir.as_os_str()]);
    let reveal = file_manager_command(&file, true);
    let args: Vec<_> = reveal.get_args().collect();
    #[cfg(target_os = "windows")]
    assert_eq!(args[0].to_string_lossy(), format!("/select,{}", file.display()));
    #[cfg(target_os = "macos")]
    assert_eq!(args, [std::ffi::OsStr::new("-R"), file.as_os_str()]);
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    assert_eq!(args, [dir.as_os_str()]);
}
