use std::path::Path;
use std::time::Instant;

use chrono::{SecondsFormat, Utc};
use t2a_export::{build_headless_recipe, RecipeBuildInput};
use t2a_geom::{normalize_bounds, ConditionedGeometryOutput};
use t2a_ir::{
    analyze_code_capabilities, default_parity_thresholds, derive_asset_id,
    derive_asset_name_from_file, sanitize_entry_rel_path, validate_asset_ir,
    validate_conversion_options,
};
use t2a_qa::{evaluate_parity_directories_with_options, ParityEvalOptions, DEFAULT_PPD};
use t2a_sandbox::{
    capture_glb_showcase_renders, capture_glb_views, CaptureViewsOptions, ExtractSceneOptions,
    SandboxLaunchOptions, SandboxSession,
};
use t2a_types::{
    AssetIr, Box3Bounds, EngineTarget, JobEvent, JobStage, JobStatus, ParityComparisonMode,
    RendererMode, T2aError, T2aResult, SCHEMA_VERSION,
};
use tokio::sync::broadcast;

#[path = "conversion_stage.rs"]
pub(crate) mod conversion_stage;
#[path = "pipeline_motion.rs"]
mod motion;
use crate::pipeline_bake::{run_streaming_hybrid_bake, BakeStageContext, StreamingBakeOutput};
use crate::pipeline_export::{
    export_with_motion, finalize_recipe_manifest_and_zip, ExportStageInput,
};
pub use crate::pipeline_types::{CancelToken, PipelineRunRequest, PipelineRunResult};
use crate::pipeline_types::{ensure_not_cancelled, EventEmitter};

