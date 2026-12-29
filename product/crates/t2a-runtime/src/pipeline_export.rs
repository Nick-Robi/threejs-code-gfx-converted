use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use t2a_export::glb_merge::consolidate_scene;
use t2a_export::{
    build_and_write_manifest, discover_blender, discover_gltfpack, generate_lod_chain,
    optimize_glb_images_with_budget, pack_roblox_textures, pack_ue5_textures, pack_unity_textures,
    package_deterministic_zip, plan_export_partitions, qualifies_for_lods, run_blender_asset_audit,
    run_blender_quad_clay_bake, run_gltfpack_preset, write_canonical_glb_to_file,
    write_r3f_component_bundle, write_recipe_bundle, BlenderAuditRequest, BlenderBridgeConfig,
    BlenderQuadBakeRequest, BundleManifestInput, CanonicalGlbInput, GlbImageBudget,
    GltfpackOptions, LodChainRequest, ZipPackageResult,
};
use t2a_types::{
    AssetIr, BlenderAuditReport, ClayTopologyMode, ConditionedSubmeshData, ConversionOptions,
    EncodedMaterialTextures, EngineTarget, ExportBundleManifest, HeadlessRecipe, T2aError,
    T2aResult,
};

use crate::export_staging::{long_path_safe, run_blender_convert_staged, TempStageDir};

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

pub(crate) fn roblox_studs_flag(scale: f32) -> T2aResult<bool> {
    if (scale - 1.0).abs() <= 0.05 {
        Ok(false)
    } else if (scale - 1.0 / 0.28).abs() <= 0.0001 {
        Ok(true)
    } else {
        Err(T2aError::Validation(format!(
            "Blender Roblox export supports 1.0 or 3.5714 studs per metre, requested {scale}"
        )))
    }
}

pub(crate) fn prepare_r3f_glb(
    canonical: &Path,
    destination: &Path,
    optimized: Option<&Path>,
) -> T2aResult<()> {
    if optimized.is_none_or(|path| path != destination) {
        optimize_glb_images_with_budget(
            &long_path_safe(canonical),
            &long_path_safe(destination),
            GlbImageBudget::game_2048(),
        )?;
    }
    Ok(())
}

pub fn run_canonical_and_engine_exports(
    input: &ExportStageInput<'_>,
) -> T2aResult<ExportStageOutput> {
    export_with_motion(input, None)
}

