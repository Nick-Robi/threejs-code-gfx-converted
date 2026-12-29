use t2a_ir::{analyze_code_capabilities, load_gold_fixture_source};
use t2a_types::JobStatus;

use crate::backend::{BgMessage, StudioBackend};
use crate::presets::{
    apply_camera_preset, CameraPreset, ConfirmPromptState, ConsoleDrawerTab, LeftActivityTab,
    PendingAction, ScriptTemplateKind,
};
use crate::state::StudioState;

impl StudioState {
    pub fn has_open_modal(&self) -> bool {
        self.colab_modal.open
            || self.design.is_some()
            || self.command_palette_open
            || self.new_script_modal.open
            || self.show_settings_modal
            || self.show_shortcuts_modal
            || self.show_about_modal
            || self.confirm_prompt.is_some()
    }

    pub(crate) fn active_document(&self) -> (&str, &str) {
        self.active_file_tab.as_ref()
            .and_then(|file| self.extra_files.get(file).map(|text| (file.as_str(), text.as_str())))
            .unwrap_or((&self.entry_file, &self.source_code))
    }

    pub fn effective_source_label(&self) -> String {
        self.active_document().0.to_owned()
    }

    pub fn load_fixture(&mut self, fixture_id: &str) {
        self.try_load_fixture(fixture_id);
    }

    fn try_load_fixture(&mut self, fixture_id: &str) -> bool {
        match load_gold_fixture_source(fixture_id) {
            Ok(loaded) => {
                self.selected_fixture_id = fixture_id.to_string();
                self.source_file_path = None;
                self.active_file_tab = None;
                self.code_dirty = false;
                self.entry_file = if loaded.extra_files.is_empty() {
                    loaded.descriptor.file_name
                } else {
                    loaded.entry_rel_path
                };
                self.source_code = loaded.source;
                self.extra_files = loaded.extra_files;
                self.active_code_line = 0;
                self.reanalyze_code();
                true
            }
            Err(err) => {
                self.status_banner = Some(format!("Fixture load warning: {err}"));
                false
            }
        }
    }

    pub fn request_load_fixture(&mut self, fixture_id: &str) {
        if self.code_dirty {
            self.confirm_prompt = Some(ConfirmPromptState {
                title: "Discard Unsaved Script Changes?".into(),
                body: format!("You have unsaved edits in '{}'. Save before loading '{}'?", self.entry_file, fixture_id),
                action: PendingAction::LoadFixture(fixture_id.to_string()),
            });
        } else { self.load_fixture(fixture_id); }
    }

    pub fn request_open_script(&mut self) {
        if self.code_dirty {
            self.confirm_prompt = Some(ConfirmPromptState {
                title: "Discard Unsaved Script Changes?".into(),
                body: format!("Save edits to '{}' before opening another script?", self.entry_file),
                action: PendingAction::OpenScriptFile,
            });
        } else { self.open_script_dialog(); }
    }

    pub fn request_new_script(&mut self) {
        if self.code_dirty {
            self.confirm_prompt = Some(ConfirmPromptState {
                title: "Discard Unsaved Script Changes?".into(),
                body: format!("Save edits to '{}' before creating a new script?", self.entry_file),
                action: PendingAction::NewScript,
            });
        } else {
            self.new_script_modal.open = true;
            self.new_script_modal.error = None;
        }
    }

    pub fn request_revert_fixture(&mut self) {
        if self.selected_fixture_id.is_empty() { return; }
        self.confirm_prompt = Some(ConfirmPromptState {
            title: "Revert Script to Fixture Baseline?".into(),
            body: format!("Reload '{}' from the bundled gold fixture and discard edits?", self.selected_fixture_id),
            action: PendingAction::RevertToFixture,
        });
    }

    pub fn execute_pending_action(&mut self, action: PendingAction) {
        match action {
            PendingAction::LoadFixture(id) => self.load_fixture(&id),
            PendingAction::OpenScriptFile => self.open_script_dialog(),
            PendingAction::NewScript => {
                self.new_script_modal.open = true;
                self.new_script_modal.error = None;
            }
            PendingAction::RevertToFixture => {
                let id = self.selected_fixture_id.clone();
                if self.try_load_fixture(&id) {
                    self.status_banner = Some(format!("Reverted to fixture {id}"));
                }
            }
        }
    }