pub async fn run_conversion_pipeline(
    mut req: PipelineRunRequest,
    event_tx: Option<broadcast::Sender<JobEvent>>,
) -> T2aResult<PipelineRunResult> {
    let started = Instant::now();
    let emitter = EventEmitter::new(&req.job_id, req.start_seq, event_tx);
    let cancel = req.cancel_token.as_ref();

    ensure_not_cancelled(cancel, "analyze")?;
    emitter.emit(
        JobStage::Analyzing,
        JobStatus::Running,
        5.0,
        "Analyzing Three.js / R3F / TSL source via oxc",
    );

    let opt_check = validate_conversion_options(&req.options);
    if !opt_check.ok {
        return Err(T2aError::Validation(opt_check.issues.join("; ")));
    }
    let entry_file = sanitize_entry_rel_path(Some(&req.entry_file));
    let mut analysis = analyze_code_capabilities(&req.source_code, &entry_file)?;
    for (extra_rel, extra_src) in &req.extra_files {
        if analyze_code_capabilities(extra_src, extra_rel).is_ok_and(|a| a.features.has_web_gpu_tsl) {
            analysis.features.has_web_gpu_tsl = true;
            analysis.renderer_mode = RendererMode::WebgpuTsl;
        }
    }
    let asset_name = derive_asset_name_from_file(&entry_file, req.asset_name.as_deref());
    let created_at_iso = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);

    let recipe = build_headless_recipe(&RecipeBuildInput {
        source_code: req.source_code.clone(),
        entry_file: entry_file.clone(),
        source_kind: analysis.source_kind,
        renderer_mode: analysis.renderer_mode,
        options: req.options.clone(),
        created_at_iso: Some(created_at_iso.clone()),
    })?;
    let asset_id = derive_asset_id(&recipe.recipe_hash, &asset_name);
    tokio::fs::create_dir_all(&req.output_dir).await?;
    let stage = conversion_stage::ConversionStage::new(&req.output_dir)?;
    let destination = std::mem::replace(&mut req.output_dir, stage.0.clone());

    ensure_not_cancelled(cancel, "sandbox")?;
    emitter.emit(
        JobStage::ExecutingSandbox,
        JobStatus::Running,
        14.0,
        "Launching Chromium sandbox and capturing pristine 14-view references",
    );

    let launch_opts = SandboxLaunchOptions {
        width: req.capture_width,
        height: req.capture_height,
        renderer_mode: Some(analysis.renderer_mode),
        freeze_time_sec: req.options.freeze_time_sec,
        freeze_frame_index: req.options.freeze_frame_index,
        seed: req.options.seed,
        studio_filter_overrides: req.options.studio_filter_overrides.clone(),
        extra_files: req.extra_files.clone(),
        local_assets: req.local_assets.clone(),
        timeout_ms: 90_000,
        ..SandboxLaunchOptions::default()
    };
    let mut session = SandboxSession::launch(&req.source_code, &entry_file, &launch_opts).await?;
    let studio_filter_summary = session.summary.studio_filter.clone();
    let browser_gpu = session.gpu_adapter.clone();
    let session_is_webgpu = session.summary.is_web_gpu;
    let ref_dir = req.output_dir.join("qa-work").join("ref");

    let sandbox_outcome = run_sandbox_stages(
        &mut session,
        &req,
        &entry_file,
        analysis.renderer_mode,
        &ref_dir,
        &emitter,
    )
    .await;

    let _ = session.dispose_bake_groups().await;
    let _ = session.close().await;

    let (conditioned, bake_out, candidate_framing_bounds, clip) = sandbox_outcome?;

    ensure_not_cancelled(cancel, "export")?;
    emitter.emit(
        JobStage::AssemblingGlb,
        JobStatus::Running,
        70.0,
        "Writing canonical GLB and multi-engine presets",
    );

    let asset_ir = AssetIr {
        schema_version: SCHEMA_VERSION.to_string(),
        asset_id: asset_id.clone(),
        name: asset_name.clone(),
        source_hash: recipe.source_hash.clone(),
        recipe_hash: recipe.recipe_hash.clone(),
        renderer_mode: analysis.renderer_mode,
        source_kind: analysis.source_kind,
        skeleton: conditioned.skeleton.clone(),
        clay_mesh: conditioned.clay_mesh.clone(),
        material_bake: bake_out.material_bake,
        recipe: recipe.clone(),
        studio_filter_summary,
        created_at_iso,
    };
    let ir_check = validate_asset_ir(&asset_ir);
    if !ir_check.ok {
        return Err(T2aError::Validation(format!(
            "AssetIR validation failed: {}",
            ir_check.issues.join("; ")
        )));
    }

    let mut export_out = {
        let out_dir = req.output_dir.clone();
        let opts = req.options.clone();
        let submeshes = conditioned.submeshes;
        let mats = bake_out.encoded_materials;
        let ir = asset_ir.clone();
        let name = asset_name.clone();
        let enable_blender = req.enable_blender;
        tokio::task::spawn_blocking(move || {
            let input = ExportStageInput {
                asset_name: &name,
                output_dir: &out_dir,
                options: &opts,
                submeshes: &submeshes,
                materials: &mats,
                asset_ir: &ir,
                enable_blender,
            };
            export_with_motion(&input, clip.as_ref())
        })
        .await
        .map_err(|err| T2aError::Export(format!("export stage panicked: {err}")))??
    };

    let (parity_report, contact_sheet_path) = if req.options.run_parity_qa {
        ensure_not_cancelled(cancel, "parity-qa")?;
        emitter.emit(
            JobStage::RunningParityQa,
            JobStatus::Running,
            82.0,
            "Capturing 14 candidate views and running FLIP/IoU/DeltaE00/Normal QA",
        );
        let qa_work_dir = req.output_dir.join("qa-work");
        std::fs::create_dir_all(&qa_work_dir)?;
        let framing_spec = crate::verify_glb::QaFramingSpec {
            framing_bounds: candidate_framing_bounds,
            capture_width: req.capture_width,
            capture_height: req.capture_height,
            use_web_gpu: session_is_webgpu,
            disable_synthetic_ao: req.options.bake_ao,
        };
        std::fs::write(
            qa_work_dir.join("qa-framing.json"),
            serde_json::to_string_pretty(&framing_spec)?,
        )?;
        let cand_dir = qa_work_dir.join("candidate");
        let cand_opts = CaptureViewsOptions {
            width: req.capture_width,
            height: req.capture_height,
            framing_bounds: candidate_framing_bounds,
            use_web_gpu: session_is_webgpu,
            disable_synthetic_ao: req.options.bake_ao,
            timeout_ms: 120_000,
            ..CaptureViewsOptions::default()
        };
        capture_glb_views(&export_out.canonical_glb_path, &cand_dir, &cand_opts).await?;

        let thresholds = default_parity_thresholds(ParityComparisonMode::SameRenderer);
        let scaled_ppd = DEFAULT_PPD * (f64::from(req.capture_width.max(128)) / 512.0);
        let eval_opts = ParityEvalOptions {
            asset_id: asset_id.clone(),
            target: EngineTarget::CanonicalGlb,
            ppd: scaled_ppd,
            ..ParityEvalOptions::default()
        };
        let qa_ref = ref_dir.clone();
        let qa_out = req.output_dir.clone();
        let report = tokio::task::spawn_blocking(move || {
            evaluate_parity_directories_with_options(
                &qa_ref,
                &cand_dir,
                &qa_out,
                &thresholds,
                ParityComparisonMode::SameRenderer,
                &eval_opts,
            )
        })
        .await
        .map_err(|err| T2aError::Qa(format!("parity QA task panicked: {err}")))??;
        let sheet = req.output_dir.join("qa-contact-sheet.png");
        (Some(report), sheet.is_file().then_some(sheet))
    } else {
        (None, None)
    };

    let showcase_render_paths = if let Some(hero_res) = req.hero_render_res.filter(|&r| r >= 256) {
        ensure_not_cancelled(cancel, "showcase-renders")?;
        let renders_dir = req.output_dir.join("renders");
        capture_glb_showcase_renders(
            &export_out.canonical_glb_path,
            &renders_dir,
            hero_res,
            candidate_framing_bounds,
        )
        .await?
    } else {
        Vec::new()
    };

    ensure_not_cancelled(cancel, "package")?;
    emitter.emit(
        JobStage::ExportingEngines,
        JobStatus::Running,
        94.0,
        "Writing HeadlessRecipe, manifest.json, and deterministic asset-bundle.zip",
    );

    let (manifest, zip_res) = {
        let out_dir = req.output_dir.clone();
        let rec = recipe.clone();
        let opts = req.options.clone();
        tokio::task::spawn_blocking(move || {
            finalize_recipe_manifest_and_zip(&out_dir, &asset_id, &asset_name, &rec, &opts)
        })
        .await
        .map_err(|err| T2aError::Export(format!("packaging task panicked: {err}")))??
    };

    let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
    export_out.warnings.extend(asset_ir.material_bake.user_warnings());
    let mut result = PipelineRunResult {
        job_id: req.job_id,
        asset_ir,
        canonical_glb_path: export_out.canonical_glb_path,
        engine_bundle_paths: export_out.engine_bundle_paths,
        manifest,
        zip_path: zip_res.zip_path,
        zip_sha256: zip_res.sha256,
        parity_report,
        contact_sheet_path,
        showcase_render_paths,
        blender_audit: export_out.blender_audit,
        recipe,
        gpu_adapter: bake_out.native_gpu,
        browser_gpu,
        warnings: export_out.warnings,
        duration_ms,
    };
    ensure_not_cancelled(cancel, "publish")?;
    stage.publish(&destination, &mut result, true)?;
    emitter.emit(
        JobStage::Completed,
        JobStatus::Completed,
        100.0,
        format!("Conversion completed in {:.1}s", duration_ms / 1000.0),
    );

    Ok(result)
}

