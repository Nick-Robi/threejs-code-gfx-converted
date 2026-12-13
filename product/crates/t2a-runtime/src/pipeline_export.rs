use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use t2a_export::{
    build_and_write_manifest, discover_blender, discover_gltfpack, pack_roblox_textures,
    pack_ue5_textures, pack_unity_textures, package_deterministic_zip, plan_export_partitions,
    run_blender_asset_audit, run_blender_convert_engines, run_blender_quad_clay_bake,
    run_gltfpack_preset, write_canonical_glb_to_file, write_r3f_component_bundle,
    write_recipe_bundle, BlenderAuditRequest, BlenderBridgeConfig, BlenderConvertRequest,
    BlenderQuadBakeRequest, BundleManifestInput, CanonicalGlbInput, GltfpackOptions,
    ZipPackageResult, ROBLOX_DEFAULT_MAX_RES,
};
use t2a_types::{
    AssetIr, BlenderAuditReport, ClayTopologyMode, ConditionedSubmeshData, ConversionOptions,
    EncodedMaterialTextures, EngineTarget, ExportBundleManifest, HeadlessRecipe, T2aError,
    T2aResult,
};

static STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

fn long_path_safe(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if raw.len() >= 240 && !raw.starts_with(r"\\?\") {
            return PathBuf::from(format!(r"\\?\{}", raw.replace('/', "\\")));
        }
    }
    path.to_path_buf()
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> T2aResult<()> {
    let safe_dst = long_path_safe(dst);
    fs::create_dir_all(&safe_dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            let safe_target = long_path_safe(&dst_path);
            if let Some(parent) = safe_target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src_path, &safe_target)?;
        }
    }
    Ok(())
}

