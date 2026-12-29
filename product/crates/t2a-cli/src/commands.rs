use std::fs;

use anyhow::{Context, Result};
use t2a_ir::collect_imported_local_files;
use t2a_runtime::{
    probe_environment, render_corpus_suite_summary, render_glb_showcase, render_gold_suite_markdown,
    run_conversion_pipeline, run_corpus_suite, run_gold_suite, verify_glb_against_reference,
    ColabBatchScriptRequest, ColabOffloadAdapter, CorpusSuiteOptions, GoldSuiteOptions,
    PipelineRunRequest, VerifyGlbRequest,
};
use t2a_server::{serve, ServerConfig};
use t2a_types::{ConversionOptions, JobEvent};
use tokio::sync::broadcast;

use crate::args::{
    parse_clay_mode, parse_fixture_list, parse_resolution, parse_ssaa, parse_targets,
    resolve_convert_bake_ao, resolve_corpus_bake_ao, ConvertArgs, CorpusSuiteArgs,
    EmitColabBatchArgs, GoldSuiteArgs, ProbeArgs, RenderGlbArgs, ServeArgs, VerifyGlbArgs,
};

pub async fn run_convert(args: ConvertArgs) -> Result<()> {
    let source_code = fs::read_to_string(&args.input)
        .with_context(|| format!("failed to read input file '{}'", args.input.display()))?;
    let (entry_file, extra_files) = collect_imported_local_files(&args.input, &source_code);

    let bake_ao = resolve_convert_bake_ao(&args);
    let options = ConversionOptions {
        targets: parse_targets(&args.targets)?,
        clay_mode: parse_clay_mode(&args.clay_mode)?,
        resolution: parse_resolution(args.res)?,
        ssaa_factor: parse_ssaa(args.ssaa)?,
        texels_per_unit: args.texels_per_unit,
        crease_angle_deg: args.crease_angle,
        bake_ao,
        ao_ray_count: args.ao_rays,
        freeze_time_sec: args.freeze_time,
        freeze_frame_index: args.freeze_frame,
        seed: args.seed,
        roblox_stud_scale: args.roblox_stud_scale,
        max_triangles_per_part: args.max_tris_per_part,
        include_headless_recipe: true,
        run_parity_qa: !args.no_qa,
        quad_target_faces: args.quad_faces,
        generate_lods: args.lods,
        ..ConversionOptions::default()
    };

    let (tx, mut rx) = broadcast::channel::<JobEvent>(128);
    let progress_task = tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            eprintln!("[{:5.1}%] {:?}: {}", ev.progress_pct, ev.stage, ev.message);
        }
    });

    let mut req = PipelineRunRequest::new("cli-convert", source_code, entry_file, options, args.out);
    req.extra_files = extra_files;
    req.enable_blender = !args.no_blender;
    let cap_dim = args.capture_res.clamp(256, 2048);
    req.capture_width = cap_dim;
    req.capture_height = cap_dim;
    req.hero_render_res = args.hero_res;

    let res = run_conversion_pipeline(req, Some(tx)).await;
    let _ = progress_task.await;
    let output = res?;

    let summary = serde_json::json!({
        "assetId": output.asset_ir.asset_id,
        "assetName": output.asset_ir.name,
        "rendererMode": output.asset_ir.renderer_mode,
        "triangles": output.asset_ir.clay_mesh.total_triangles,
        "materials": output.asset_ir.material_bake.materials.len(),
        "canonicalGlb": output.canonical_glb_path,
        "bundleZip": output.zip_path,
        "bundleZipSha256": output.zip_sha256,
        "parityPassed": output.parity_report.as_ref().map(|p| p.passed),
        "flipMean": output.parity_report.as_ref().map(|p| p.aggregate.flip_mean),
        "silhouetteIoUMin": output.parity_report.as_ref().map(|p| p.aggregate.silhouette_iou_min),
        "worldNormalMeanDeg": output.parity_report.as_ref().map(|p| p.aggregate.world_normal_error_mean_deg),
        "showcaseRenders": output.showcase_render_paths,
        "warnings": output.warnings,
        "durationMs": output.duration_ms,
    });
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

pub async fn run_probe(args: ProbeArgs) -> Result<()> {
    let report = probe_environment(args.timeout_ms).await;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    println!("Three2Asset Environment Probe ({})", report.probed_at_iso);
    println!(
        "  Native wgpu GPU  : {} ({}, maxTex={})",
        report.native_gpu.device,
        report.native_gpu.renderer_string,
        report.native_gpu.max_texture_dimension_2d
    );
    match &report.browser_gpu {
        Some(bg) => println!(
            "  Chromium WebGPU  : webgpu={} webgl2={} ({})",
            bg.webgpu_available, bg.webgl2_available, bg.adapter.renderer_string
        ),
        None => println!(
            "  Chromium WebGPU  : unavailable ({})",
            report.browser_gpu_error.as_deref().unwrap_or("unknown")
        ),
    }
    println!(
        "  gltfpack 1.3     : {}",
        report
            .gltfpack_path
            .as_deref()
            .unwrap_or("not found")
    );
    println!(
        "  Blender 5.2 LTS  : {} ({})",
        report.blender_path.as_deref().unwrap_or("not found"),
        report.blender_version.as_deref().unwrap_or("n/a")
    );
    println!(
        "  Pure-Rust QA/Lap : qa={} laplacian={}",
        report.pure_rust_qa_available, report.pure_rust_laplacian_available
    );
    println!("  Ready Locally    : {}", report.ready_for_local_conversion);
    Ok(())
}