pub(crate) fn export_with_motion(
    input: &ExportStageInput<'_>,
    motion: Option<&t2a_types::MotionClip>,
) -> T2aResult<ExportStageOutput> {
    let canonical_dir = input.output_dir.join("canonical");
    fs::create_dir_all(&canonical_dir)?;

    let merged = motion.is_none().then(|| consolidate_scene(
        &input.asset_ir.skeleton,
        input.submeshes,
        input.options.max_triangles_per_part,
    ));
    let (submeshes, skeleton) = match &merged {
        Some((parts, skeleton)) => (parts.as_slice(), skeleton),
        None => (input.submeshes, &input.asset_ir.skeleton),
    };

    let canonical_glb_path = canonical_dir.join("asset.glb");
    let glb = CanonicalGlbInput {
        asset_name: input.asset_name,
        submeshes,
        materials: input.materials,
        skeleton,
        generator: None,
        include_source_uv: true,
    };
    if let Some(clip) = motion {
        t2a_export::glb_writer::write_animated_glb_to_file(&glb, clip, &canonical_glb_path)?;
    } else {
        write_canonical_glb_to_file(&glb, &canonical_glb_path)?;
    }

    fs::write(
        canonical_dir.join("skeleton-ir.json"),
        serde_json::to_string_pretty(&input.asset_ir.skeleton)?,
    )?;
    fs::write(
        canonical_dir.join("asset-ir.json"),
        serde_json::to_string_pretty(input.asset_ir)?,
    )?;

    let mut warnings = Vec::new();
    if motion.is_some_and(|clip| clip.parts.values().any(|p| !p.colors.is_empty())) {
        warnings.push("Animated surface colors require glTF COLOR_0 morph support. Other importers may show the frozen colors. Camera-dependent effects are sampled from the source view.".into());
    }
    if motion.is_some() && input.options.targets.iter().any(|target| *target != EngineTarget::CanonicalGlb) {
        warnings.push("Animation is embedded in the canonical GLB. Engine presets may omit motion or require a playback controller.".into());
    }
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
            warnings
                .push("Quad clay mode requested without Blender; kept canonical mesh".to_string());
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
            submeshes,
            &presets_root.join("roblox"),
            t2a_export::ROBLOX_DEFAULT_MAX_RES,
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

    let stage_dir = TempStageDir::create("t2a-exp")?;
    let pre_jobs: Vec<_> = plan
        .gltfpack_jobs
        .iter()
        .filter(|j| !j.runs_after_blender)
        .collect();
    let needs_2048_cap = pre_jobs.iter().any(|j| {
        matches!(
            j.target,
            EngineTarget::Ue5 | EngineTarget::Unity | EngineTarget::Godot | EngineTarget::R3f
        )
    });
    let capped_2048_glb = if needs_2048_cap {
        let dst = stage_dir.dir.join("capped_2048.glb");
        // WHY(compat): gltfpack 1.3 rejects -tl without -tc/-tu, so `optimize_glb_images_with_budget` caps non-Web presets beforehand.
        optimize_glb_images_with_budget(
            &long_path_safe(&canonical_glb_path),
            &dst,
            GlbImageBudget::game_2048(),
        )?;
        Some(dst)
    } else {
        None
    };
    let needs_web_cap = pre_jobs.iter().any(|j| j.target == EngineTarget::Web);
    let capped_web_glb = if needs_web_cap {
        let dst = stage_dir.dir.join("capped_web.glb");
        optimize_glb_images_with_budget(
            &long_path_safe(&canonical_glb_path),
            &dst,
            GlbImageBudget::web_ktx2(),
        )?;
        Some(dst)
    } else {
        None
    };
    let needs_1024_cap = pre_jobs.iter().any(|j| j.target == EngineTarget::Roblox);
    let capped_1024_glb = if needs_1024_cap {
        let dst = stage_dir.dir.join("capped_1024.glb");
        optimize_glb_images_with_budget(
            &long_path_safe(&canonical_glb_path),
            &dst,
            GlbImageBudget::roblox_1024(),
        )?;
        Some(dst)
    } else {
        None
    };

    for job in pre_jobs {
        let src_glb = match job.target {
            EngineTarget::Ue5 | EngineTarget::Unity | EngineTarget::Godot | EngineTarget::R3f => {
                capped_2048_glb.as_deref().unwrap_or(&canonical_glb_path)
            }
            EngineTarget::Roblox => capped_1024_glb.as_deref().unwrap_or(&canonical_glb_path),
            EngineTarget::Web => capped_web_glb.as_deref().unwrap_or(&canonical_glb_path),
            EngineTarget::CanonicalGlb | EngineTarget::Usdz => &canonical_glb_path,
        };
        let res = run_gltfpack_preset(job.target, src_glb, &job.output_path, &gp_opts)?;
        if job.target == EngineTarget::Web {
            t2a_export::r3f_view_rim::write_web_material_runtime(&res.output_path)?;
        }
        engine_bundle_paths.insert(job.target, res.output_path);
    }

    if !plan.blender_targets.is_empty() && blender_path.is_some() {
        let roblox_studs = plan.blender_targets.contains(&EngineTarget::Roblox)
            && roblox_studs_flag(input.options.roblox_stud_scale)?;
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

    let roblox_src = presets_root.join("roblox").join("asset_roblox.glb");
    if input.options.targets.contains(&EngineTarget::Roblox)
        && blender_path.is_some()
        && roblox_src.is_file()
    {
        let rbx_opt_tmp = stage_dir.dir.join("roblox_1024.glb");
        optimize_glb_images_with_budget(
            &long_path_safe(&roblox_src),
            &rbx_opt_tmp,
            GlbImageBudget::roblox_1024(),
        )?;
        fs::copy(&rbx_opt_tmp, long_path_safe(&roblox_src))?;
    }

    for job in plan.gltfpack_jobs.iter().filter(|j| j.runs_after_blender) {
        if roblox_src.is_file() {
            let res = run_gltfpack_preset(job.target, &roblox_src, &job.output_path, &gp_opts)?;
            engine_bundle_paths.insert(job.target, res.output_path);
        }
    }

    if input.options.targets.contains(&EngineTarget::R3f) {
        let r3f_dir = presets_root.join("r3f");
        fs::create_dir_all(&r3f_dir)?;
        let r3f_glb = r3f_dir.join("asset_r3f.glb");
        prepare_r3f_glb(
            &canonical_glb_path,
            &r3f_glb,
            engine_bundle_paths.get(&EngineTarget::R3f).map(PathBuf::as_path),
        )?;
        let glb_bytes = fs::read(long_path_safe(&r3f_glb))?;
        let bundle =
            write_r3f_component_bundle(&glb_bytes, input.asset_name, &r3f_dir, "./asset_r3f.glb")?;
        engine_bundle_paths.insert(EngineTarget::R3f, bundle.tsx_path);
    }

    if input.options.generate_lods
        && gltfpack_path.is_some()
        && qualifies_for_lods(input.asset_ir.clay_mesh.total_triangles)
    {
        // WHY(invariant): `capped_2048_glb` already holds linear-light colour, so `generate_lod_chain` never re-decodes 8K PNGs.
        let lod_src = capped_2048_glb.clone().unwrap_or_else(|| long_path_safe(&canonical_glb_path));
        let lod_report = generate_lod_chain(&LodChainRequest {
            source_glb: &lod_src,
            out_dir: &long_path_safe(&presets_root.join("lods")),
            gltfpack: &gp_opts,
        })?;
        warnings.extend(lod_report.warnings);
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
            headless_recipe: if options.include_headless_recipe {
                "recipe.json".to_string()
            } else {
                String::new()
            },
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
