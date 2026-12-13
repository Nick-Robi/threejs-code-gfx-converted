use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use t2a_export::{
    discover_blender, run_blender_asset_audit, BlenderAuditRequest, BlenderBridgeConfig,
};
use t2a_ir::{gold_fixtures, load_gold_fixture_source};
use t2a_types::{
    BlenderAuditReport, ConversionOptions, EngineTarget, RendererMode, SsaaFactor, T2aError,
    T2aResult, TextureResolution,
};

use crate::pipeline::{run_conversion_pipeline, PipelineRunRequest};

#[derive(Debug, Clone)]
pub struct GoldSuiteOptions {
    pub out_dir: PathBuf,
    pub resolution: TextureResolution,
    pub ssaa_factor: SsaaFactor,
    pub fixture_ids: Option<Vec<String>>,
    pub bake_ao: bool,
    pub enable_blender: bool,
    pub strict: bool,
}

impl GoldSuiteOptions {
    pub fn new(out_dir: impl Into<PathBuf>) -> Self {
        Self {
            out_dir: out_dir.into(),
            resolution: TextureResolution::Res1024,
            ssaa_factor: SsaaFactor::X2,
            fixture_ids: None,
            bake_ao: false,
            enable_blender: true,
            strict: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoldSuiteFixtureResult {
    pub id: String,
    pub title: String,
    pub renderer_mode: RendererMode,
    pub converted: bool,
    pub parity_passed: Option<bool>,
    pub flip_mean: Option<f64>,
    #[serde(rename = "silhouetteIoUMin")]
    pub silhouette_iou_min: Option<f64>,
    pub albedo_delta_e00_mean: Option<f64>,
    pub ssim_min: Option<f64>,
    pub world_normal_error_mean_deg: Option<f64>,
    pub blender_audit_pass: Option<bool>,
    pub total_triangles: Option<u32>,
    pub material_count: Option<usize>,
    pub duration_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glb_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_sheet_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blender_audit_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoldSuiteReport {
    pub generated_at_iso: String,
    pub resolution: TextureResolution,
    pub ssaa_factor: SsaaFactor,
    pub bake_ao: bool,
    pub blender_enabled: bool,
    pub total_fixtures: usize,
    pub passed_fixtures: usize,
    pub all_passed: bool,
    pub total_duration_ms: f64,
    pub results: Vec<GoldSuiteFixtureResult>,
}

fn fixture_passed(item: &GoldSuiteFixtureResult, blender_expected: bool) -> bool {
    let parity_ok = item.parity_passed.unwrap_or(false);
    let blender_ok = if blender_expected {
        item.blender_audit_pass.unwrap_or(false)
    } else {
        item.blender_audit_pass.unwrap_or(true)
    };
    item.converted && parity_ok && blender_ok && item.error.is_none()
}

fn failed_fixture_result(
    id: String,
    title: String,
    renderer_mode: RendererMode,
    parity_passed: Option<bool>,
    duration_ms: f64,
    error: String,
) -> GoldSuiteFixtureResult {
    GoldSuiteFixtureResult {
        id,
        title,
        renderer_mode,
        converted: false,
        parity_passed,
        flip_mean: None,
        silhouette_iou_min: None,
        albedo_delta_e00_mean: None,
        ssim_min: None,
        world_normal_error_mean_deg: None,
        blender_audit_pass: None,
        total_triangles: None,
        material_count: None,
        duration_ms,
        glb_path: None,
        contact_sheet_path: None,
        blender_audit_path: None,
        error: Some(error),
    }
}

pub async fn run_gold_suite(opts: &GoldSuiteOptions) -> T2aResult<GoldSuiteReport> {
    let started = Instant::now();
    fs::create_dir_all(&opts.out_dir)?;

    let ids: Vec<String> = match &opts.fixture_ids {
        Some(list) if !list.is_empty() => list.clone(),
        _ => gold_fixtures().into_iter().map(|f| f.id).collect(),
    };

    let blender_path = if opts.enable_blender {
        discover_blender(None)
    } else {
        None
    };
    let blender_cfg = BlenderBridgeConfig {
        blender_path: blender_path.clone(),
        workers_dir: None,
        gltfpack_path: None,
    };

    let mut results = Vec::with_capacity(ids.len());
    for id in ids {
        let item_start = Instant::now();
        let loaded = match load_gold_fixture_source(&id) {
            Ok(f) => f,
            Err(err) => {
                results.push(failed_fixture_result(
                    id.clone(),
                    id,
                    RendererMode::Webgl2,
                    None,
                    item_start.elapsed().as_secs_f64() * 1000.0,
                    err.to_string(),
                ));
                continue;
            }
        };

        let run_dir = opts.out_dir.join("runs").join(&loaded.descriptor.id);
        let conv_opts = ConversionOptions {
            targets: vec![EngineTarget::CanonicalGlb],
            resolution: opts.resolution,
            ssaa_factor: opts.ssaa_factor,
            bake_ao: opts.bake_ao,
            run_parity_qa: true,
            ..ConversionOptions::default()
        };
        let mut pipe_req = PipelineRunRequest::new(
            format!("gold-{}", loaded.descriptor.id),
            loaded.source,
            loaded.entry_rel_path,
            conv_opts,
            run_dir,
        );
        pipe_req.extra_files = loaded.extra_files;
        pipe_req.asset_name = Some(loaded.descriptor.id.clone());
        pipe_req.enable_blender = false;

        match run_conversion_pipeline(pipe_req, None).await {
            Ok(out) => {
                let dst_glb = opts.out_dir.join(format!("{}.glb", loaded.descriptor.id));
                fs::copy(&out.canonical_glb_path, &dst_glb)?;

                let dst_sheet = if let Some(ref sheet) = out.contact_sheet_path {
                    let target = opts
                        .out_dir
                        .join(format!("{}-contact-sheet.png", loaded.descriptor.id));
                    fs::copy(sheet, &target)?;
                    Some(target.to_string_lossy().to_string())
                } else {
                    None
                };

                let (blender_pass, blender_path_str, audit_err) = if blender_path.is_some() {
                    let audit_out = opts
                        .out_dir
                        .join(format!("{}-blender-audit.json", loaded.descriptor.id));
                    let mut req = BlenderAuditRequest::for_game(dst_glb.clone());
                    req.out_json = Some(audit_out.clone());
                    let cfg = blender_cfg.clone();
                    let audit_res: T2aResult<BlenderAuditReport> =
                        tokio::task::spawn_blocking(move || run_blender_asset_audit(&cfg, &req))
                            .await
                            .map_err(|e| T2aError::Qa(format!("blender audit panicked: {e}")))?;
                    match audit_res {
                        Ok(rep) => {
                            if !audit_out.is_file() {
                                let _ = fs::write(&audit_out, serde_json::to_string_pretty(&rep)?);
                            }
                            (Some(rep.pass), Some(audit_out.to_string_lossy().to_string()), None)
                        }
                        Err(err) => (Some(false), None, Some(err.to_string())),
                    }
                } else {
                    (None, None, None)
                };

                let parity = out.parity_report.as_ref();
                results.push(GoldSuiteFixtureResult {
                    id: loaded.descriptor.id,
                    title: loaded.descriptor.title,
                    renderer_mode: out.asset_ir.renderer_mode,
                    converted: true,
                    parity_passed: parity.map(|p| p.passed),
                    flip_mean: parity.map(|p| p.aggregate.flip_mean),
                    silhouette_iou_min: parity.map(|p| p.aggregate.silhouette_iou_min),
                    albedo_delta_e00_mean: parity.map(|p| p.aggregate.albedo_delta_e00_mean),
                    ssim_min: parity.map(|p| p.aggregate.ssim_min),
                    world_normal_error_mean_deg: parity
                        .map(|p| p.aggregate.world_normal_error_mean_deg),
                    blender_audit_pass: blender_pass,
                    total_triangles: Some(out.asset_ir.clay_mesh.total_triangles),
                    material_count: Some(out.asset_ir.material_bake.materials.len()),
                    duration_ms: item_start.elapsed().as_secs_f64() * 1000.0,
                    glb_path: Some(dst_glb.to_string_lossy().to_string()),
                    contact_sheet_path: dst_sheet,
                    blender_audit_path: blender_path_str,
                    error: audit_err,
                });
            }
            Err(err) => {
                results.push(failed_fixture_result(
                    loaded.descriptor.id,
                    loaded.descriptor.title,
                    loaded.descriptor.expected_renderer_mode,
                    Some(false),
                    item_start.elapsed().as_secs_f64() * 1000.0,
                    err.to_string(),
                ));
            }
        }
    }

    let blender_used = blender_path.is_some();
    let passed_fixtures = results
        .iter()
        .filter(|r| fixture_passed(r, blender_used))
        .count();
    let total_fixtures = results.len();
    let all_passed = total_fixtures > 0 && passed_fixtures == total_fixtures;

    let report = GoldSuiteReport {
        generated_at_iso: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        resolution: opts.resolution,
        ssaa_factor: opts.ssaa_factor,
        bake_ao: opts.bake_ao,
        blender_enabled: blender_used,
        total_fixtures,
        passed_fixtures,
        all_passed,
        total_duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        results,
    };

    let report_path = opts.out_dir.join("gold-suite-report.json");
    fs::write(&report_path, serde_json::to_string_pretty(&report)?)?;

    if opts.strict && !report.all_passed {
        return Err(T2aError::Qa(format!(
            "gold-suite strict mode failed: {passed_fixtures}/{total_fixtures} fixtures passed"
        )));
    }
    Ok(report)
}

fn fmt_opt(val: Option<f64>, prec: usize) -> String {
    val.map_or_else(|| "-".to_string(), |v| format!("{v:.prec$}"))
}

pub fn render_gold_suite_markdown(report: &GoldSuiteReport) -> String {
    let mut lines = vec![
        "| Fixture | Mode | Tris | FLIP | IoU Min | dE00 | SSIM | Norm deg | Blender | Status | Time |"
            .to_string(),
        "|---|---|---:|---:|---:|---:|---:|---:|---|---|---:|".to_string(),
    ];
    for r in &report.results {
        let mode = format!("{:?}", r.renderer_mode);
        let tris = r
            .total_triangles
            .map_or_else(|| "-".to_string(), |t| t.to_string());
        let blender = match r.blender_audit_pass {
            Some(true) => "PASS",
            Some(false) => "FAIL",
            None => "SKIP",
        };
        let status = if fixture_passed(r, report.blender_enabled) {
            "PASS"
        } else {
            "FAIL"
        };
        lines.push(format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.1}s |",
            r.id,
            mode,
            tris,
            fmt_opt(r.flip_mean, 4),
            fmt_opt(r.silhouette_iou_min, 4),
            fmt_opt(r.albedo_delta_e00_mean, 2),
            fmt_opt(r.ssim_min, 4),
            fmt_opt(r.world_normal_error_mean_deg, 2),
            blender,
            status,
            r.duration_ms / 1000.0
        ));
    }
    lines.push(String::new());
    lines.push(format!(
        "Summary: {}/{} passed ({:.1}s)",
        report.passed_fixtures,
        report.total_fixtures,
        report.total_duration_ms / 1000.0
    ));
    lines.join("\n")
}