    pub fn open_script_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Three.js / R3F / TSL", &["js", "mjs", "jsx", "ts", "tsx"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(src) => {
                    let fname = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("scene.js");
                    self.selected_fixture_id.clear();
                    self.entry_file = fname.to_string();
                    self.source_file_path = Some(path);
                    self.source_code = src;
                    self.extra_files.clear();
                    self.active_file_tab = None;
                    self.active_code_line = 0;
                    self.code_dirty = false;
                    self.left_activity = LeftActivityTab::Code;
                    self.show_left_panel = true;
                    self.reanalyze_code();
                    self.status_banner = Some(format!("Opened {}", self.entry_file));
                }
                Err(err) => self.status_banner = Some(format!("Read error: {err}")),
            }
        }
    }

    pub fn save_active_script(&mut self, save_as: bool) -> bool {
        let target = if !save_as {
            self.source_file_path.clone()
        } else {
            None
        }
        .or_else(|| {
            rfd::FileDialog::new()
                .add_filter("Three.js / R3F / TSL", &["js", "mjs", "jsx", "ts", "tsx"])
                .set_file_name(&self.entry_file)
                .save_file()
        });
        let Some(path) = target else { return false };
        match std::fs::write(&path, &self.source_code) {
            Ok(()) => {
                if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                    self.entry_file = fname.to_string();
                }
                self.source_file_path = Some(path);
                self.code_dirty = false;
                self.status_banner = Some(format!("Saved {}", self.entry_file));
                true
            }
            Err(err) => {
                self.status_banner = Some(format!("Save error: {err}"));
                false
            }
        }
    }

    pub fn open_job_folder_dialog(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.load_job_from_dir(&dir);
        }
    }

    pub fn apply_new_script(&mut self, file_name: String, template: ScriptTemplateKind) {
        self.selected_fixture_id.clear();
        self.entry_file = file_name;
        self.source_file_path = None;
        self.extra_files.clear();
        self.active_file_tab = None;
        self.source_code = template.starter_source().to_string();
        self.active_code_line = 0;
        self.code_dirty = false;
        self.left_activity = LeftActivityTab::Code;
        self.show_left_panel = true;
        self.new_script_modal.open = false;
        self.new_script_modal.error = None;
        self.reanalyze_code();
        self.status_banner = Some(format!(
            "Created {} ({})",
            self.entry_file,
            template.badge()
        ));
    }

    pub fn apply_camera_preset(&mut self, preset: CameraPreset) {
        let bounds = self.shared_scene.as_ref().map(|s| &s.bounds);
        apply_camera_preset(&mut self.camera, bounds, preset);
    }

    pub fn request_design(&mut self) {
        if !self.has_open_modal() {
            self.show_hw_popover = false;
            self.design = Some(crate::design::DesignDialog::default());
        }
    }

    pub(crate) fn install_design_source(&mut self, name: &str, source: String) {
        self.selected_fixture_id.clear();
        self.source_file_path = None;
        self.extra_files.clear();
        self.entry_file = name.to_owned();
        self.source_code = source;
        self.active_file_tab = None;
        self.active_code_line = 0;
        self.code_dirty = true;
        self.code_find_open = false;
        self.left_activity = LeftActivityTab::Code;
        self.show_left_panel = true;
        self.loaded_job = None;
        self.shared_scene = None;
        self.textures.clear();
        self.active_job_id = None;
        self.job_events.clear();
        self.job_progress_pct = 0.0;
        self.filter_overrides.force_include_node_ids.clear();
        self.filter_overrides.force_exclude_node_ids.clear();
        self.sync_filter_overrides_to_options();
        self.rebuild_filtered_skeleton();
        self.reanalyze_code();
        self.status_banner = Some(format!("Opened {name} as an unsaved script"));
    }

    pub fn trigger_bake(&mut self, backend: &StudioBackend) {
        if self.is_running_job || self.creator.export.is_some() { return; }
        if self.is_creator_source()
            && self.creator.zero_blender_default
            && (self.creator.export_vrm1 || self.creator.export_physics_packs)
        {
            crate::physics_lighting_panel::start_export(self, backend);
            return;
        }
        let req = self.build_enqueue_request();
        self.active_job_id = None;
        self.is_running_job = true;
        self.job_progress_pct = 2.0;
        self.show_console_drawer = true;
        self.console_tab = ConsoleDrawerTab::Telemetry;
        backend.spawn_enqueue(req);
    }

    pub fn reanalyze_code(&mut self) {
        match analyze_code_capabilities(&self.source_code, &self.entry_file) {
            Ok(res) => {
                self.analysis = Some(res);
                self.analysis_error = None;
            }
            Err(err) => {
                self.analysis = None;
                self.analysis_error = Some(err.to_string());
            }
        }
    }

    pub fn handle_bg_message(&mut self, msg: BgMessage) {
        match msg {
            BgMessage::ProbeCompleted(report) => {
                self.env_probe = Some(*report);
                self.probe_in_flight = false;
            }
            BgMessage::JobEnqueued { job_id } => {
                self.active_job_id = Some(job_id);
                self.is_running_job = true;
                self.job_progress_pct = 1.0;
                self.job_events.clear();
            }
            BgMessage::JobEnqueueFailed(err) => {
                self.is_running_job = false;
                self.status_banner = Some(format!("Job failed to start: {err}"));
            }
            BgMessage::JobEvent(ev) => {
                if self.active_job_id.as_deref() != Some(&ev.job_id) {
                    return;
                }
                self.job_progress_pct = ev.progress_pct;
                if t2a_runtime::is_terminal_status(ev.status) {
                    self.is_running_job = false;
                    if matches!(ev.status, JobStatus::Failed | JobStatus::Cancelled) {
                        self.status_banner = Some(ev.message.clone());
                    }
                }
                if !self
                    .job_events
                    .iter()
                    .any(|e| e.seq == ev.seq && e.job_id == ev.job_id)
                {
                    self.job_events.push(ev);
                }
            }
            BgMessage::JobCompletedDir { job_id, dir } => {
                if self.active_job_id.as_deref() != Some(&job_id)
                    || !self.job_events.last().is_some_and(|event| {
                        event.job_id == job_id && event.status == JobStatus::Completed
                    })
                {
                    return;
                }
                match crate::load_job_directory(&dir) {
                    Ok(loaded) if loaded.glb_scene.is_some() => {
                        self.apply_loaded_job(loaded);
                        self.status_banner = Some(format!("Completed & loaded {job_id}"));
                    }
                    Ok(_) => self.status_banner = Some(format!("Missing canonical GLB for {job_id}")),
                    Err(err) => self.status_banner = Some(format!("Failed to load job {job_id}: {err:#}")),
                }
            }
            BgMessage::JobMonitorFailed { job_id, error } => {
                if self.active_job_id.as_deref() == Some(&job_id) {
                    self.status_banner = Some(format!("Job {job_id}: {error}"));
                }
            }
            BgMessage::HistoryLoaded(rows) => {
                self.history_error = None;
                self.job_history = rows;
            }
            BgMessage::HistoryFailed(error) => self.history_error = Some(error),
            BgMessage::CancelResult(msg) => self.status_banner = Some(msg),
            BgMessage::JobCancellation { job_id, result } => {
                if self.cancellable_job_id() != Some(job_id.as_str()) { return; }
                self.status_banner = Some(match result {
                    Ok(true) => {
                        self.is_running_job = false;
                        format!("Cancelled job {job_id}")
                    }
                    Ok(false) => format!("Job {job_id} was not cancelled"),
                    Err(err) => format!("Cancel failed: {err}"),
                });
            }
            BgMessage::FlagshipExportCompleted(report) => {
                self.is_running_job = false;
                self.job_progress_pct = 100.0;
                self.flagship_running = false;
                self.creator.export = None;
                let preview = self.shared_scene.take().filter(|_| self.character_preview());
                let camera = self.camera;
                if report.out_dir.is_dir() && report.out_dir.join("canonical").join("asset.glb").is_file() {
                    self.load_job_from_dir(&report.out_dir);
                } else if report.canonical_glb_path.is_file() {
                    if let Ok(scene) = t2a_gpu::load_glb_file(&report.canonical_glb_path) {
                        self.camera = t2a_gpu::OrbitCamera::fit_bounds(&scene.bounds);
                        self.shared_scene = Some(std::sync::Arc::new(scene));
                        self.scene_revision = self.scene_revision.wrapping_add(1).max(1);
                    }
                }
                if preview.is_some() {
                    self.shared_scene = preview;
                    self.camera = camera;
                    self.creator.preview_revision = Some(self.scene_revision);
                }
                self.textures.remove("turnaround");
                self.creator.turnaround_png_path = report.turnaround_sheet_path.clone();
                self.creator.vrm_verified = report.vrm_valid;
                self.creator.vrm_valid = report.vrm_valid.unwrap_or(false);
                self.creator.nedo_penetrations = report.nedo_penetrations;
                self.creator.last_export_dir = Some(report.out_dir.clone());
                let vrm_tag = if report.vrm_valid == Some(true) { " · VRM 1.0 VERIFIED" } else { "" };
                let nedo_tag = report.nedo_penetrations.map_or(String::new(), |n| format!(" · NeDO {n} Penetrations"));
                self.status_banner = Some(format!(
                    "Flagship exported ({} tris{vrm_tag}{nedo_tag}) -> {}",
                    report.triangle_count,
                    report.out_dir.display()
                ));
            }
            BgMessage::FlagshipExportFailed(err) => {
                self.is_running_job = false;
                self.flagship_running = false;
                self.creator.export = None;
                self.status_banner = Some(format!("Flagship export failed · {err}"));
            }
        }
    }
}

#[cfg(test)]
#[path = "audit_studio.rs"]
pub(crate) mod audit_studio;
