use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;

use egui::{ColorImage, Context, TextureHandle, Ui};
use t2a_ir::design::{revise, Design};
use t2a_runtime::design::{author, import_design, preview};
use t2a_types::ParityCameraViewKind;
use tokio::sync::oneshot::{self, error::TryRecvError};

use crate::backend::StudioBackend;
use crate::design::{Action, Target};
use crate::job_loader::load_png_as_color_image;
use crate::theme::{primary_cta_button, StudioPalette};

pub(crate) enum Request {
    Prompt(String, bool),
    Import(String),
    Revise(String),
    Detail(String),
}

pub(crate) enum Rendered {
    Concept(Design, Gallery, bool),
    Detail(Gallery),
}

pub(crate) struct Review {
    pub pair: Design,
    concept: Gallery,
    detail: Option<Gallery>,
    detailed: bool,
    starter: bool,
    copied: bool,
    pub camera: usize,
    pub editing: Option<String>,
}

impl Review {
    pub fn new(pair: Design, concept: Gallery, starter: bool) -> Self {
        Self {
            pair,
            concept,
            detail: None,
            detailed: false,
            starter,
            copied: false,
            editing: None,
            camera: ParityCameraViewKind::Persp045.index(),
        }
    }

    pub fn set_detail(&mut self, gallery: Gallery) {
        self.detail = Some(gallery);
        self.detailed = true;
    }

    pub fn unsaved_spec(&self) -> bool {
        self.editing
            .as_deref()
            .is_some_and(|edit| spec_json(&self.pair.concept) != Some(edit))
    }

    pub fn show(&mut self, ui: &mut Ui, p: &StudioPalette, submit: bool) -> Action {
        let spec = spec_json(&self.pair.concept).filter(|_| self.starter);
        if let (Some(edit), Some(original)) = (self.editing.as_mut(), spec) {
            ui.label(
                "Edit the SPEC JSON. Revise regenerates both scripts and previews the new concept.",
            );
            ui.add(
                egui::TextEdit::multiline(edit)
                    .id_salt("spec")
                    .desired_rows(5)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY),
            );
            return ui
                .horizontal_wrapped(|ui| {
                    if primary_cta_button(ui, p, "Revise from SPEC").clicked() || submit {
                        let source = self.pair.concept.replacen(original, edit, 1);
                        return Action::Start(Request::Revise(source));
                    }
                    if ui.button("Discard SPEC edits").clicked() {
                        return Action::DiscardEdits;
                    }
                    Action::None
                })
                .inner;
        }

        let height = ui.ctx().content_rect().height();
        if ui.available_width() >= 650.0 {
            let size = (ui.available_width() * 0.56).min((height - 200.0).max(260.0));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(size);
                    self.gallery(ui, size);
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    let action = self.controls(ui, p, submit);
                    ui.add_space(8.0);
                    ui.separator();
                    self.choose_camera(ui);
                    action
                })
                .inner
            })
            .inner
        } else {
            let action = self.controls(ui, p, submit);
            self.gallery(ui, (height * 0.42).min(ui.available_width()));
            action
        }
    }

    fn gallery(&mut self, ui: &mut Ui, size: f32) {
        let gallery = self
            .detail
            .as_mut()
            .filter(|_| self.detailed)
            .unwrap_or(&mut self.concept);
        gallery.show(ui, size, &mut self.camera);
    }

    fn choose_camera(&mut self, ui: &mut Ui) {
        for (label, start, views) in [
            (
                "Orthographic",
                0,
                &["Front", "Back", "Left", "Right", "Top", "Bottom"][..],
            ),
            (
                "Perspective",
                ParityCameraViewKind::Persp000.index(),
                &["0°", "45°", "90°", "135°", "180°", "225°", "270°", "315°"][..],
            ),
        ] {
            ui.label(label);
            ui.horizontal_wrapped(|ui| {
                for (i, view) in views.iter().enumerate() {
                    ui.selectable_value(&mut self.camera, start + i, *view);
                }
            });
        }
    }

    fn controls(&mut self, ui: &mut Ui, p: &StudioPalette, submit: bool) -> Action {
        ui.heading(if self.detailed {
            "Detailed model"
        } else {
            "Concept"
        });
        ui.label(&self.pair.summary);
        ui.add_space(4.0);
        if self.detailed {
            if primary_cta_button(ui, p, "Translate & Bake").clicked() {
                return Action::Use(Target::Bake);
            }
            ui.weak("Opens model.js and uses your current bake settings.");
        } else if primary_cta_button(ui, p, "Review model").clicked() || submit {
            if self.detail.is_none() {
                return Action::Start(Request::Detail(self.pair.model.clone()));
            }
            self.detailed = true;
        }
        ui.horizontal_wrapped(|ui| {
            if self.starter && ui.button("Edit SPEC").clicked() {
                self.editing = spec_json(&self.pair.concept).map(str::to_owned);
            }
            let (label, target) = if self.detailed {
                ("Edit model", Target::Model)
            } else {
                ("Edit concept", Target::Concept)
            };
            if ui.button(label).clicked() {
                return Action::Use(target);
            }
            if self.detailed && ui.button("Back to concept").clicked() {
                self.detailed = false;
            }
            if ui.button("Back to prompt").clicked() {
                return Action::Back;
            }
            if ui.button("Copy design JSON").clicked() {
                if let Ok(json) = serde_json::to_string(&self.pair) {
                    ui.ctx().copy_text(json);
                    self.copied = true;
                }
            }
            if self.copied {
                ui.weak("Design copied");
            }
            Action::None
        })
        .inner
    }
}