async fn run_sandbox_stages(
    session: &mut SandboxSession,
    req: &PipelineRunRequest,
    entry_file: &str,
    renderer_mode: RendererMode,
    ref_dir: &Path,
    emitter: &EventEmitter,
) -> T2aResult<(ConditionedGeometryOutput, StreamingBakeOutput, Option<Box3Bounds>, Option<t2a_types::MotionClip>)> {
    let cancel = req.cancel_token.as_ref();
    let ref_bounds = if req.options.run_parity_qa {
        ensure_not_cancelled(cancel, "ref-capture")?;
        let cap_opts = CaptureViewsOptions {
            width: req.capture_width,
            height: req.capture_height,
            timeout_ms: 120_000,
            ..CaptureViewsOptions::default()
        };
        let captured = session.capture_live_views(ref_dir, &cap_opts).await?;
        Some(captured.asset_bounds)
    } else {
        None
    };

    ensure_not_cancelled(cancel, "extract")?;
    emitter.emit(
        JobStage::ExtractingSkeleton,
        JobStatus::Running,
        26.0,
        "Extracting raw scene geometry, displacement, and initial SkeletonIR",
    );

    let raw_scene = session
        .extract_raw_scene(&ExtractSceneOptions {
            crease_angle_deg: req.options.crease_angle_deg,
            surface_motion: req.options.surface_motion,
            timeout_ms: 120_000,
            ..ExtractSceneOptions::default()
        })
        .await?;

    ensure_not_cancelled(cancel, "condition")?;
    emitter.emit(
        JobStage::ConditioningClay,
        JobStatus::Running,
        35.0,
        "Conditioning clay topology, dual-UV atlas, MikkTSpace tangents, and 3-tier SkeletonIR",
    );

    let motion::PreparedScene { mut conditioned, per_material_resolutions, recording } =
        motion::condition(raw_scene, req.options.clone(), session.motion_info().await?).await?;

    let candidate_framing_bounds =
        ref_bounds.map(|b| normalize_bounds(&b, &conditioned.pivot_normalization));

    emitter.emit(
        JobStage::BakingMaterials,
        JobStatus::Running,
        45.0,
        "Streaming per-material AOVs to native wgpu BVH-AO/JFA/SSAA finalizer",
    );

    let bake_ctx = BakeStageContext {
        conditioned: &conditioned,
        options: &req.options,
        renderer_mode,
        source_code: &req.source_code,
        entry_file,
        output_dir: &req.output_dir,
        per_material_resolutions: &per_material_resolutions,
        cancel,
    };
    let bake_out = run_streaming_hybrid_bake(session, &bake_ctx, |idx, total, name| {
        let frac = (idx as f32 + 1.0) / (total.max(1) as f32);
        let pct = 45.0 + frac * 22.0;
        let stage = if idx + 1 == total {
            JobStage::DilatingJfa
        } else {
            JobStage::BakingMaterials
        };
        emitter.emit(
            stage,
            JobStatus::Running,
            pct,
            format!(
                "Finalizing material {}/{total} ({name}) via wgpu JFA + SSAA",
                idx + 1
            ),
        );
    })
    .await?;

    let clip = match recording {
        Some((info, source)) => motion::capture(session, info, &mut conditioned, &source, emitter, cancel).await?,
        None => None,
    };
    let (conditioned, bake_out, clip) =
        motion::surface::finish(conditioned, bake_out, clip, &req.output_dir).await?;
    Ok((conditioned, bake_out, candidate_framing_bounds, clip))
}
