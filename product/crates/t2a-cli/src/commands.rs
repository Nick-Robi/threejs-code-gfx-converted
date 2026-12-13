use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use t2a_ir::analyze_code_capabilities;
use t2a_runtime::{
    probe_environment, render_gold_suite_markdown, run_conversion_pipeline, run_gold_suite,
    ColabBatchScriptRequest, ColabOffloadAdapter, GoldSuiteOptions, PipelineRunRequest,
};
use t2a_server::{serve, ServerConfig};
use t2a_types::{ConversionOptions, JobEvent};
use tokio::sync::broadcast;

use crate::args::{
    parse_clay_mode, parse_fixture_list, parse_resolution, parse_ssaa, parse_targets,
    resolve_convert_bake_ao, ConvertArgs, EmitColabBatchArgs, GoldSuiteArgs, ProbeArgs, ServeArgs,
};

fn resolve_local_import_file(base_dir: &Path, spec: &str) -> Option<PathBuf> {
    let raw = base_dir.join(spec);
    if raw.is_file() {
        return fs::canonicalize(&raw).ok();
    }
    for ext in ["ts", "tsx", "js", "jsx", "mjs"] {
        let mut os = raw.as_os_str().to_os_string();
        os.push(".");
        os.push(ext);
        let cand = PathBuf::from(os);
        if cand.is_file() {
            return fs::canonicalize(&cand).ok();
        }
    }
    for idx in ["index.ts", "index.tsx", "index.js", "index.jsx", "index.mjs"] {
        let cand = raw.join(idx);
        if cand.is_file() {
            return fs::canonicalize(&cand).ok();
        }
    }
    None
}

fn common_ancestor_dir(paths: &[PathBuf]) -> Option<PathBuf> {
    let first_parent = paths.first()?.parent()?;
    let mut prefix: Vec<Component<'_>> = first_parent.components().collect();
    for p in &paths[1..] {
        let comps: Vec<Component<'_>> = p.parent()?.components().collect();
        let common = prefix
            .iter()
            .zip(comps.iter())
            .take_while(|(a, b)| a == b)
            .count();
        prefix.truncate(common);
    }
    if prefix.is_empty() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in prefix {
        out.push(c.as_os_str());
    }
    Some(out)
}

fn path_to_posix_rel(path: &Path, root: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let segs: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if segs.is_empty() {
        None
    } else {
        Some(segs.join("/"))
    }
}

fn collect_imported_local_files(
    entry_path: &Path,
    source_code: &str,
) -> (String, BTreeMap<String, String>) {
    let fallback_name = entry_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("entry.js")
        .to_string();
    let Ok(entry_canon) = fs::canonicalize(entry_path) else {
        return (fallback_name, BTreeMap::new());
    };
    // WHY(invariant): Walk only imports from `analyze_code_capabilities` so unrelated sibling files never break transpilation.
    let mut visited: HashSet<PathBuf> = HashSet::from([entry_canon.clone()]);
    let mut collected: Vec<(PathBuf, String)> = Vec::new();
    let mut queue: VecDeque<(PathBuf, String)> =
        VecDeque::from([(entry_canon.clone(), source_code.to_string())]);

    while let Some((cur_path, cur_src)) = queue.pop_front() {
        let name_hint = cur_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("module.tsx");
        let Ok(analysis) = analyze_code_capabilities(&cur_src, name_hint) else {
            continue;
        };
        let Some(base_dir) = cur_path.parent() else {
            continue;
        };
        for spec in analysis.imports {
            if !spec.starts_with("./") && !spec.starts_with("../") {
                continue;
            }
            if collected.len() >= 64 {
                break;
            }
            let Some(resolved) = resolve_local_import_file(base_dir, &spec) else {
                continue;
            };
            if !visited.insert(resolved.clone()) {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&resolved) {
                collected.push((resolved.clone(), text.clone()));
                queue.push_back((resolved, text));
            }
        }
    }

    if collected.is_empty() {
        return (fallback_name, BTreeMap::new());
    }
    let mut all_paths = Vec::with_capacity(collected.len() + 1);
    all_paths.push(entry_canon.clone());
    for (p, _) in &collected {
        all_paths.push(p.clone());
    }
    let Some(root) = common_ancestor_dir(&all_paths) else {
        return (fallback_name, BTreeMap::new());
    };
    let entry_rel = path_to_posix_rel(&entry_canon, &root).unwrap_or(fallback_name);
    let mut extra_files = BTreeMap::new();
    for (p, text) in collected {
        if let Some(rel) = path_to_posix_rel(&p, &root) {
            extra_files.insert(rel, text);
        }
    }
    (entry_rel, extra_files)
}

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
