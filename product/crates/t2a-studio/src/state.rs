use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Pos2, Rect, TextureHandle};
use t2a_gpu::{LoadedGlbScene, OrbitCamera, ShadingMode, ViewportRenderParams};
use t2a_ir::{
    default_conversion_options, gold_fixtures, GoldFixtureDescriptor, StaticCodeAnalysisResult,
};
use t2a_runtime::EnvironmentProbeReport;
use t2a_types::{
    ConversionOptions, JobEnqueueRequest, JobEvent, JobStatus, JobSummary, RendererMode,
    SkeletonIr, StudioFilterOverrides, StudioNodeClass,
};

pub use crate::backend::{BgMessage, StudioBackend};
use crate::channel_ops::{pick_richest_material_index, ChannelIsolation, ChannelKindTab};
use crate::job_loader::{load_job_directory, LoadedJobArtifacts};
pub use crate::modals::ColabModalState;
pub use crate::presets::{
    BakePresetKind, CameraPreset, ConfirmPromptState, ConsoleDrawerTab, LeftActivityTab,
    NewScriptModalState, PendingAction, RightInspectorTab, ScriptTemplateKind, SettingsModalTab,
};
use crate::theme::{ThemeGrade, OPTICAL_BAY_CLEAR_SRGB};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkbenchTab {
    Viewport3D,
    SkeletonXRay,
    ParityDiff,
    UvAtlasPbr,
    OutputsRecipe,
}