fn spec_json(source: &str) -> Option<&str> {
    source
        .lines()
        .find_map(|s| s.strip_prefix("const SPEC = ")?.strip_suffix(';'))
}

pub(crate) struct Pending {
    pub label: &'static str,
    receiver: oneshot::Receiver<Result<Rendered, String>>,
}

impl Request {
    pub fn start(self, ctx: &Context, backend: &StudioBackend) -> Pending {
        let label = match self {
            Self::Prompt(_, true) => "Waiting for Codex and rendering the concept…",
            Self::Detail(_) => "Rendering the detailed model…",
            _ => "Preparing the concept and rendering lit views…",
        };
        let (sender, receiver) = oneshot::channel();
        let ctx = ctx.clone();
        backend.runtime.spawn(async move {
            if sender.is_closed() {
                return;
            }
            let result = self.render(&sender).await;
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        Pending { label, receiver }
    }

    async fn render(
        self,
        sender: &oneshot::Sender<Result<Rendered, String>>,
    ) -> Result<Rendered, String> {
        let local = matches!(self, Self::Revise(_) | Self::Prompt(_, false));
        let design = match self {
            Self::Prompt(prompt, codex) => author(&prompt, codex).await?,
            Self::Import(json) => import_design(&json)?,
            Self::Revise(concept) => revise(&concept)?,
            Self::Detail(source) => return Gallery::render(&source).await.map(Rendered::Detail),
        };
        if sender.is_closed() {
            return Err("Draft cancelled".into());
        }
        let starter = local || revise(&design.concept).is_ok();
        let gallery = Gallery::render(&design.concept).await?;
        Ok(Rendered::Concept(design, gallery, starter))
    }
}

impl Pending {
    pub fn poll(&mut self) -> Option<Result<Rendered, String>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Closed) => {
                Some(Err("Preview stopped unexpectedly. Try again.".into()))
            }
        }
    }
}

struct PreviewDirectory(PathBuf);

impl PreviewDirectory {
    fn create() -> Result<Self, String> {
        let id = RandomState::new().hash_one(());
        let dir = std::env::temp_dir().join(format!("t2a-design-{id:016x}"));
        std::fs::create_dir(&dir).map_err(|e| format!("Cannot create the preview folder. {e}"))?;
        Ok(Self(dir))
    }
}

impl Drop for PreviewDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) struct Gallery {
    images: Vec<ColorImage>,
    index: usize,
    texture: Option<TextureHandle>,
}

impl Gallery {
    async fn render(source: &str) -> Result<Self, String> {
        let dir = PreviewDirectory::create()?;
        let paths = preview(source, &dir.0).await?;
        if paths.is_empty() {
            return Err("The sandbox returned no views. Check the scene and try again.".into());
        }
        let images = paths
            .iter()
            .map(|path| {
                load_png_as_color_image(path)
                    .ok_or_else(|| "Could not read a sandbox view. Try again.".to_owned())
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            images,
            index: 0,
            texture: None,
        })
    }

    fn show(&mut self, ui: &mut Ui, size: f32, camera: &mut usize) {
        let count = self.images.len();
        *camera %= count;
        if self.index != *camera {
            self.index = *camera;
            self.texture = None;
        }
        ui.vertical_centered(|ui| {
            let texture = self.texture.get_or_insert_with(|| {
                ui.ctx().load_texture(
                    "design-view",
                    self.images[self.index].clone(),
                    Default::default(),
                )
            });
            ui.add(
                egui::Image::new(&*texture)
                    .fit_to_exact_size(egui::Vec2::splat(size))
                    .maintain_aspect_ratio(true),
            );
        });
        if count > 1 {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Previous view").clicked() {
                    *camera = (self.index + count - 1) % count;
                }
                ui.label(format!("{} / {count}", self.index + 1));
                if ui.button("Next view").clicked() {
                    *camera = (self.index + 1) % count;
                }
            });
        }
    }
}