pub async fn run_gold_suite_cmd(args: GoldSuiteArgs) -> Result<()> {
    let list = parse_fixture_list(args.fixtures.as_deref());
    let opts = GoldSuiteOptions {
        out_dir: args.out_dir,
        resolution: parse_resolution(args.res)?,
        ssaa_factor: parse_ssaa(args.ssaa)?,
        fixture_ids: (!list.is_empty()).then_some(list),
        bake_ao: args.bake_ao,
        enable_blender: !args.no_blender,
        strict: args.strict,
    };
    let report = run_gold_suite(&opts).await?;
    println!("{}", render_gold_suite_markdown(&report));
    Ok(())
}

pub async fn run_corpus_suite_cmd(args: CorpusSuiteArgs) -> Result<()> {
    let bake_ao = resolve_corpus_bake_ao(&args);
    let case_list = parse_fixture_list(args.cases.as_deref());
    let opts = CorpusSuiteOptions {
        out_dir: args.out_dir,
        resolution: parse_resolution(args.res)?,
        ssaa_factor: parse_ssaa(args.ssaa)?,
        targets: parse_targets(&args.targets)?,
        category: args.category.filter(|c| !c.trim().is_empty()),
        archetypes_only: args.archetypes_only,
        case_ids: (!case_list.is_empty()).then_some(case_list),
        bake_ao,
        enable_blender: !args.no_blender,
        strict: args.strict,
    };
    let report = run_corpus_suite(&opts).await?;
    println!("{}", render_corpus_suite_summary(&report));
    Ok(())
}

pub async fn run_render_glb(args: RenderGlbArgs) -> Result<()> {
    let written = render_glb_showcase(&args.input, &args.out, args.res, None).await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "input": args.input,
            "resolution": args.res,
            "showcaseRenders": written,
        }))?
    );
    Ok(())
}

pub async fn run_verify_glb(args: VerifyGlbArgs) -> Result<()> {
    let targets = parse_targets(&args.target)?;
    let target = targets[0];
    let strict = args.strict;
    let res = verify_glb_against_reference(VerifyGlbRequest {
        input_glb: args.input,
        ref_dir: args.ref_dir,
        out_dir: args.out,
        target,
        framing_json: args.framing_json,
        capture_res: args.capture_res,
    })
    .await?;
    let flip_p95 = res
        .report
        .views
        .iter()
        .map(|v| v.flip_p95)
        .fold(0.0_f64, f64::max);
    let summary = serde_json::json!({
        "passed": res.report.passed,
        "target": res.report.target,
        "flipMean": res.report.aggregate.flip_mean,
        "flipP95": flip_p95,
        "silhouetteIoUMin": res.report.aggregate.silhouette_iou_min,
        "worldNormalMeanDeg": res.report.aggregate.world_normal_error_mean_deg,
        "worldNormalP95Deg": res.report.aggregate.world_normal_error_p95_deg,
        "albedoDeltaE00Mean": res.report.aggregate.albedo_delta_e00_mean,
        "albedoDeltaE00P95": res.report.aggregate.albedo_delta_e00_p95,
        "failedViews": res.failed_views,
        "reportPath": res.report_path,
        "contactSheetPath": res.contact_sheet_path,
    });
    println!("{}", serde_json::to_string_pretty(&summary)?);
    if strict && !res.report.passed {
        anyhow::bail!(
            "verify-glb failed strict parity for {:?}: {:?}",
            res.report.target,
            res.report.failed_reasons
        );
    }
    Ok(())
}

pub async fn run_serve(args: ServeArgs) -> Result<()> {
    let cfg = ServerConfig {
        host: args.host,
        port: args.port,
        data_dir: args.data_dir,
        enable_blender: !args.no_blender,
        ..ServerConfig::default()
    };
    serve(cfg).await?;
    Ok(())
}

pub fn run_emit_colab_batch(args: EmitColabBatchArgs) -> Result<()> {
    let adapter = ColabOffloadAdapter::default();
    let req = ColabBatchScriptRequest {
        gpu: args.gpu,
        fixtures: parse_fixture_list(args.fixtures.as_deref()),
        resolution: Some(parse_resolution(args.res)?),
        ssaa_factor: Some(parse_ssaa(args.ssaa)?),
        bake_ao: args.bake_ao,
        timeout_sec: Some(args.timeout),
    };
    let (out, ps1, py) = adapter.write_batch_bundle(&args.out, &req)?;
    println!("Emitted Colab offload bundle for GPU {} (est. {:.1} CU/hr):", out.gpu, out.estimated_cu_per_hour);
    println!("  PowerShell : {}", ps1.display());
    println!("  Python     : {}", py.display());
    println!("  Command    : {}", out.command);
    Ok(())
}
