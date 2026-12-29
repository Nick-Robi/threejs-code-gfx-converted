use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::{SecondsFormat, Utc};
use image::{DynamicImage, RgbImage};
use rayon::prelude::*;
use t2a_types::{
    EngineTarget, ParityCameraViewKind, ParityComparisonMode, ParityGateProfile, ParityReport,
    ParityReportDocument, ParityThresholds, ParityViewMetrics, T2aError, T2aResult, SCHEMA_VERSION,
};

use crate::contact_sheet::{render_contact_sheet, ContactSheetView};
use crate::flip::{compute_ldr_flip_with_ppd, DEFAULT_PPD};
use crate::gates::{camera_id, evaluate_gates, ViewGateSummary};
use crate::magma::render_flip_magma;
use crate::metrics::{
    compute_albedo_delta_e00_with_samples, compute_silhouette_iou_masks, compute_ssim,
    compute_world_normal_error_with_samples, extract_foreground_mask, GreenChannelCheck,
};

pub use crate::gates::view_passes_thresholds;

pub const DEFAULT_LIGHTING_PROFILE: &str = "khronos-pbr-neutral";

#[derive(Debug, Clone)]
pub struct ParityEvalOptions {
    pub asset_id: String,
    pub target: EngineTarget,
    pub ppd: f64,
    pub lighting_profile: String,
    pub gate_profile: Option<ParityGateProfile>,
}

impl Default for ParityEvalOptions {
    fn default() -> Self {
        Self {
            asset_id: "asset".to_string(),
            target: EngineTarget::CanonicalGlb,
            ppd: DEFAULT_PPD,
            lighting_profile: DEFAULT_LIGHTING_PROFILE.to_string(),
            gate_profile: None,
        }
    }
}

struct EvaluatedView {
    metrics: ParityViewMetrics,
    ref_lit: RgbImage,
    test_lit: RgbImage,
    flip_magma: RgbImage,
    albedo_samples: Vec<f64>,
    normal_samples: Vec<f64>,
    green_check: GreenChannelCheck,
}

pub fn evaluate_parity_directories(
    ref_dir: &Path,
    test_dir: &Path,
    out_dir: &Path,
    thresholds: &ParityThresholds,
    mode: ParityComparisonMode,
) -> T2aResult<ParityReport> {
    evaluate_parity_directories_with_options(
        ref_dir,
        test_dir,
        out_dir,
        thresholds,
        mode,
        &ParityEvalOptions::default(),
    )
}

pub fn evaluate_parity_directories_with_options(
    ref_dir: &Path,
    test_dir: &Path,
    out_dir: &Path,
    thresholds: &ParityThresholds,
    mode: ParityComparisonMode,
    options: &ParityEvalOptions,
) -> T2aResult<ParityReport> {
    evaluate_parity_document(ref_dir, test_dir, out_dir, thresholds, mode, options)
        .map(|document| document.report)
}

