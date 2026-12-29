use std::collections::BTreeSet;

use egui::{
    Align2, Area, Color32, ComboBox, CornerRadius, Frame, Id, Margin, Order, Pos2, Rect,
    ScrollArea, Sense, Stroke, TextEdit, Vec2, Window,
};
use t2a_ir::GoldFixtureDescriptor;
use t2a_runtime::{ColabBatchScriptOutput, ColabBatchScriptRequest, ColabOffloadAdapter};
use t2a_types::{SsaaFactor, TextureResolution};

use crate::fonts::{text_body, text_medium, text_mono, text_mono_medium};
use crate::state::StudioState;
use crate::syntax::mono_no_ligature_layout_job;
use crate::theme::{
    palette_for, primary_cta_button, segmented_button, segmented_track_frame,
};

#[derive(Debug, Clone)]
pub struct ColabModalState {
    pub open: bool,
    pub gpu_tier: String,
    pub selected_fixtures: BTreeSet<String>,
    pub resolution: TextureResolution,
    pub ssaa: SsaaFactor,
    pub bake_ao: bool,
    pub timeout_sec: u32,
    pub preview: Option<ColabBatchScriptOutput>,
    pub error: Option<String>,
    pub status_msg: Option<String>,
    pub status_is_error: bool,
}

impl ColabModalState {
    pub fn new(fixtures: &[GoldFixtureDescriptor]) -> Self {
        let mut state = Self {
            open: false,
            gpu_tier: "G4".to_string(),
            selected_fixtures: fixtures.iter().map(|f| f.id.clone()).collect(),
            resolution: TextureResolution::Res2048,
            ssaa: SsaaFactor::X2,
            bake_ao: true,
            timeout_sec: 1800,
            preview: None,
            error: None,
            status_msg: None,
            status_is_error: false,
        };
        state.regenerate_preview();
        state
    }

    pub fn build_request(&self) -> ColabBatchScriptRequest {
        ColabBatchScriptRequest {
            gpu: self.gpu_tier.clone(),
            fixtures: self.selected_fixtures.iter().cloned().collect(),
            resolution: Some(self.resolution),
            ssaa_factor: Some(self.ssaa),
            bake_ao: self.bake_ao,
            timeout_sec: Some(self.timeout_sec),
        }
    }

