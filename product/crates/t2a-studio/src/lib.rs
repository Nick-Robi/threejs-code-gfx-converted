pub mod activity_bar;
pub mod app;
pub mod backend;
pub mod channel_ops;
pub mod code_pane;
pub mod command_palette;
pub mod console_drawer;
mod design {
    include!("design.rs");

    impl DesignDialog {
        pub(crate) fn astra(prompt: String) -> Self {
            Self { prompt, method: Method::Codex, ..Self::default() }
        }
    }
}
mod design_preview;
pub mod dialogs;
pub mod creator_pane;
pub mod creator_state;
pub mod wardrobe_panel;
pub mod physics_lighting_panel;
pub mod turnaround_mcp_pane;
pub use creator_state::{CharacterPose, CreatorStudioState, GeneratorBackend, apply_flagship_to_workspace, compute_live_animated_vertices};
pub mod diff_pane;
pub mod fonts;
pub mod hardware_health;
pub mod headless_capture;
pub mod icon_glyphs;
pub mod icons;
pub mod job_loader;
pub mod menu_bar;
pub mod modals;
pub mod outputs_pane;
pub mod palette;
pub mod pipeline_rail;
pub mod presets;
pub mod right_pane;
pub mod scene_tree_pane;
pub mod scorecard;
pub mod settings_modal;
pub mod state;
pub mod state_actions;
pub mod syntax;
pub mod theme;
pub mod top_bar;
pub mod uv_pane;
pub mod viewport_pane;
pub mod wgpu_callback;

pub use app::{render_workbench_ui, StudioApp};
pub use channel_ops::{
    compute_material_swatch_rgba, count_material_uv_charts, derive_semantic_material_name,
    evaluate_scorecard_gates, isolate_rgba_channel, pick_richest_material_index, truncate_chars,
    view_passes_all_gates, ChannelIsolation, ChannelKindTab, MaterialTextureSet,
    ScorecardGateStatus,
};
pub use headless_capture::{
    capture_studio_proof_views, HeadlessCaptureConfig, HeadlessCaptureReport,
};
pub use job_loader::{load_job_directory, LoadedJobArtifacts};
pub use state::{
    ConsoleDrawerTab, LeftActivityTab, RightInspectorTab, SettingsModalTab, StudioState,
    WorkbenchTab,
};
pub use syntax::{
    color_for_token, highlight_code_layout_job, tokenize_code_spans, SyntaxTokenKind,
};
pub use top_bar::{evaluate_hardware_health, HardwareHealthSummary, HealthLevel};
