use egui::{Button, Context, Id, Key, Modal, Modifiers, ScrollArea, TextEdit, Ui};
use t2a_runtime::design::author_brief;

use crate::backend::StudioBackend;
use crate::design_preview::{Pending, Rendered, Request, Review};
use crate::icons::draw_translation_prism;
use crate::state::StudioState;
use crate::theme::{palette_for, popover_frame, primary_cta_button, StudioPalette};

#[derive(Default, PartialEq, Eq)]
enum Method {
    #[default]
    Local,
    Codex,
    Manual,
}

#[derive(Clone, Copy)]
pub(crate) enum Target {
    Concept,
    Model,
    Bake,
}

pub(crate) enum Action {
    None,
    Start(Request),
    Back,
    DiscardEdits,
    Use(Target),
    Confirm(Target),
    Cancel,
}

#[derive(Default)]
pub(crate) struct DesignDialog {
    id: Option<Id>,
    focused_prompt: bool,
    prompt: String,
    method: Method,
    json: String,
    pending: Option<Pending>,
    review: Option<Review>,
    confirm: Option<Target>,
    error: Option<String>,
    copied: bool,
}

impl DesignDialog {
    pub fn show(
        &mut self,
        ctx: &Context,
        state: &mut StudioState,
        backend: &StudioBackend,
    ) -> bool {
        self.poll();
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let submit = ctx.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND, Key::Enter)
                || i.consume_key(Modifiers::CTRL, Key::Enter)
        });
        let id = *self
            .id
            .get_or_insert_with(|| Id::unique(("design", ctx.cumulative_frame_nr())));
        let p = palette_for(state.theme_grade);
        let area = Modal::default_area(id).fade_in(false);
        let action = Modal::new(id)
            .area(area)
            .backdrop_color(p.bg_panel)
            .frame(popover_frame(p))
            .show(ctx, |ui| {
                let wide =
                    self.review.is_some() && self.pending.is_none() && self.confirm.is_none();
                ui.set_width(
                    (ctx.content_rect().width() - 64.0)
                        .clamp(220.0, if wide { 816.0 } else { 620.0 }),
                );
                ui.set_max_height((ctx.content_rect().height() - 64.0).max(150.0));
                let cancel = ui
                    .horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::Vec2::splat(22.0), egui::Sense::hover());
                        draw_translation_prism(ui.painter(), rect);
                        ui.heading("New from Prompt");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.button("Cancel (Esc)").clicked()
                        })
                        .inner
                    })
                    .inner;
                if cancel || escape {
                    return Action::Cancel;
                }
                ui.separator();
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 128.0).max(100.0))
                    .show(ui, |ui| {
                        if let Some(error) = &self.error {
                            ui.colored_label(p.fail, error);
                        }
                        if let Some(target) = self.confirm {
                            return self.confirm_replace(ui, state, target);
                        }
                        if let Some(job) = &self.pending {
                            ui.horizontal_wrapped(|ui| {
                                ui.spinner();
                                ui.label(job.label);
                            });
                            if ui.button("Stop waiting").clicked() {
                                self.pending = None;
                            }
                            return Action::None;
                        }
                        if let Some(review) = &mut self.review {
                            return review.show(ui, p, submit);
                        }
                        self.compose(ui, p, submit, &state.source_code)
                    })
                    .inner
            })
            .inner;
        self.apply(action, ctx, state, backend)
    }

    fn compose(&mut self, ui: &mut Ui, p: &StudioPalette, submit: bool, source: &str) -> Action {
        ui.label("Describe an original character, prop, vehicle or place.");
        let field = ui.add(
            TextEdit::multiline(&mut self.prompt)
                .id_salt("prompt")
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .hint_text("Tall slim teal explorer with a backpack"),
        );
        if !self.focused_prompt && !ui.is_sizing_pass() {
            field.request_focus();
            self.focused_prompt = true;
        }
        if field.changed() {
            self.copied = false;
            self.error = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Examples");
            for (name, sample) in [
                ("Explorer", "Tall slim teal explorer with a backpack"),
                ("Pilot", "Short broad red pilot with a hat"),
                ("Backpack", "Orange backpack"),
                ("Car", "Blue sports car"),
                ("Workshop", "Green abandoned industrial workshop"),
            ] {
                if ui.button(name).clicked() {
                    self.prompt = sample.to_owned();
                    self.copied = false;
                    self.error = None;
                    field.request_focus();
                }
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (method, label) in [
                (Method::Local, "Local starter"),
                (Method::Codex, "Codex"),
                (Method::Manual, "Manual JSON"),
            ] {
                if ui
                    .selectable_value(&mut self.method, method, label)
                    .changed()
                {
                    self.error = None;
                }
            }
        });
        match self.method {
            Method::Local => {
                ui.label("Works offline with the starter subjects above. Try one or two colors, a height or a build.");
                let preview = ui
                    .horizontal_wrapped(|ui| {
                        let clicked = primary_cta_button(ui, p, "Preview concept").clicked();
                        ui.weak("Ctrl+Enter");
                        clicked
                    })
                    .inner;
                if preview || submit {
                    return Action::Start(Request::Prompt(self.prompt.clone(), false));
                }
                if source.lines().any(|line| line.starts_with("const SPEC = "))
                    && source.lines().any(|line| line == "const DETAILED = false;")
                    && ui.button("Revise from the open concept script").clicked()
                {
                    return Action::Start(Request::Revise(source.to_owned()));
                }
            }
            Method::Codex => {
                ui.label("Send the prompt and authoring instructions to gpt-6.3-astra through the Codex CLI using your account. Your project files stay local.");
                ui.label("Network access and usage charges may apply. Cancelling cannot recall a sent request.");
                if ui
                    .add_enabled(!self.prompt.trim().is_empty(), Button::new("Send to Codex"))
                    .clicked()
                {
                    return Action::Start(Request::Prompt(self.prompt.clone(), true));
                }
            }
            Method::Manual => {
                ui.label("Copy the brief into your authoring tool. Paste its JSON with summary and source below, or paste a saved design.json with both modules.");
                if ui.button("Copy author brief").clicked() {
                    match author_brief(&self.prompt) {
                        Ok(brief) => {
                            ui.ctx().copy_text(brief);
                            self.copied = true;
                            self.error = None;
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
                if self.copied {
                    ui.weak("Brief copied to the clipboard");
                }
                ScrollArea::vertical()
                    .id_salt("manual")
                    .max_height(130.0)
                    .show(ui, |ui| {
                        if ui
                            .add(
                                TextEdit::multiline(&mut self.json)
                                    .id_salt("json")
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(4)
                                    .hint_text("Paste design.json"),
                            )
                            .changed()
                        {
                            self.error = None;
                        }
                    });
                if primary_cta_button(ui, p, "Import design JSON").clicked() || submit {
                    return Action::Start(Request::Import(self.json.clone()));
                }
            }
        }
        Action::None
    }

    fn poll(&mut self) {
        let Some(result) = self.pending.as_mut().and_then(Pending::poll) else {
            return;
        };
        self.pending = None;
        match result {
            Ok(Rendered::Concept(pair, gallery, starter)) => {
                let mut review = Review::new(pair, gallery, starter);
                if let Some(previous) = self.review.take() {
                    review.camera = previous.camera;
                }
                self.review = Some(review);
            }
            Ok(Rendered::Detail(gallery)) => {
                if let Some(review) = &mut self.review {
                    review.set_detail(gallery);
                }
            }
            Err(message) => self.error = Some(message),
        }
    }

    fn confirm_replace(&mut self, ui: &mut Ui, state: &mut StudioState, target: Target) -> Action {
        ui.label(format!(
            "Save changes to {} before replacing it?",
            state.entry_file
        ));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save & continue").clicked() {
                if state.save_active_script(false) {
                    return Action::Confirm(target);
                }
                self.error = Some("The script was not saved. Your edits are still open.".into());
            }
            if ui.button("Discard & continue").clicked() {
                return Action::Confirm(target);
            }
            if ui.button("Keep editing").clicked() {
                return Action::Cancel;
            }
            Action::None
        })
        .inner
    }

    fn apply(
        &mut self,
        action: Action,
        ctx: &Context,
        state: &mut StudioState,
        backend: &StudioBackend,
    ) -> bool {
        if !matches!(action, Action::None) {
            ctx.request_repaint();
        }
        match action {
            Action::None => return true,
            Action::Cancel => {
                self.pending = None;
                if self.confirm.take().is_none() {
                    if self.review.as_ref().is_some_and(Review::unsaved_spec) {
                        self.error =
                            Some("Revise or discard your SPEC edits before closing.".into());
                        return true;
                    }
                    return false;
                }
                self.error = None;
            }
            Action::Start(request) => {
                self.error = None;
                self.pending = Some(request.start(ctx, backend));
            }
            Action::Back => {
                self.review = None;
                self.focused_prompt = false;
                self.error = None;
            }
            Action::DiscardEdits => {
                if let Some(review) = &mut self.review {
                    review.editing = None;
                    self.error = None;
                }
            }
            Action::Use(_) | Action::Confirm(_) if state.is_running_job => {
                self.error = Some("Wait for the running bake before replacing the script.".into());
                self.confirm = None;
            }
            Action::Use(target) if state.code_dirty => {
                self.error = None;
                self.confirm = Some(target);
            }
            Action::Use(target) | Action::Confirm(target) => {
                let Some(review) = self.review.take() else {
                    return true;
                };
                match target {
                    Target::Concept => {
                        state.install_design_source("concept.js", review.pair.concept)
                    }
                    Target::Model | Target::Bake => {
                        state.install_design_source("model.js", review.pair.model)
                    }
                }
                if matches!(target, Target::Bake) {
                    state.trigger_bake(backend);
                }
                return false;
            }
        }
        true
    }
}