    pub fn regenerate_preview(&mut self) {
        self.preview = None;
        self.status_msg = None;
        if self.selected_fixtures.is_empty() {
            self.error = Some("Select at least one fixture to save or copy this batch.".into());
            return;
        }
        let adapter = ColabOffloadAdapter::default();
        match adapter.generate_batch_script(&self.build_request()) {
            Ok(out) => {
                self.preview = Some(out);
                self.error = None;
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
    }
}

pub(crate) fn render_scrim(ctx: &egui::Context, id_salt: &str, p: &crate::theme::StudioPalette) {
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

pub fn show_colab_modal(ctx: &egui::Context, state: &mut StudioState) {
    if !state.colab_modal.open {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.colab_modal.open = false;
        return;
    }
    let p = palette_for(state.theme_grade);

    let screen = ctx.content_rect();
    render_scrim(ctx, "t2a_colab_modal_backdrop", p);

    let mut open = state.colab_modal.open;
    let fixtures = state.fixtures.clone();
    let default_w = 640.0_f32.min((screen.width() - 48.0).max(460.0));
    let centered_pos = Pos2::new(
        (screen.center().x - default_w * 0.5).max(16.0),
        (screen.center().y - 260.0).max(52.0),
    );
    Window::new("Colab Ephemeral G4 / L4 Batch Offload")
        .open(&mut open)
        .collapsible(false)
        .order(Order::Foreground)
        .fade_in(false)
        .resizable(true)
        .default_width(default_w)
        .default_pos(centered_pos)
        .pivot(Align2::LEFT_TOP)
        .show(ctx, |ui| {
            let banner_resp = Frame::NONE
                .fill(p.warn_bg)
                .stroke(Stroke::new(1.0, p.warn_border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(text_body(
                        "Policy: Ephemeral colab-safe-run only (cpu | T4 | L4 | G4). A100/H100 blocked; --keep & tunnels forbidden.",
                        12.0,
                        p.warn,
                    ));
                })
                .response;
            let br = banner_resp.rect;
            ui.painter().rect_filled(
                Rect::from_min_max(Pos2::new(br.left() + 1.0, br.top() + 2.0), Pos2::new(br.left() + 3.0, br.bottom() - 2.0)),
                CornerRadius::same(1),
                p.warn,
            );
            ui.add_space(10.0);

            let mut dirty = false;
            egui::Grid::new("colab_modal_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(text_body("Colab GPU Tier", 12.5, p.ink_muted));
                    ComboBox::from_id_salt("colab_gpu_tier")
                        .width(250.0)
                        .selected_text(text_medium(&state.colab_modal.gpu_tier, 12.5, p.ink_primary))
                        .show_ui(ui, |ui| {
                            for (code, label) in [
                                ("G4", "G4 Blackwell (96 GB · ~8.5 CU/hr)"),
                                ("L4", "L4 Ada (24 GB · ~4.0 CU/hr)"),
                                ("T4", "T4 Turing (16 GB · ~1.5 CU/hr)"),
                                ("cpu", "CPU Linux Smoke (~0.1 CU/hr)"),
                            ] {
                                if ui
                                    .selectable_label(state.colab_modal.gpu_tier == code, text_body(label, 12.0, p.ink_primary))
                                    .clicked()
                                {
                                    state.colab_modal.gpu_tier = code.to_string();
                                    dirty = true;
                                }
                            }
                        });
                    ui.end_row();

                    ui.label(text_body("Bake Resolution", 12.5, p.ink_muted));
                    segmented_track_frame(p).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for res in [
                                TextureResolution::Res1024,
                                TextureResolution::Res2048,
                                TextureResolution::Res4096,
                                TextureResolution::Res8192,
                            ] {
                                let active = state.colab_modal.resolution == res;
                                if segmented_button(ui, p, &format!("{}px", res.pixels()), active, 54.0).clicked() {
                                    state.colab_modal.resolution = res;
                                    dirty = true;
                                }
                            }
                        });
                    });
                    ui.end_row();

                    ui.label(text_body("SSAA & AO", 12.5, p.ink_muted));
                    ui.horizontal(|ui| {
                        segmented_track_frame(p).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for s in [SsaaFactor::X1, SsaaFactor::X2, SsaaFactor::X4] {
                                    let active = state.colab_modal.ssaa == s;
                                    if segmented_button(ui, p, &format!("{}x", s.multiplier()), active, 36.0).clicked() {
                                        state.colab_modal.ssaa = s;
                                        dirty = true;
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);
                        if ui.checkbox(&mut state.colab_modal.bake_ao, text_body("GPU BVH AO", 12.0, p.ink_primary)).changed() {
                            dirty = true;
                        }
                    });
                    ui.end_row();

                    ui.label(text_body("Timeout (sec)", 12.5, p.ink_muted));
                    if ui
                        .add(egui::DragValue::new(&mut state.colab_modal.timeout_sec).range(60..=3600).speed(30))
                        .changed()
                    {
                        dirty = true;
                    }
                    ui.end_row();
                });

            ui.add_space(8.0);
            ui.label(text_medium("Fixtures in Batch", 12.5, p.ink_muted));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                for desc in &fixtures {
                    let mut checked = state.colab_modal.selected_fixtures.contains(&desc.id);
                    if ui.checkbox(&mut checked, text_body(&desc.id, 12.0, p.ink_primary)).changed() {
                        if checked {
                            state.colab_modal.selected_fixtures.insert(desc.id.clone());
                        } else {
                            state.colab_modal.selected_fixtures.remove(&desc.id);
                        }
                        dirty = true;
                    }
                }
            });

            if dirty {
                state.colab_modal.regenerate_preview();
            }

            ui.add_space(8.0);
            if let Some(ref err) = state.colab_modal.error {
                ui.label(text_body(err, 12.0, p.fail));
            }
            if let Some(ref out) = state.colab_modal.preview {
                ui.label(text_mono_medium(
                    format!("Est. {:.1} CU/hr  ·  Outbox: {}", out.estimated_cu_per_hour, out.outbox_path),
                    11.5,
                    p.signal,
                ));
                ui.add_space(6.0);
                let mut script_preview = format!(
                    "# Command:\n{}\n\n# PowerShell Launcher:\n{}",
                    out.command, out.powershell_script
                );
                Frame::NONE
                    .fill(p.bg_code)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                            let wrap_w = ui.available_width().max(240.0);
                            let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                                let job = mono_no_ligature_layout_job(text.as_str(), 12.0, p.ink_primary, wrap_w);
                                ui.fonts_mut(|f| f.layout_job(job))
                            };
                            ui.add(
                                TextEdit::multiline(&mut script_preview)
                                    .code_editor()
                                    .frame(Frame::NONE)
                                    .interactive(false)
                                    .desired_width(f32::INFINITY)
                                    .layouter(&mut layouter),
                            );
                        });
                    });

                ui.add_space(10.0);
                let cmd_clone = out.command.clone();
                ui.horizontal(|ui| {
                    if primary_cta_button(ui, p, "Save Batch Bundle").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            let adapter = ColabOffloadAdapter::default();
                            match adapter.write_batch_bundle(&dir, &state.colab_modal.build_request()) {
                                Ok((_, ps1, py)) => {
                                    state.colab_modal.status_is_error = false;
                                    state.colab_modal.status_msg = Some(format!(
                                        "Saved {} and {}",
                                        ps1.file_name().unwrap_or_default().to_string_lossy(),
                                        py.file_name().unwrap_or_default().to_string_lossy()
                                    ));
                                }
                                Err(err) => {
                                    state.colab_modal.status_is_error = true;
                                    state.colab_modal.status_msg = Some(format!("Save failed: {err}"));
                                }
                            }
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(text_medium("Copy colab-safe-run Command", 12.0, p.ink_primary))
                                .fill(p.bg_card)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(CornerRadius::same(4))
                                .min_size(Vec2::new(0.0, 30.0)),
                        )
                        .clicked()
                    {
                        ctx.copy_text(cmd_clone);
                        state.colab_modal.status_is_error = false;
                        state.colab_modal.status_msg = Some("Copied command to clipboard".to_string());
                    }
                });
            }

            if let Some(ref msg) = state.colab_modal.status_msg {
                ui.add_space(6.0);
                let col = if state.colab_modal.status_is_error { p.fail } else { p.pass };
                ui.label(text_body(msg, 12.0, col));
            }
            ui.add_space(4.0);
            ui.label(text_mono(
                "Verify 0 active sessions via `colab-guard status` after batch completion.",
                11.5,
                p.ink_muted,
            ));
        });
    state.colab_modal.open = open;
}
