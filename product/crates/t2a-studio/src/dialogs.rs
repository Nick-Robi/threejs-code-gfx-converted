use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Id, Key, Margin, Order, Pos2, ScrollArea, Sense,
    Stroke, TextEdit, Vec2, Window,
};

use crate::fonts::{text_body, text_medium, text_mono, text_mono_medium};
use crate::icons::{draw_icon, IconKind};
use crate::presets::ScriptTemplateKind;
use crate::state::StudioState;
use crate::syntax::highlight_code_layout_job_with_palette;
use crate::theme::{
    badge_chip, hairline_divider, palette_for, primary_cta_button, secondary_icon_button,
    StudioPalette,
};

fn render_scrim(ctx: &egui::Context, id_salt: &str, p: &StudioPalette) {
    let screen = ctx.content_rect();
    let scrim = if p.is_dark {
        Color32::from_rgba_unmultiplied(6, 7, 9, 172)
    } else {
        Color32::from_rgba_unmultiplied(11, 12, 14, 108)
    };
    Area::new(Id::NULL.with(id_salt))
        .order(Order::Middle)
        .fade_in(false)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, scrim);
        });
}

fn centered_modal_pos(ctx: &egui::Context, width: f32, half_h: f32) -> Pos2 {
    let screen = ctx.content_rect();
    Pos2::new(
        (screen.center().x - width * 0.5).max(16.0),
        (screen.center().y - half_h).max(48.0),
    )
}

fn plain_button(ui: &mut egui::Ui, p: &StudioPalette, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(text_medium(label, 12.0, p.ink_primary))
            .fill(p.bg_card)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(4))
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

pub fn show_new_script_modal(ctx: &egui::Context, state: &mut StudioState) {
    if !state.new_script_modal.open {
        return;
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.new_script_modal.open = false;
        return;
    }
    let p = palette_for(state.theme_grade);
    render_scrim(ctx, "t2a_new_script_scrim", p);

    let mut open = state.new_script_modal.open;
    let mut close_requested = false;
    let width = 560.0_f32.min((ctx.content_rect().width() - 48.0).max(420.0));
    let pos = centered_modal_pos(ctx, width, 240.0);

    Window::new("New Script from Template")
        .open(&mut open)
        .collapsible(false)
        .order(Order::Foreground)
        .fade_in(false)
        .resizable(true)
        .default_width(width)
        .default_pos(pos)
        .pivot(Align2::LEFT_TOP)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(text_body("Entry Filename", 12.5, p.ink_muted));
                ui.add_space(6.0);
                let field_w = (ui.available_width() - 10.0).max(180.0);
                ui.add_sized(
                    Vec2::new(field_w, 26.0),
                    TextEdit::singleline(&mut state.new_script_modal.file_name)
                        .font(crate::fonts::font_mono(12.5)),
                );
            });
            ui.add_space(10.0);
            ui.label(text_medium("Starter Template", 12.5, p.ink_primary));
            ui.add_space(6.0);

            for tmpl in ScriptTemplateKind::ALL {
                let sel = state.new_script_modal.template == tmpl;
                let resp = Frame::NONE
                    .fill(if sel { p.accent_tint } else { p.bg_card })
                    .stroke(Stroke::new(1.0, if sel { p.accent } else { p.border }))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(text_medium(
                                tmpl.label(),
                                12.5,
                                if sel { p.accent } else { p.ink_primary },
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    badge_chip(
                                        ui,
                                        tmpl.badge(),
                                        p.bg_recessed,
                                        p.ink_secondary,
                                        p.border_subtle,
                                    );
                                },
                            );
                        });
                        ui.label(text_body(tmpl.description(), 11.5, p.ink_secondary));
                    })
                    .response
                    .interact(Sense::click());
                if resp.clicked() {
                    let was_default = ScriptTemplateKind::ALL
                        .iter()
                        .any(|t| t.default_filename() == state.new_script_modal.file_name);
                    state.new_script_modal.template = tmpl;
                    if was_default || state.new_script_modal.file_name.trim().is_empty() {
                        state.new_script_modal.file_name = tmpl.default_filename().to_string();
                    }
                    state.new_script_modal.error = None;
                }
                ui.add_space(4.0);
            }

            ui.add_space(4.0);
            let mut preview_src = state.new_script_modal.template.starter_source().to_string();
            Frame::NONE
                .fill(p.bg_code)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                        let mut layouter =
                            |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                                let job = highlight_code_layout_job_with_palette(
                                    text.as_str(),
                                    11.5,
                                    f32::INFINITY,
                                    p,
                                );
                                ui.fonts_mut(|f| f.layout_job(job))
                            };
                        ui.add(
                            TextEdit::multiline(&mut preview_src)
                                .code_editor()
                                .interactive(false)
                                .frame(Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .layouter(&mut layouter),
                        );
                    });
                });

            if let Some(ref err) = state.new_script_modal.error {
                ui.add_space(6.0);
                ui.label(text_body(err, 12.0, p.fail));
            }

            ui.add_space(10.0);
            hairline_divider(ui, p);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_cta_button(ui, p, "Create Script").clicked() {
                        let name = state.new_script_modal.file_name.trim().to_string();
                        if name.is_empty() {
                            state.new_script_modal.error =
                                Some("Enter a filename (for example custom-prop.tsx).".to_string());
                        } else {
                            let tmpl = state.new_script_modal.template;
                            state.apply_new_script(name, tmpl);
                            close_requested = true;
                        }
                    }
                    if plain_button(ui, p, "Cancel").clicked() {
                        close_requested = true;
                    }
                });
            });
        });

    state.new_script_modal.open = open && !close_requested;
}

