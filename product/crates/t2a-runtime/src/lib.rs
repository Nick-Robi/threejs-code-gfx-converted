mod artifact_urls;
pub mod artifacts;
pub mod colab;
pub mod gold_suite;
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
pub use gold_suite::{
    render_gold_suite_markdown, run_gold_suite, GoldSuiteFixtureResult, GoldSuiteOptions,
    GoldSuiteReport,
};
pub use pipeline::{
    run_conversion_pipeline, CancelToken, PipelineRunRequest, PipelineRunResult,
};
pub use probe::{probe_environment, EnvironmentProbeReport};
pub use queue::{
    is_terminal_status, EnrichedJobRecord, JobEventSubscription, JobManager, JobManagerConfig,
};
pub use store::{JobOutputUpdate, SqliteJobStore, StoredJobRow};
pub use t2a_sandbox::capture_glb_showcase_renders as render_glb_showcase;