impl WorkbenchTab {
    pub const ALL: [Self; 5] = [
        Self::Viewport3D,
        Self::SkeletonXRay,
        Self::ParityDiff,
        Self::UvAtlasPbr,
        Self::OutputsRecipe,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Viewport3D => "3D Asset Viewport",
            Self::SkeletonXRay => "Proto-Skeleton X-Ray",
            Self::ParityDiff => "1:1 Parity Diff",
            Self::UvAtlasPbr => "UV Atlas & PBR",
            Self::OutputsRecipe => "Outputs & Recipe",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkeletonOverlayOptions {
    pub show_hierarchy: bool,
    pub show_spines: bool,
    pub show_curves: bool,
    pub xray_opacity: f32,
}

impl Default for SkeletonOverlayOptions {
    fn default() -> Self {
        Self { show_hierarchy: true, show_spines: true, show_curves: true, xray_opacity: 0.94 }
    }
}

pub struct StudioState {
    pub theme_grade: ThemeGrade,
    pub fixtures: Vec<GoldFixtureDescriptor>,
    pub selected_fixture_id: String,
    pub entry_file: String,
    pub source_file_path: Option<PathBuf>,
    pub code_dirty: bool,
    pub source_code: String,
    pub extra_files: BTreeMap<String, String>,
    pub active_file_tab: Option<String>,
    pub active_code_line: usize,
    pub analysis: Option<StaticCodeAnalysisResult>,
    pub analysis_error: Option<String>,
    pub options: ConversionOptions,
    pub filter_overrides: StudioFilterOverrides,
    pub active_tab: WorkbenchTab,
    pub left_activity: LeftActivityTab,
    pub right_inspector: RightInspectorTab,
    pub console_tab: ConsoleDrawerTab,
    pub show_left_panel: bool,
    pub show_right_panel: bool,
    pub show_console_drawer: bool,
    pub fixture_search: String,
    pub fixture_filter_mode: Option<RendererMode>,
    pub scene_search: String,
    pub outputs_search: String,
    pub outputs_group_filter: Option<String>,
    pub code_find_open: bool,
    pub code_find_query: String,
    pub code_find_match_idx: usize,
    pub camera: OrbitCamera,
    pub render_params: ViewportRenderParams,
    pub skeleton_opts: SkeletonOverlayOptions,
    pub scene_revision: u64,
    pub skeleton_revision: u64,
    pub shared_scene: Option<Arc<LoadedGlbScene>>,
    pub filtered_skeleton: Option<Arc<SkeletonIr>>,
    pub loaded_job: Option<LoadedJobArtifacts>,
    pub diff_view_idx: usize,
    pub wipe_position: f32,
    pub show_heatmap: bool,
    pub heatmap_opacity: f32,
    pub show_contact_sheet: bool,
    pub selected_material_idx: usize,
    pub selected_channel: ChannelKindTab,
    pub channel_isolation: ChannelIsolation,
    pub show_uv_wireframe: bool,
    pub selected_recipe_tab: usize,
    pub textures: HashMap<String, TextureHandle>,
    pub env_probe: Option<EnvironmentProbeReport>,
    pub probe_in_flight: bool,
    pub active_job_id: Option<String>,
    pub is_running_job: bool,
    pub job_progress_pct: f32,
    pub job_events: Vec<JobEvent>,
    pub job_history: Vec<JobSummary>,
    pub show_history: bool,
    pub show_hw_popover: bool,
    pub hw_popover_anchor: Option<Pos2>,
    pub hw_trigger_rect: Option<Rect>,
    pub colab_modal: ColabModalState,
    pub command_palette_open: bool,
    pub command_palette_just_opened: bool,
    pub command_palette_query: String,
    pub command_palette_idx: usize,
    pub new_script_modal: NewScriptModalState,
    pub show_settings_modal: bool,
    pub settings_tab: SettingsModalTab,
    pub show_shortcuts_modal: bool,
    pub show_about_modal: bool,
    pub confirm_prompt: Option<ConfirmPromptState>,
    pub status_banner: Option<String>,
}

impl StudioState {
    pub fn new(initial_fixture: Option<&str>) -> Self {
        let fixtures = gold_fixtures();
        let default_id = initial_fixture.unwrap_or("01-kitbash-turret").to_string();
        let colab_modal = ColabModalState::new(&fixtures);
        let mut state = Self {
            theme_grade: ThemeGrade::Light,
            fixtures,
            selected_fixture_id: default_id.clone(),
            entry_file: "scene.tsx".to_string(),
            source_file_path: None,
            code_dirty: false,
            source_code: String::new(),
            extra_files: BTreeMap::new(),
            active_file_tab: None,
            active_code_line: 0,
            analysis: None,
            analysis_error: None,
            options: default_conversion_options(),
            filter_overrides: StudioFilterOverrides::default(),
            active_tab: WorkbenchTab::Viewport3D,
            left_activity: LeftActivityTab::Code,
            right_inspector: RightInspectorTab::BakeExport,
            console_tab: ConsoleDrawerTab::Telemetry,
            show_left_panel: true,
            show_right_panel: true,
            show_console_drawer: false,
            fixture_search: String::new(),
            fixture_filter_mode: None,
            scene_search: String::new(),
            outputs_search: String::new(),
            outputs_group_filter: None,
            code_find_open: false,
            code_find_query: String::new(),
            code_find_match_idx: 0,
            camera: OrbitCamera::default(),
            render_params: ViewportRenderParams { clear_color: OPTICAL_BAY_CLEAR_SRGB, ..ViewportRenderParams::default() },
            skeleton_opts: SkeletonOverlayOptions::default(),
            scene_revision: 0,
            skeleton_revision: 0,
            shared_scene: None,
            filtered_skeleton: None,
            loaded_job: None,
            diff_view_idx: 7,
            wipe_position: 0.5,
            show_heatmap: false,
            heatmap_opacity: 0.65,
            show_contact_sheet: false,
            selected_material_idx: 0,
            selected_channel: ChannelKindTab::BaseColor,
            channel_isolation: ChannelIsolation::Rgba,
            show_uv_wireframe: true,
            selected_recipe_tab: 0,
            textures: HashMap::new(),
            env_probe: None,
            probe_in_flight: false,
            active_job_id: None,
            is_running_job: false,
            job_progress_pct: 0.0,
            job_events: Vec::new(),
            job_history: Vec::new(),
            show_history: false,
            show_hw_popover: false,
            hw_popover_anchor: None,
            hw_trigger_rect: None,
            colab_modal,
            command_palette_open: false,
            command_palette_just_opened: false,
            command_palette_query: String::new(),
            command_palette_idx: 0,
            new_script_modal: NewScriptModalState::default(),
            show_settings_modal: false,
            settings_tab: SettingsModalTab::Baker,
            show_shortcuts_modal: false,
            show_about_modal: false,
            confirm_prompt: None,
            status_banner: None,
        };
        state.load_fixture(&default_id);
        state
    }

    pub fn apply_loaded_job(&mut self, loaded: LoadedJobArtifacts) {
        self.textures.clear();
        if let Some(ref scene) = loaded.glb_scene {
            self.camera = OrbitCamera::fit_bounds(&scene.bounds);
            self.shared_scene = Some(Arc::new(scene.clone()));
            self.scene_revision = self.scene_revision.wrapping_add(1).max(1);
        } else {
            self.shared_scene = None;
        }
        self.selected_material_idx = pick_richest_material_index(&loaded.materials);
        if let Some(mat) = loaded.materials.get(self.selected_material_idx) {
            if !mat.channels.contains_key(&self.selected_channel) {
                if let Some(&first_ch) = mat.channels.keys().next() {
                    self.selected_channel = first_ch;
                }
            }
        }
        if let Some(ref recipe) = loaded.recipe {
            if !recipe.script_module_source.is_empty() && self.source_code.is_empty() {
                self.source_code = recipe.script_module_source.clone();
                self.entry_file = recipe.entry_file.clone();
                self.reanalyze_code();
            }
        }
        if !loaded.ref_views.contains_key(&self.diff_view_idx) {
            if let Some(&first_view) = loaded.ref_views.keys().next() {
                self.diff_view_idx = first_view;
            }
        }
        self.loaded_job = Some(loaded);
        self.rebuild_filtered_skeleton();
    }

    pub fn load_job_from_dir(&mut self, dir: &Path) {
        match load_job_directory(dir) {
            Ok(loaded) => {
                self.status_banner = Some(format!(
                    "Loaded {} ({} tris, {} mats)",
                    loaded.job_id,
                    loaded.total_triangles,
                    loaded.materials.len()
                ));
                self.apply_loaded_job(loaded);
            }
            Err(err) => self.status_banner = Some(format!("Failed to load job: {err}")),
        }
    }

    pub fn rebuild_filtered_skeleton(&mut self) {
        self.filtered_skeleton = self
            .loaded_job
            .as_ref()
            .and_then(|j| j.skeleton_ir.as_ref())
            .map(|raw| {
                let mut filtered = raw.clone();
                if !self.skeleton_opts.show_hierarchy {
                    filtered.nodes.clear();
                }
                if !self.skeleton_opts.show_spines {
                    filtered.primitive_spines.clear();
                }
                if !self.skeleton_opts.show_curves {
                    filtered.curve_skeleton_joints.clear();
                }
                Arc::new(filtered)
            });
        self.skeleton_revision = self.skeleton_revision.wrapping_add(1).max(1);
    }

    pub fn set_node_override(&mut self, node_id: &str, default_class: StudioNodeClass, include: bool) {
        self.filter_overrides.force_include_node_ids.retain(|id| id != node_id);
        self.filter_overrides.force_exclude_node_ids.retain(|id| id != node_id);
        match (default_class, include) {
            (StudioNodeClass::StudioExcluded, true) => {
                self.filter_overrides.force_include_node_ids.push(node_id.to_string());
            }
            (StudioNodeClass::Asset, false) => {
                self.filter_overrides.force_exclude_node_ids.push(node_id.to_string());
            }
            _ => {}
        }
        self.sync_filter_overrides_to_options();
    }

    pub fn effective_node_included(&self, node_id: &str, default_class: StudioNodeClass) -> bool {
        if self.filter_overrides.force_include_node_ids.iter().any(|id| id == node_id) {
            return true;
        }
        if self.filter_overrides.force_exclude_node_ids.iter().any(|id| id == node_id) {
            return false;
        }
        default_class == StudioNodeClass::Asset
    }

    pub fn sync_filter_overrides_to_options(&mut self) {
        let empty = self.filter_overrides.force_include_node_ids.is_empty()
            && self.filter_overrides.force_exclude_node_ids.is_empty()
            && self.filter_overrides.include_invisible_nodes.is_none();
        self.options.studio_filter_overrides = (!empty).then(|| self.filter_overrides.clone());
    }

    pub fn build_enqueue_request(&mut self) -> JobEnqueueRequest {
        self.sync_filter_overrides_to_options();
        JobEnqueueRequest {
            source_code: self.source_code.clone(),
            entry_file: self.entry_file.clone(),
            options: self.options.clone(),
            extra_files: self.extra_files.clone(),
        }
    }

    pub fn effective_render_params(&self) -> ViewportRenderParams {
        let mut p = self.render_params;
        p.clear_color = OPTICAL_BAY_CLEAR_SRGB;
        p.show_skeleton_xray = self.active_tab == WorkbenchTab::SkeletonXRay;
        p.xray_opacity = self.skeleton_opts.xray_opacity;
        if p.show_skeleton_xray && p.shading_mode == ShadingMode::PbrNeutral {
            p.exposure = 0.72;
        }
        p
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
                self.job_progress_pct = ev.progress_pct;
                if t2a_runtime::is_terminal_status(ev.status) {
                    self.is_running_job = false;
                    if ev.status == JobStatus::Failed {
                        self.status_banner = Some(ev.message.clone());
                    }
                }
                if !self.job_events.iter().any(|e| e.seq == ev.seq && e.job_id == ev.job_id) {
                    self.job_events.push(ev);
                }
            }
            BgMessage::JobCompletedDir { job_id, dir } => {
                self.is_running_job = false;
                if dir.join("canonical").join("asset.glb").is_file() {
                    self.load_job_from_dir(&dir);
                    self.status_banner = Some(format!("Completed & loaded {job_id}"));
                }
            }
            BgMessage::HistoryLoaded(rows) => self.job_history = rows,
            BgMessage::CancelResult(msg) => {
                self.is_running_job = false;
                self.status_banner = Some(msg);
            }
        }
    }
}