pub fn evaluate_parity_document(
    ref_dir: &Path,
    test_dir: &Path,
    out_dir: &Path,
    thresholds: &ParityThresholds,
    mode: ParityComparisonMode,
    options: &ParityEvalOptions,
) -> T2aResult<ParityReportDocument> {
    let started = Instant::now();
    validate_directories(ref_dir, test_dir, out_dir)?;

    if !crate::flip::valid_ppd(options.ppd) {
        return Err(T2aError::Qa(format!("invalid FLIP ppd={}", options.ppd)));
    }
    let evaluated = evaluate_views(ref_dir, test_dir, options.ppd)?;
    let summaries: Vec<ViewGateSummary<'_>> = evaluated
        .iter()
        .map(|ev| ViewGateSummary {
            metrics: &ev.metrics,
            albedo_samples: &ev.albedo_samples,
            normal_samples: &ev.normal_samples,
            green_check: ev.green_check,
        })
        .collect();

    let gate = evaluate_gates(thresholds, &summaries)?;
    let passed = gate.reasons.is_empty();
    let views: Vec<ParityViewMetrics> = evaluated.iter().map(|ev| ev.metrics.clone()).collect();

    let heatmaps_dir = out_dir.join("heatmaps");
    fs::create_dir_all(&heatmaps_dir)?;

    evaluated.par_iter().try_for_each(|ev| -> T2aResult<()> {
        let path = heatmaps_dir.join(format!(
            "view_{:02}_flip_magma.png",
            ev.metrics.view.index()
        ));
        ev.flip_magma
            .save(&path)
            .map_err(|err| T2aError::Qa(format!("failed to save {}: {err}", path.display())))
    })?;

    let report = ParityReport {
        schema_version: SCHEMA_VERSION.to_string(),
        asset_id: options.asset_id.clone(),
        target: options.target,
        comparison_mode: mode,
        lighting_profile: options.lighting_profile.clone(),
        view_count: views.len() as u32,
        passed,
        aggregate: gate.aggregate,
        thresholds: thresholds.clone(),
        views,
        failed_reasons: gate.reasons,
        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        evaluated_at_iso: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
    };

    let sheet_views: Vec<ContactSheetView<'_>> = evaluated
        .iter()
        .map(|ev| ContactSheetView {
            metrics: &ev.metrics,
            ref_lit: &ev.ref_lit,
            test_lit: &ev.test_lit,
            flip_magma: &ev.flip_magma,
            passed: gate.failed_views.iter().all(|f| f.view != ev.metrics.view),
        })
        .collect();
    let contact_sheet = render_contact_sheet(&report, &sheet_views);
    let sheet_path = out_dir.join("qa-contact-sheet.png");
    contact_sheet
        .save(&sheet_path)
        .map_err(|err| T2aError::Qa(format!("failed to save {}: {err}", sheet_path.display())))?;

    let document = ParityReportDocument {
        report,
        gate_profile: options
            .gate_profile
            .unwrap_or(ParityGateProfile::for_mode(mode)),
        failed_views: gate.failed_views,
    };
    let report_path = out_dir.join("parity-report.json");
    fs::write(&report_path, serde_json::to_string_pretty(&document)?)?;

    Ok(document)
}