pub fn show_confirm_prompt(ctx: &egui::Context, state: &mut StudioState) {
    let Some(prompt) = state.confirm_prompt.clone() else {
        return;
    };
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.confirm_prompt = None;
        return;
    }
    let p = palette_for(state.theme_grade);
    render_scrim(ctx, "t2a_confirm_scrim", p);

    let width = 440.0_f32.min((ctx.content_rect().width() - 48.0).max(340.0));
    let pos = centered_modal_pos(ctx, width, 110.0);
    let mut next_decision: Option<u8> = None;

    Window::new(&prompt.title)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .fade_in(false)
        .default_width(width)
        .default_pos(pos)
        .pivot(Align2::LEFT_TOP)
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                draw_icon(ui.painter(), ir, IconKind::HealthWarn, p.warn);
                ui.add(egui::Label::new(text_body(&prompt.body, 12.5, p.ink_primary)).wrap());
            });
            ui.add_space(12.0);
            hairline_divider(ui, p);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_cta_button(ui, p, "Save & Continue").clicked() {
                        next_decision = Some(2);
                    }
                    if secondary_icon_button(ui, p, IconKind::Close, "Discard", false).clicked() {
                        next_decision = Some(1);
                    }
                    if plain_button(ui, p, "Cancel").clicked() {
                        next_decision = Some(0);
                    }
                });
            });
        });

    match next_decision {
        Some(0) => state.confirm_prompt = None,
        Some(1) => {
            state.confirm_prompt = None;
            state.execute_pending_action(prompt.action);
        }
        Some(2) if state.save_active_script(false) => {
            state.confirm_prompt = None;
            state.execute_pending_action(prompt.action);
        }
        _ => {}
    }
}

pub fn show_shortcuts_modal(ctx: &egui::Context, state: &mut StudioState) {
    if !state.show_shortcuts_modal {
        return;
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.show_shortcuts_modal = false;
        return;
    }
    let p = palette_for(state.theme_grade);
    render_scrim(ctx, "t2a_shortcuts_scrim", p);

    let mut open = state.show_shortcuts_modal;
    let mut close_requested = false;
    let width = 480.0_f32.min((ctx.content_rect().width() - 48.0).max(360.0));
    Window::new("Keyboard Shortcuts")
        .open(&mut open)
        .collapsible(false)
        .order(Order::Foreground)
        .fade_in(false)
        .resizable(false)
        .default_width(width)
        .default_pos(centered_modal_pos(ctx, width, 210.0))
        .pivot(Align2::LEFT_TOP)
        .show(ctx, |ui| {
            let rows = [
                ("Ctrl+K", "Open Command Palette"),
                ("F5", "Translate & Bake Active Script"),
                ("F6", "Re-Analyze AST Capabilities"),
                ("Ctrl+N / Ctrl+O / Ctrl+S", "New / Open / Save Script"),
                ("Ctrl+Shift+N", "New from Prompt"),
                ("Ctrl+Shift+O / Ctrl+Shift+S", "Open Job Folder / Save As"),
                ("Ctrl+F", "Find in Code Editor"),
                (
                    "Ctrl+B / Ctrl+I / Ctrl+J",
                    "Toggle Left / Right / Console Panels",
                ),
                ("Ctrl+,", "Open Bake & Export Settings"),
                ("Ctrl+1 .. Ctrl+5", "Switch Center Inspection Tabs"),
                ("Home / F", "Viewport Perspective Iso / Fit Bounds"),
                ("Ctrl+Shift+T", "Toggle Light / Dark Studio Theme"),
                ("F8 / F1", "Hardware Health / Keyboard Shortcuts"),
            ];
            egui::Grid::new("shortcuts_grid")
                .num_columns(2)
                .spacing([18.0, 7.0])
                .show(ui, |ui| {
                    for (k, desc) in rows {
                        ui.label(text_mono_medium(k, 12.0, p.accent));
                        ui.label(text_body(desc, 12.5, p.ink_primary));
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if plain_button(ui, p, "Close").clicked() {
                    close_requested = true;
                }
            });
        });
    state.show_shortcuts_modal = open && !close_requested;
}

pub fn show_about_modal(ctx: &egui::Context, state: &mut StudioState) {
    if !state.show_about_modal {
        return;
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.show_about_modal = false;
        return;
    }
    let p = palette_for(state.theme_grade);
    render_scrim(ctx, "t2a_about_scrim", p);

    let mut open = state.show_about_modal;
    let mut close_requested = false;
    let width = 420.0;
    Window::new("About Three2Asset Studio")
        .open(&mut open)
        .collapsible(false)
        .order(Order::Foreground)
        .fade_in(false)
        .resizable(false)
        .default_width(width)
        .default_pos(centered_modal_pos(ctx, width, 120.0))
        .pivot(Align2::LEFT_TOP)
        .show(ctx, |ui| {
            ui.label(text_medium("Three2Asset — Direct Code-to-Asset Compiler", 13.5, p.ink_primary));
            ui.add_space(4.0);
            ui.label(text_mono(
                format!("Studio v{} · Three.js {} · Schema {}", t2a_types::COMPILER_VERSION, t2a_types::THREE_VERSION, t2a_types::SCHEMA_VERSION),
                11.5,
                p.signal,
            ));
            ui.add_space(8.0);
            ui.add(egui::Label::new(text_body(
                "Compiles pure Three.js, React Three Fiber, and WebGPU/TSL modules directly into 1:1 PBR-baked GLB, UE5, Unity 6, Godot 4, Roblox, and USDZ assets with Pure-Rust FLIP parity verification.",
                12.0,
                p.ink_secondary,
            )).wrap());
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if plain_button(ui, p, "Close").clicked() {
                    close_requested = true;
                }
            });
        });
    state.show_about_modal = open && !close_requested;
}
