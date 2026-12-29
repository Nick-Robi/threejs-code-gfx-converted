mod artifact_urls;
pub mod artifacts;
pub mod colab;
pub mod corpus_suite;
mod corpus_types;
pub mod design;
mod design_agent;
mod export_staging;
pub mod flagship_glb_qa;
pub mod flagship_pipeline;
pub mod gold_suite;
pub mod material_budget;
pub mod native_material;
pub mod pipeline;
pub mod pipeline_bake;
pub mod pipeline_export;
mod pipeline_types;
pub mod probe;
pub mod queue;
mod queue_types;
mod queue_worker;
pub mod store;
mod store_schema;
pub mod verify_glb;

pub const CRATE_NAME: &str = "t2a-runtime";

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub use artifacts::{
    build_job_artifact_urls, mime_type_for_path, validate_safe_segment, ArtifactAccessError,
    LocalArtifactStore,
};
pub use colab::{
    parse_colab_gpu, tier_to_gpu_flag, ColabBatchScriptOutput, ColabBatchScriptRequest,
    ColabOffloadAdapter, COLAB_MAX_TIMEOUT_SEC, COLAB_PROJECT_NAME, COLAB_SHARED_OUTBOX,
};
pub use corpus_suite::{
    render_corpus_suite_summary, run_corpus_suite, select_corpus_cases, CorpusCaseResult,
    CorpusManifestCase, CorpusSuiteOptions, CorpusSuiteReport,
};
pub use flagship_glb_qa::{
    compute_glb_topology_stats, extract_glb_diagnostics, extract_glb_garment,
    simulate_nedo_on_garment, update_flagship_manifest_and_zip, ExtractedGlbGarment,
    GlbTurnaroundDiagnostics,
};
pub use flagship_pipeline::{
    build_character_physics_for_spec, compose_calibrated_turnaround_for_glb,
    compose_calibrated_turnaround_for_spec, compose_turnaround_from_dir, parse_cloth_preset,
    decode_and_validate_png, run_flagship_pipeline, run_nedo_drape_for_spec, simulate_nedo_cloth,
    simulate_nedo_cloth_for_spec,
    write_nedo_drape_artifacts, FlagshipRunReport, FlagshipRunRequest, NedoDrapeOutcome,
    TurnaroundComposeRequest, TurnaroundComposeResult,
};
pub use gold_suite::{
    render_gold_suite_markdown, run_gold_suite, GoldSuiteFixtureResult, GoldSuiteOptions,
    GoldSuiteReport,
};
pub use material_budget::compute_per_material_resolutions;
pub use pipeline::{run_conversion_pipeline, CancelToken, PipelineRunRequest, PipelineRunResult};
pub use probe::{probe_environment, EnvironmentProbeReport};
pub use queue::{
    is_terminal_status, EnrichedJobRecord, JobEventSubscription, JobManager, JobManagerConfig,
};
pub use store::{JobOutputUpdate, SqliteJobStore, StoredJobRow};
pub use t2a_sandbox::capture_glb_showcase_renders as render_glb_showcase;
pub use verify_glb::{
    verify_glb_against_reference, QaFramingSpec, VerifyGlbRequest, VerifyGlbResult,
};