pub fn read_parity_document(path: &Path) -> T2aResult<ParityReportDocument> {
    let raw = fs::read(path)
        .map_err(|err| T2aError::Qa(format!("failed to read {}: {err}", path.display())))?;
    serde_json::from_slice(&raw)
        .map_err(|err| T2aError::Qa(format!("invalid parity report {}: {err}", path.display())))
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn resolve_for_prefix_check(path: &Path) -> T2aResult<PathBuf> {
    let abs = if path.is_absolute() {
        normalize_lexical(path)
    } else {
        normalize_lexical(&std::env::current_dir()?.join(path))
    };
    let mut tail = Vec::new();
    let mut cur = abs.as_path();
    while !cur.exists() {
        if let Some(name) = cur.file_name() {
            tail.push(name.to_os_string());
        }
        match cur.parent() {
            Some(parent) => cur = parent,
            None => break,
        }
    }
    let mut resolved = if cur.exists() {
        fs::canonicalize(cur)?
    } else {
        cur.to_path_buf()
    };
    for part in tail.into_iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

fn validate_directories(ref_dir: &Path, test_dir: &Path, out_dir: &Path) -> T2aResult<()> {
    if !ref_dir.is_dir() {
        return Err(T2aError::NotFound(format!(
            "reference directory does not exist: {}",
            ref_dir.display()
        )));
    }
    if !test_dir.is_dir() {
        return Err(T2aError::NotFound(format!(
            "test directory does not exist: {}",
            test_dir.display()
        )));
    }
    let ref_canon = fs::canonicalize(ref_dir)?;
    let test_canon = fs::canonicalize(test_dir)?;
    if ref_canon.starts_with(&test_canon) || test_canon.starts_with(&ref_canon) {
        return Err(T2aError::Qa(
            "reference and candidate directories must be disjoint".to_string(),
        ));
    }
    let out_resolved = resolve_for_prefix_check(out_dir)?;
    if out_resolved.starts_with(&ref_canon) || out_resolved.starts_with(&test_canon) {
        return Err(T2aError::Qa(
            "out_dir must not equal or be nested inside ref_dir or test_dir".to_string(),
        ));
    }
    Ok(())
}

fn open_image(path: &Path) -> T2aResult<DynamicImage> {
    if !path.is_file() {
        return Err(T2aError::NotFound(format!(
            "missing parity pass image: {}",
            path.display()
        )));
    }
    image::open(path)
        .map_err(|err| T2aError::Qa(format!("failed to read {}: {err}", path.display())))
}

fn normalize_uri_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn pass_path(base_dir: &Path, pass: &str, file_name: &str) -> PathBuf {
    base_dir.join(pass).join(file_name)
}

fn evaluate_views(ref_dir: &Path, test_dir: &Path, ppd: f64) -> T2aResult<Vec<EvaluatedView>> {
    let results: Vec<_> = ParityCameraViewKind::ALL
        .par_iter()
        .map(|&view| (view, evaluate_single_view(ref_dir, test_dir, view, ppd)))
        .collect();
    let mut evaluated = Vec::with_capacity(results.len());
    let mut errors = Vec::new();
    let mut missing_only = true;
    for (view, result) in results {
        match result {
            Ok(ev) => evaluated.push(ev),
            Err(err) => {
                missing_only &= matches!(err, T2aError::NotFound(_));
                errors.push(format!("{} {err}", camera_id(view)));
            }
        }
    }
    if errors.is_empty() {
        Ok(evaluated)
    } else if missing_only {
        Err(T2aError::NotFound(errors.join("\n")))
    } else {
        Err(T2aError::Qa(errors.join("\n")))
    }
}

fn evaluate_single_view(
    ref_dir: &Path,
    test_dir: &Path,
    view: ParityCameraViewKind,
    ppd: f64,
) -> T2aResult<EvaluatedView> {
    let file_name = view.file_name();
    let ref_lit_path = pass_path(ref_dir, "lit", &file_name);
    let test_lit_path = pass_path(test_dir, "lit", &file_name);

    let ref_lit = open_image(&ref_lit_path)?.to_rgb8();
    let test_lit = open_image(&test_lit_path)?.to_rgb8();
    let ref_alpha = open_image(&pass_path(ref_dir, "alpha", &file_name))?;
    let test_alpha = open_image(&pass_path(test_dir, "alpha", &file_name))?;
    let ref_albedo = open_image(&pass_path(ref_dir, "albedo", &file_name))?.to_rgb8();
    let test_albedo = open_image(&pass_path(test_dir, "albedo", &file_name))?.to_rgb8();
    let ref_norm = open_image(&pass_path(ref_dir, "normal", &file_name))?.to_rgb8();
    let test_norm = open_image(&pass_path(test_dir, "normal", &file_name))?.to_rgb8();

    let dims = ref_lit.dimensions();
    let same_dims = test_lit.dimensions() == dims
        && (ref_alpha.width(), ref_alpha.height()) == dims
        && (test_alpha.width(), test_alpha.height()) == dims
        && ref_albedo.dimensions() == dims
        && test_albedo.dimensions() == dims
        && ref_norm.dimensions() == dims
        && test_norm.dimensions() == dims;
    if !same_dims {
        return Err(T2aError::Qa(format!(
            "dimension mismatch across passes for {file_name}"
        )));
    }

    let ref_mask = extract_foreground_mask(&ref_alpha);
    let test_mask = extract_foreground_mask(&test_alpha);
    let silhouette_iou = compute_silhouette_iou_masks(&ref_mask, &test_mask)?;
    let flip = compute_ldr_flip_with_ppd(&ref_lit, &test_lit, ppd)?;
    let flip_magma = render_flip_magma(&flip.map, flip.width, flip.height);
    let (albedo_stats, albedo_samples) =
        compute_albedo_delta_e00_with_samples(&ref_albedo, &test_albedo, &ref_mask, &test_mask)?;
    let ssim = compute_ssim(&ref_lit, &test_lit)?;
    let (normal_stats, normal_samples) =
        compute_world_normal_error_with_samples(&ref_norm, &test_norm, &ref_mask, &test_mask)?;

    let metrics = ParityViewMetrics {
        view,
        flip_mean: flip.mean,
        flip_p95: flip.p95,
        silhouette_iou,
        albedo_delta_e00_mean: albedo_stats.mean,
        albedo_delta_e00_p95: albedo_stats.p95,
        ssim,
        world_normal_error_mean_deg: normal_stats.mean_deg,
        world_normal_error_p95_deg: normal_stats.p95_deg,
        reference_image_uri: Some(normalize_uri_path(&ref_lit_path)),
        candidate_image_uri: Some(normalize_uri_path(&test_lit_path)),
        flip_heatmap_uri: Some(format!("heatmaps/view_{:02}_flip_magma.png", view.index())),
    };

    Ok(EvaluatedView {
        metrics,
        ref_lit,
        test_lit,
        flip_magma,
        albedo_samples,
        normal_samples,
        green_check: normal_stats.green_check,
    })
}
