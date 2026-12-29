use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use t2a_ir::design::{draft, revise};
use t2a_studio::backend::{BgMessage, StudioBackend};
use t2a_studio::{render_workbench_ui, theme::apply_dcc_theme, LeftActivityTab, StudioState};
use t2a_types::{EngineTarget, JobEvent, JobStage, JobStatus};

const ORIGINAL: &str = "export const unsaved = 42;";
const SAVE_PATH: &str = "existing/art.js";
const CAR: &str = "Blue sports car";

struct Workbench {
    ctx: Context,
    state: StudioState,
    backend: StudioBackend,
    screen: Rect,
    labels: Vec<(String, Rect)>,
    copied: String,
    picture: Option<u64>,
}

impl Workbench {
    fn new(width: f32) -> Self {
        let ctx = Context::default();
        apply_dcc_theme(&ctx);
        let mut state = StudioState::new(None);
        state.entry_file = "art.js".into();
        state.source_code = ORIGINAL.to_owned();
        state
            .extra_files
            .insert("part.js".into(), "const part = 1;".into());
        state.active_file_tab = Some("part.js".into());
        state.source_file_path = Some(PathBuf::from(SAVE_PATH));
        state.code_dirty = true;
        state.options.targets = vec![EngineTarget::Unity, EngineTarget::Ue5];
        Self {
            ctx,
            state,
            backend: StudioBackend::new_offline(),
            screen: Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 680.0)),
            labels: Vec::new(),
            copied: String::new(),
            picture: None,
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(self.screen),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            render_workbench_ui(ui, &mut self.state, &self.backend)
        });
        self.labels.clear();
        for clipped in output.shapes {
            if let egui::Shape::Text(t) = clipped.shape {
                let rect = t.visual_bounding_rect();
                if clipped.clip_rect.contains(rect.center()) {
                    self.labels.push((t.galley.text().to_owned(), rect));
                }
            }
        }
        for command in output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.copied = text;
            }
        }
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                let egui::ImageData::Color(img) = &delta.image;
                if *id != egui::TextureId::default() && img.resolution() == [512, 512] {
                    let mut hash = DefaultHasher::new();
                    img.pixels().hash(&mut hash);
                    assert!(img.pixels().iter().any(|pixel| *pixel != img.pixels()[0]));
                    self.picture = Some(hash.finish());
                }
            }
        }
        output.textures_delta.clear();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| Event::Key {
            key,
            modifiers,
            pressed,
            physical_key: None,
            repeat: false,
        };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
    }

    fn open(&mut self) {
        self.key(Key::N, Modifiers::CTRL | Modifiers::SHIFT);
        self.expect("Preview concept");
        assert!(self.state.has_open_modal());
        assert!(!self.state.new_script_modal.open);
        assert!(self.state.confirm_prompt.is_none());
    }

    fn sees(&self, text: &str) -> bool {
        self.labels.iter().any(|(label, _)| label.contains(text))
    }

    fn expect(&self, text: &str) {
        assert!(self.sees(text), "missing {text:?} in {:?}", self.labels);
    }

    fn click(&mut self, label: &str) {
        self.frame(vec![]);
        self.frame(vec![]);
        let rect = self
            .labels
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("missing {label:?} in {:?}", self.labels))
            .1;
        assert!(self.screen.contains_rect(rect), "{label} was clipped");
        let pos = rect.center();
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }

    fn finish_preview(&mut self) {
        self.expect("Stop waiting");
        let start = Instant::now();
        self.picture = None;
        while self.sees("Stop waiting") {
            assert!(
                start.elapsed() < Duration::from_secs(120),
                "preview timed out"
            );
            self.backend
                .runtime
                .block_on(async { tokio::time::sleep(Duration::from_millis(30)).await });
            self.frame(vec![]);
        }
        self.frame(vec![]);
    }

    fn assert_original(&self) {
        let s = &self.state;
        assert_eq!(s.source_code, ORIGINAL);
        assert!(s.code_dirty);
        assert_eq!(s.entry_file, "art.js");
        assert_eq!(
            s.source_file_path.as_ref().unwrap(),
            &PathBuf::from(SAVE_PATH)
        );
        assert_eq!(s.selected_fixture_id, "01-kitbash-turret");
        assert_eq!(s.active_file_tab.as_deref(), Some("part.js"));
        assert_eq!(s.extra_files["part.js"], "const part = 1;");
        assert!(!s.is_running_job);
    }
}

