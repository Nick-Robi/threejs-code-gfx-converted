use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::{SecondsFormat, Utc};
use t2a_export::discover_blender;
use t2a_ir::{collect_imported_local_files, resolve_fixtures_dir};
use t2a_types::{ConversionOptions, T2aError, T2aResult};

pub use crate::corpus_types::{
    render_corpus_suite_summary, select_corpus_cases, CorpusCaseResult, CorpusManifestCase,
    CorpusSuiteOptions, CorpusSuiteReport,
};
use crate::corpus_types::{case_archetype_key, case_passed, CorpusManifestFile};
use crate::pipeline::{run_conversion_pipeline, PipelineRunRequest};

fn resolve_case_file(fixtures_dir: &Path, case_file: &str) -> PathBuf {
    if let Some(rel) = case_file.strip_prefix("product/fixtures/") {
        return fixtures_dir.join(rel);
    }
    if let Some(repo_root) = fixtures_dir.parent().and_then(Path::parent) {
        return repo_root.join(case_file);
    }
    PathBuf::from(case_file)
}

fn collect_preset_glb_sizes(run_dir: &Path) -> BTreeMap<String, u64> {
    let candidates = [
        ("web", "presets/web/asset_web.glb"),
        ("unity", "presets/unity/asset_unity_gltfast.glb"),
        ("godot", "presets/godot/asset_godot.glb"),
        ("ue5", "presets/ue5/asset_ue5_interchange.glb"),
        ("r3f", "presets/r3f/asset_r3f.glb"),
        ("roblox", "presets/roblox/asset_roblox.glb"),
        ("robloxOpt", "presets/roblox/asset_roblox_opt.glb"),
    ];
    let mut out = BTreeMap::new();
    for (name, rel) in candidates {
        if let Ok(meta) = fs::metadata(run_dir.join(rel)) {
            out.insert(name.to_string(), meta.len());
        }
    }
    out
}

fn failed_case_result(
    case: &CorpusManifestCase,
    duration_ms: f64,
    error: String,
) -> CorpusCaseResult {
    CorpusCaseResult {
        id: case.id.clone(),
        index: case.index,
        category: case.category.clone(),
        slug: case.slug.clone(),
        archetype: case_archetype_key(case),
        converted: false,
        parity_passed: Some(false),
        flip_mean: None,
        silhouette_iou_min: None,
        albedo_delta_e00_mean: None,
        albedo_delta_e00_p95: None,
        ssim_min: None,
        world_normal_error_mean_deg: None,
        world_normal_error_p95_deg: None,
        blender_audit_pass: None,
        total_triangles: None,
        material_count: None,
        canonical_glb_bytes: None,
        preset_glb_bytes: BTreeMap::new(),
        duration_ms,
        failed_reasons: Vec::new(),
        error: Some(error),
    }
}

