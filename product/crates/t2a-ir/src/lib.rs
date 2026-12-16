pub mod analyzer;
mod ast_visitor;
pub mod design;
pub mod fixtures;
pub mod flagship;
pub mod glsl_scan;
pub mod hash;
pub mod local_imports;
pub mod profiles;
pub mod studio_classifier;
pub mod transpile;
pub mod validate;

pub use analyzer::{analyze_code_capabilities, DetectedCodeFeatures, StaticCodeAnalysisResult};
pub use fixtures::{
    discover_fixtures_in, get_gold_fixture, gold_fixtures, load_fixture_by_id,
    load_gold_fixture_source, resolve_fixtures_dir, GoldFixtureDescriptor, LoadedFixture,
};
pub use hash::{
    canonicalize_json, derive_asset_id, hash_headless_recipe, hash_source_code,
    normalize_source_newlines, sha256_hex, RecipeHashInput,
};
pub use local_imports::collect_imported_local_files;
pub use profiles::{
    build_recommended_options, default_conversion_options, default_parity_thresholds,
    derive_asset_name_from_file, engine_target_profile, is_pinned_vendor_specifier,
    sanitize_entry_file_name, sanitize_entry_rel_path, PINNED_VENDOR_SPECIFIERS,
};
pub use studio_classifier::{classify_scene_nodes, StudioClassificationResult};
pub use transpile::{transpile_to_browser_esm, TranspileOptions, TranspileResult};
pub use validate::{
    validate_asset_ir, validate_clay_mesh_ir, validate_conversion_options,
    validate_headless_recipe, validate_job_event, validate_material_bake_ir,
    validate_parity_report, validate_skeleton_ir, ValidationResult,
};