#[test]
fn cancel_pending_draft_preserves_unsaved_script_and_save_target() {
    let mut studio = Workbench::new(520.0);
    studio.open();
    studio.frame(vec![Event::Text(CAR.into())]);
    studio.frame(vec![]);
    studio.expect(CAR);
    studio.key(Key::F5, Modifiers::NONE);
    studio.key(Key::N, Modifiers::CTRL);
    studio.key(Key::Enter, Modifiers::CTRL);
    studio.expect("Stop waiting");
    studio.key(Key::Escape, Modifiers::NONE);
    assert!(!studio.state.has_open_modal());
    studio.assert_original();
    studio.open();
    studio.backend.runtime.block_on(tokio::task::yield_now());
    studio.frame(vec![]);
    studio.expect("Preview concept");
    assert!(!studio.sees(CAR));
    studio.assert_original();
}

#[test]
fn stopping_an_old_request_cannot_publish_its_error_in_the_next_draft() {
    let mut studio = Workbench::new(480.0);
    studio.open();
    studio.frame(vec![Event::Text("unsupported".into())]);
    studio.key(Key::Enter, Modifiers::CTRL);
    studio.click("Stop waiting");
    studio.click("Workshop");
    studio.backend.runtime.block_on(tokio::task::yield_now());
    studio.frame(vec![]);
    studio.expect("Green abandoned industrial workshop");
    assert!(!studio.sees("Unsupported local wording"));
    studio.assert_original();
}

#[test]
fn file_menu_imports_a_reviewed_pair_and_opens_the_concept() {
    let mut studio = Workbench::new(1080.0);
    studio.state.code_dirty = false;
    studio.click("File");
    studio.click("New from Prompt...");
    studio.click("Manual JSON");
    let pair = draft("Orange backpack").unwrap();
    studio.click("Paste design.json");
    studio.frame(vec![Event::Paste(serde_json::to_string(&pair).unwrap())]);
    studio.key(Key::Enter, Modifiers::CTRL);
    studio.finish_preview();
    studio.expect("Edit concept");
    studio.expect("Edit SPEC");
    studio.click("Edit concept");
    assert_eq!(studio.state.entry_file, "concept.js");
    assert_eq!(studio.state.source_code, pair.concept);
    assert!(studio.state.code_dirty && studio.state.source_file_path.is_none());
    assert!(!studio.state.is_running_job);
    studio.open();
    studio.click("Revise from the open concept script");
    studio.finish_preview();
    studio.click("Review model");
    studio.finish_preview();
    studio.click("Edit model");
    studio.click("Discard & continue");
    assert_eq!(studio.state.source_code, pair.model);
    assert!(studio.state.code_dirty && !studio.state.is_running_job);
}

#[test]
fn manual_brief_and_invalid_import_are_recoverable_without_sending_anything() {
    let mut studio = Workbench::new(540.0);
    studio.open();
    studio.click("Car");
    studio.expect(CAR);
    studio.click("Codex");
    studio.expect("usage charges");
    studio.expect("Send to Codex");
    studio.key(Key::Enter, Modifiers::CTRL);
    assert!(!studio.sees("Stop waiting"));
    studio.click("Manual JSON");
    studio.click("Copy author brief");
    assert_eq!(
        studio.copied,
        t2a_runtime::design::author_brief(CAR).unwrap()
    );
    assert!(!studio.copied.contains(ORIGINAL));
    studio.click("Paste design.json");
    studio.frame(vec![Event::Paste("{}".into())]);
    studio.click("Import design JSON");
    studio.finish_preview();
    studio.expect("valid JSON");
    studio.expect("{}");
    studio.assert_original();
    studio.click("Local starter");
    studio.expect(CAR);
    studio.click("Cancel (Esc)");
    assert!(!studio.state.has_open_modal());
    studio.assert_original();
}