pub async fn run_corpus_suite(opts: &CorpusSuiteOptions) -> T2aResult<CorpusSuiteReport> {
    let started = Instant::now();
    fs::create_dir_all(&opts.out_dir)?;

    let fixtures_dir = resolve_fixtures_dir()?;
    let manifest_path = fixtures_dir.join("corpus").join("manifest.json");
    let manifest_raw = fs::read_to_string(&manifest_path).map_err(|err| {
        T2aError::NotFound(format!(
            "failed to read corpus manifest '{}': {err}",
            manifest_path.display()
        ))
    })?;
    let manifest: CorpusManifestFile = serde_json::from_str(&manifest_raw)?;
    let selected = select_corpus_cases(&manifest.cases, opts);
    if selected.is_empty() {
        return Err(T2aError::Validation(
            "corpus-suite matched zero cases for the given filters".to_string(),
        ));
    }

    let blender_used = opts.enable_blender && discover_blender(None).is_some();
    let mut results = Vec::with_capacity(selected.len());

    for case in selected {
        let item_start = Instant::now();
        let case_path = resolve_case_file(&fixtures_dir, &case.file);
        let source = match fs::read_to_string(&case_path) {
            Ok(s) => s,
            Err(err) => {
                results.push(failed_case_result(
                    &case,
                    item_start.elapsed().as_secs_f64() * 1000.0,
                    format!("failed to read '{}': {err}", case_path.display()),
                ));
                continue;
            }
        };
        let (entry_rel_path, extra_files) = collect_imported_local_files(&case_path, &source);
        let run_dir = opts.out_dir.join("runs").join(&case.id);
        let conv_opts = ConversionOptions {
            targets: opts.targets.clone(),
            resolution: opts.resolution,
            ssaa_factor: opts.ssaa_factor,
            bake_ao: opts.bake_ao,
            run_parity_qa: true,
            ..ConversionOptions::default()
        };
        let mut pipe_req = PipelineRunRequest::new(
            format!("corpus-{}", case.id),
            source,
            entry_rel_path,
            conv_opts,
            run_dir.clone(),
        );
        pipe_req.extra_files = extra_files;
        pipe_req.asset_name = Some(case.id.clone());
        pipe_req.enable_blender = opts.enable_blender;

        match run_conversion_pipeline(pipe_req, None).await {
            Ok(out) => {
                let parity = out.parity_report.as_ref();
                let canonical_glb_bytes = fs::metadata(&out.canonical_glb_path).ok().map(|m| m.len());
                let preset_glb_bytes = collect_preset_glb_sizes(&run_dir);
                let blender_audit_pass = if blender_used {
                    Some(out.blender_audit.as_ref().is_some_and(|a| a.pass))
                } else {
                    out.blender_audit.as_ref().map(|a| a.pass)
                };
                results.push(CorpusCaseResult {
                    id: case.id.clone(),
                    index: case.index,
                    category: case.category.clone(),
                    slug: case.slug.clone(),
                    archetype: case_archetype_key(&case),
                    converted: true,
                    parity_passed: parity.map(|p| p.passed),
                    flip_mean: parity.map(|p| p.aggregate.flip_mean),
                    silhouette_iou_min: parity.map(|p| p.aggregate.silhouette_iou_min),
                    albedo_delta_e00_mean: parity.map(|p| p.aggregate.albedo_delta_e00_mean),
                    albedo_delta_e00_p95: parity.map(|p| p.aggregate.albedo_delta_e00_p95),
                    ssim_min: parity.map(|p| p.aggregate.ssim_min),
                    world_normal_error_mean_deg: parity
                        .map(|p| p.aggregate.world_normal_error_mean_deg),
                    world_normal_error_p95_deg: parity
                        .map(|p| p.aggregate.world_normal_error_p95_deg),
                    blender_audit_pass,
                    total_triangles: Some(out.asset_ir.clay_mesh.total_triangles),
                    material_count: Some(out.asset_ir.material_bake.materials.len()),
                    canonical_glb_bytes,
                    preset_glb_bytes,
                    duration_ms: item_start.elapsed().as_secs_f64() * 1000.0,
                    failed_reasons: parity
                        .map(|p| p.failed_reasons.clone())
                        .unwrap_or_default(),
                    error: None,
                });
            }
            Err(err) => {
                results.push(failed_case_result(
                    &case,
                    item_start.elapsed().as_secs_f64() * 1000.0,
                    err.to_string(),
                ));
            }
        }
    }

    let converted_cases = results.iter().filter(|r| r.converted).count();
    let passed_cases = results
        .iter()
        .filter(|r| case_passed(r, blender_used))
        .count();
    let total_cases = results.len();
    let all_passed = total_cases > 0 && passed_cases == total_cases;

    let report = CorpusSuiteReport {
        generated_at_iso: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        resolution: opts.resolution,
        ssaa_factor: opts.ssaa_factor,
        targets: opts.targets.clone(),
        bake_ao: opts.bake_ao,
        blender_enabled: blender_used,
        archetypes_only: opts.archetypes_only,
        total_cases,
        converted_cases,
        passed_cases,
        all_passed,
        total_duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        results,
    };

    let report_path = opts.out_dir.join("report.json");
    fs::write(&report_path, serde_json::to_string_pretty(&report)?)?;

    if opts.strict && !report.all_passed {
        return Err(T2aError::Qa(format!(
            "corpus-suite strict mode failed: {passed_cases}/{total_cases} cases passed"
        )));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_archetypes_only_selects_84_unique_archetypes() {
        let fixtures = resolve_fixtures_dir().expect("fixtures dir");
        let raw = fs::read_to_string(fixtures.join("corpus/manifest.json")).expect("read manifest");
        let manifest: CorpusManifestFile = serde_json::from_str(&raw).expect("parse manifest");
        assert_eq!(manifest.cases.len(), 320);

        let mut opts = CorpusSuiteOptions::new("out/test-corpus");
        opts.archetypes_only = true;
        let arch_cases = select_corpus_cases(&manifest.cases, &opts);
        assert_eq!(arch_cases.len(), 84);

        opts.archetypes_only = false;
        opts.category = Some("humanoids".to_string());
        let cat_cases = select_corpus_cases(&manifest.cases, &opts);
        assert_eq!(cat_cases.len(), 40);

        opts.case_ids = Some(vec!["humanoids-01-gothic-plate-knight-tsl".to_string()]);
        let id_cases = select_corpus_cases(&manifest.cases, &opts);
        assert_eq!(id_cases.len(), 1);
    }
}