fn run_blender_convert_staged(
    bridge_cfg: &BlenderBridgeConfig,
    canonical_glb_path: &Path,
    presets_root: &Path,
    targets: &[EngineTarget],
    roblox_studs: bool,
) -> T2aResult<()> {
    // WHY(platform): Pixar OpenUSD inside Blender on Windows fails MAX_PATH (>260 chars) on deep output dirs.
    let needs_staging = cfg!(windows) && presets_root.as_os_str().len() > 120;
    if !needs_staging {
        return run_blender_convert_engines(
            bridge_cfg,
            &BlenderConvertRequest {
                input_glb: canonical_glb_path.to_path_buf(),
                out_dir: presets_root.to_path_buf(),
                targets: targets.to_vec(),
                roblox_studs,
                roblox_max_res: ROBLOX_DEFAULT_MAX_RES,
            },
        )
        .map(|_| ());
    }
    let stage = std::env::temp_dir().join(format!(
        "t2a-bl-{}-{}",
        std::process::id(),
        STAGE_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let stage_in = stage.join("in.glb");
    let stage_out = stage.join("out");
    fs::create_dir_all(&stage_out)?;
    fs::copy(long_path_safe(canonical_glb_path), &stage_in)?;
    let res = run_blender_convert_engines(
        bridge_cfg,
        &BlenderConvertRequest {
            input_glb: stage_in,
            out_dir: stage_out.clone(),
            targets: targets.to_vec(),
            roblox_studs,
            roblox_max_res: ROBLOX_DEFAULT_MAX_RES,
        },
    );
    let copy_res = match res {
        Ok(_) => copy_dir_recursive(&stage_out, presets_root),
        Err(err) => Err(err),
    };
    let _ = fs::remove_dir_all(&stage);
    copy_res
}

pub struct ExportStageInput<'a> {
    pub asset_name: &'a str,
    pub output_dir: &'a Path,
    pub options: &'a ConversionOptions,
    pub submeshes: &'a [ConditionedSubmeshData],
    pub materials: &'a [EncodedMaterialTextures],
    pub asset_ir: &'a AssetIr,
    pub enable_blender: bool,
}

pub struct ExportStageOutput {
    pub canonical_glb_path: PathBuf,
    pub engine_bundle_paths: BTreeMap<EngineTarget, PathBuf>,
    pub blender_audit: Option<BlenderAuditReport>,
    pub warnings: Vec<String>,
}

pub fn run_canonical_and_engine_exports(
    input: &ExportStageInput<'_>,
) -> T2aResult<ExportStageOutput> {
    let canonical_dir = input.output_dir.join("canonical");
    fs::create_dir_all(&canonical_dir)?;

    let canonical_glb_path = canonical_dir.join("asset.glb");
    write_canonical_glb_to_file(
        &CanonicalGlbInput {
            asset_name: input.asset_name,
            submeshes: input.submeshes,
            materials: input.materials,
            skeleton: &input.asset_ir.skeleton,
            generator: None,
            include_source_uv: true,
        },
        &canonical_glb_path,
    )?;

    fs::write(
        canonical_dir.join("skeleton-ir.json"),
        serde_json::to_string_pretty(&input.asset_ir.skeleton)?,
    )?;
    fs::write(
        canonical_dir.join("asset-ir.json"),
        serde_json::to_string_pretty(input.asset_ir)?,
    )?;

    let mut warnings = Vec::new();
    let mut engine_bundle_paths = BTreeMap::new();
    engine_bundle_paths.insert(EngineTarget::CanonicalGlb, canonical_glb_path.clone());

    let gltfpack_path = discover_gltfpack(None);
    let blender_path = if input.enable_blender {
        discover_blender(None)
    } else {
        None
    };

    if input.enable_blender && blender_path.is_none() {
        warnings.push(
            "Blender 5.2 not detected; skipping Blender FBX/USDZ/Quad export passes".to_string(),
        );
    }
    if gltfpack_path.is_none() {
        warnings.push("gltfpack 1.3 not detected; skipping meshopt preset packs".to_string());
    }

    let bridge_cfg = BlenderBridgeConfig {
        blender_path: blender_path.clone(),
        workers_dir: None,
        gltfpack_path: gltfpack_path.clone(),
    };

    if input.options.clay_mode == ClayTopologyMode::Quad {
        if blender_path.is_some() {
            let quad_req = BlenderQuadBakeRequest {
                input_path: canonical_glb_path.clone(),
                out_dir: canonical_dir.join("quad-clay"),
                target_faces: input.options.quad_target_faces.unwrap_or(10_000),
                resolution: input.options.resolution.pixels().min(2048),
                samples: 16,
                margin_px: 8,
                extrusion: 0.0,
                device: "AUTO".to_string(),
            };
            run_blender_quad_clay_bake(&bridge_cfg, &quad_req)?;
        } else {
            warnings.push("Quad clay mode requested without Blender; kept canonical mesh".to_string());
        }
    }

    let presets_root = input.output_dir.join("presets");
    if input.options.targets.contains(&EngineTarget::Ue5) {
        pack_ue5_textures(input.materials, &presets_root.join("ue5"))?;
    }
    if input.options.targets.contains(&EngineTarget::Unity) {
        pack_unity_textures(input.materials, &presets_root.join("unity"))?;
    }
    if input.options.targets.contains(&EngineTarget::Roblox) {
        pack_roblox_textures(
            input.materials,
            input.submeshes,
            &presets_root.join("roblox"),
            ROBLOX_DEFAULT_MAX_RES,
        )?;
    }

    let plan = plan_export_partitions(
        &input.options.targets,
        &presets_root,
        blender_path.is_some(),
        gltfpack_path.is_some(),
    );

    let gp_opts = GltfpackOptions {
        binary_path: gltfpack_path.clone(),
        unity_meshopt_package: false,
        web_max_texture_size: Some(2048),
        extra_args: Vec::new(),
    };

    for job in plan.gltfpack_jobs.iter().filter(|j| !j.runs_after_blender) {
        let res = run_gltfpack_preset(job.target, &canonical_glb_path, &job.output_path, &gp_opts)?;
        engine_bundle_paths.insert(job.target, res.output_path);
    }

    if !plan.blender_targets.is_empty() && blender_path.is_some() {
        let roblox_studs = (input.options.roblox_stud_scale - 1.0).abs() > 0.05;
        run_blender_convert_staged(
            &bridge_cfg,
            &canonical_glb_path,
            &presets_root,
            &plan.blender_targets,
            roblox_studs,
        )?;
        for (target, expected_paths) in &plan.blender_expected_outputs {
            if let Some(first_existing) = expected_paths.iter().find(|p| p.is_file()) {
                engine_bundle_paths.insert(*target, first_existing.clone());
            }
        }
    }

    for job in plan.gltfpack_jobs.iter().filter(|j| j.runs_after_blender) {
        let roblox_src = presets_root.join("roblox").join("asset_roblox.glb");
        if roblox_src.is_file() {
            let res = run_gltfpack_preset(job.target, &roblox_src, &job.output_path, &gp_opts)?;
            engine_bundle_paths.insert(job.target, res.output_path);
        }
    }

    if input.options.targets.contains(&EngineTarget::R3f) {
        let r3f_dir = presets_root.join("r3f");
        fs::create_dir_all(&r3f_dir)?;
        let r3f_glb = r3f_dir.join("asset_r3f.glb");
        if !r3f_glb.is_file() {
            fs::copy(long_path_safe(&canonical_glb_path), long_path_safe(&r3f_glb))?;
        }
        let glb_bytes = fs::read(long_path_safe(&r3f_glb))?;
        let bundle = write_r3f_component_bundle(&glb_bytes, input.asset_name, &r3f_dir, "./asset_r3f.glb")?;
        engine_bundle_paths.insert(EngineTarget::R3f, bundle.tsx_path);
    }

    let blender_audit = if input.enable_blender && blender_path.is_some() {
        let audit_json_path = canonical_dir.join("blender-audit.json");
        let mut audit_req = BlenderAuditRequest::for_game(canonical_glb_path.clone());
        audit_req.out_json = Some(audit_json_path.clone());
        match run_blender_asset_audit(&bridge_cfg, &audit_req) {
            Ok(report) => {
                if !report.pass {
                    warnings.push(format!(
                        "Blender asset audit reported {} defect(s): {:?}",
                        report.hard_cap_defects.len() + report.errors.len(),
                        report.hard_cap_defects
                    ));
                }
                Some(report)
            }
            Err(err) => {
                warnings.push(format!("Blender asset audit skipped/failed: {err}"));
                None
            }
        }
    } else {
        None
    };

    Ok(ExportStageOutput {
        canonical_glb_path,
        engine_bundle_paths,
        blender_audit,
        warnings,
    })
}

pub fn finalize_recipe_manifest_and_zip(
    output_dir: &Path,
    asset_id: &str,
    asset_name: &str,
    recipe: &HeadlessRecipe,
    options: &ConversionOptions,
) -> T2aResult<(ExportBundleManifest, ZipPackageResult)> {
    if options.include_headless_recipe {
        write_recipe_bundle(output_dir, recipe)?;
    }

    let manifest = build_and_write_manifest(
        output_dir,
        &BundleManifestInput {
            asset_id: asset_id.to_string(),
            asset_name: asset_name.to_string(),
            source_hash: recipe.source_hash.clone(),
            recipe_hash: recipe.recipe_hash.clone(),
            targets: options.targets.clone(),
            created_at_iso: recipe.created_at_iso.clone(),
            canonical_glb: "canonical/asset.glb".to_string(),
            headless_recipe: "recipe.json".to_string(),
        },
    )?;

    let zip_path = output_dir.join("asset-bundle.zip");
    let zip_res = package_deterministic_zip(output_dir, &zip_path)?;
    if zip_res.byte_length == 0 {
        return Err(T2aError::Export(
            "generated deterministic asset-bundle.zip is empty".to_string(),
        ));
    }
    Ok((manifest, zip_res))
}