#[test]
fn local_lit_reviews_revision_and_bake_use_the_selected_model() {
    let mut studio = Workbench::new(1080.0);
    studio.open();
    studio.click("Car");
    studio.click("Preview concept");
    studio.finish_preview();
    studio.expect("Edit SPEC");
    let first = studio.picture.expect("lit concept texture");
    let original = draft(CAR).unwrap();
    let spec = original
        .concept
        .lines()
        .find_map(|line| line.strip_prefix("const SPEC = "))
        .unwrap()
        .trim_end_matches(';');
    let new_spec = spec.replace("#2563bc", "#e11288");
    assert_ne!(new_spec, spec);
    let expected = revise(&original.concept.replacen(spec, &new_spec, 1)).unwrap();
    studio.click("Edit SPEC");
    studio.click(spec);
    studio.key(Key::A, Modifiers::COMMAND | Modifiers::CTRL);
    studio.frame(vec![Event::Paste("{}".into())]);
    studio.click("Revise from SPEC");
    studio.finish_preview();
    studio.expect("Invalid SPEC");
    studio.click("{}");
    studio.key(Key::A, Modifiers::COMMAND | Modifiers::CTRL);
    studio.frame(vec![Event::Paste(new_spec)]);
    studio.key(Key::Escape, Modifiers::NONE);
    studio.expect("Revise or discard");
    studio.click("Revise from SPEC");
    studio.finish_preview();
    studio.expect("#e11288");
    let revised = studio.picture.expect("revised lit concept texture");
    assert_ne!(first, revised);
    studio.click("Copy design JSON");
    let replay = t2a_runtime::design::import_design(&studio.copied).unwrap();
    assert_eq!(replay.concept, expected.concept);
    assert_eq!(replay.model, expected.model);
    studio.click("Next view");
    studio.expect("9 / 14");
    let rotated = studio.picture.expect("rotated concept texture");
    assert_ne!(revised, rotated);
    studio.click("Review model");
    studio.finish_preview();
    studio.expect("Edit model");
    let detail = studio.picture.expect("lit model texture");
    studio.expect("9 / 14");
    assert_ne!(rotated, detail);
    studio.click("Edit model");
    studio.expect("Save & continue");
    studio.key(Key::Escape, Modifiers::NONE);
    studio.assert_original();
    studio.click("Translate & Bake");
    studio.assert_original();
    studio.click("Discard & continue");
    let state = &mut studio.state;
    assert_eq!(state.source_code, expected.model);
    assert_eq!(state.entry_file, "model.js");
    assert!(state.source_file_path.is_none() && state.code_dirty);
    assert!(state.active_file_tab.is_none() && state.extra_files.is_empty());
    assert!(state.selected_fixture_id.is_empty());
    assert_eq!(state.left_activity, LeftActivityTab::Code);
    assert!(state.show_left_panel && state.analysis_error.is_none());
    assert!(state.is_running_job);
    state.handle_bg_message(BgMessage::JobCompletedDir {
        job_id: "previous".into(),
        dir: PathBuf::new(),
    });
    let event = JobEvent {
        job_id: "previous".into(),
        seq: 1,
        stage: JobStage::Completed,
        status: JobStatus::Completed,
        progress_pct: 100.0,
        message: String::new(),
        timestamp_iso: String::new(),
        metrics: None,
        artifact_uris: None,
        error: None,
    };
    state.handle_bg_message(BgMessage::JobEvent(event.clone()));
    assert!(state.job_events.is_empty());
    assert!(state.is_running_job);
    let request = state.build_enqueue_request();
    assert_eq!(request.source_code, expected.model);
    assert!(request.extra_files.is_empty());
    assert_eq!(
        request.options.targets,
        [EngineTarget::Unity, EngineTarget::Ue5]
    );
    state.request_revert_fixture();
    assert!(state.confirm_prompt.is_none());
    let failed = studio.backend.rx.try_recv().unwrap();
    assert!(matches!(failed, BgMessage::JobEnqueueFailed(_)));
    state.handle_bg_message(failed);
    assert_eq!(state.source_code, expected.model);
    assert!(state.code_dirty && !state.is_running_job);
    state.handle_bg_message(BgMessage::JobEnqueued {
        job_id: event.job_id.clone(),
    });
    state.handle_bg_message(BgMessage::JobEvent(event));
    assert_eq!(state.job_events.len(), 1);
    assert!(!state.is_running_job);
}
