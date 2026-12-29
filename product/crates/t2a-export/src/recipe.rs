use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use t2a_ir::{
    hash_headless_recipe, hash_source_code, sanitize_entry_file_name, validate_headless_recipe,
    RecipeHashInput,
};
use t2a_types::{
    ClayTopologyMode, ConversionOptions, EngineTarget, HeadlessRecipe, RendererMode,
    SourceInputKind, T2aError, T2aResult, COMPILER_VERSION, SCHEMA_VERSION, THREE_VERSION,
};

#[derive(Debug, Clone)]
pub struct RecipeBuildInput {
    pub source_code: String,
    pub entry_file: String,
    pub source_kind: SourceInputKind,
    pub renderer_mode: RendererMode,
    pub options: ConversionOptions,
    pub created_at_iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeBundlePaths {
    pub recipe_json: PathBuf,
    pub reproduce_ps1: PathBuf,
    pub reproduce_sh: PathBuf,
}

fn target_cli_name(target: EngineTarget) -> &'static str {
    match target {
        EngineTarget::CanonicalGlb => "canonical-glb",
        EngineTarget::Ue5 => "ue5",
        EngineTarget::Unity => "unity",
        EngineTarget::Godot => "godot",
        EngineTarget::Roblox => "roblox",
        EngineTarget::Web => "web",
        EngineTarget::Usdz => "usdz",
        EngineTarget::R3f => "r3f",
    }
}

fn clay_mode_cli_name(mode: ClayTopologyMode) -> &'static str {
    match mode {
        ClayTopologyMode::HardSurface => "hard-surface",
        ClayTopologyMode::Manifold => "manifold",
        ClayTopologyMode::Quad => "quad",
    }
}

fn format_cli_args(entry_file: &str, opts: &ConversionOptions) -> Vec<String> {
    let targets_csv: Vec<&str> = opts.targets.iter().map(|t| target_cli_name(*t)).collect();
    let mut args = vec![
        "convert".to_string(),
        entry_file.to_string(),
        "--targets".to_string(),
        targets_csv.join(","),
        "--clay-mode".to_string(),
        clay_mode_cli_name(opts.clay_mode).to_string(),
        "--resolution".to_string(),
        opts.resolution.pixels().to_string(),
        "--ssaa".to_string(),
        opts.ssaa_factor.multiplier().to_string(),
        "--texels-per-unit".to_string(),
        format!("{}", opts.texels_per_unit),
        "--crease-angle".to_string(),
        format!("{}", opts.crease_angle_deg),
        "--seed".to_string(),
        opts.seed.to_string(),
        "--freeze-time".to_string(),
        format!("{}", opts.freeze_time_sec),
        "--freeze-frame".to_string(),
        opts.freeze_frame_index.to_string(),
        "--roblox-stud-scale".to_string(),
        format!("{}", opts.roblox_stud_scale),
        "--max-tris-per-part".to_string(),
        opts.max_triangles_per_part.to_string(),
    ];
    if opts.bake_ao {
        args.push("--ao-rays".to_string());
        args.push(opts.ao_ray_count.to_string());
    } else {
        args.push("--no-ao".to_string());
    }
    if let Some(quad_faces) = opts.quad_target_faces {
        args.push("--quad-faces".to_string());
        args.push(quad_faces.to_string());
    }
    if !opts.run_parity_qa {
        args.push("--no-qa".to_string());
    }
    if opts.surface_motion {
        args.push("--surface-motion".to_string());
    }
    if opts.generate_lods {
        args.push("--lods".to_string());
    }
    args
}

fn posix_quote(arg: &str) -> String {
    if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ',' | ':'))
    {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

fn powershell_quote(arg: &str) -> String {
    if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ',' | ':'))
    {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "''"))
    }
}

pub fn build_cli_command(entry_file: &str, opts: &ConversionOptions) -> String {
    let mut parts = vec!["three2asset".to_string()];
    parts.extend(format_cli_args(entry_file, opts).into_iter().map(|a| posix_quote(&a)));
    parts.push("--out-dir ./out".to_string());
    parts.join(" ")
}

fn render_recipe_module(
    entry_file: &str,
    source_hash: &str,
    recipe_hash: &str,
    opts: &ConversionOptions,
) -> T2aResult<String> {
    let opts_json = serde_json::to_string_pretty(opts)?;
    let entry_json = serde_json::to_string(entry_file)?;
    Ok(format!(
        "export const THREE2ASSET_RECIPE = Object.freeze({{\n  schemaVersion: \"{SCHEMA_VERSION}\",\n  entryFile: {entry_json},\n  sourceHash: \"{source_hash}\",\n  recipeHash: \"{recipe_hash}\",\n  threeVersion: \"{THREE_VERSION}\",\n  compilerVersion: \"{COMPILER_VERSION}\",\n  options: {opts_json}\n}});\nexport default THREE2ASSET_RECIPE;\n"
    ))
}

pub fn build_headless_recipe(input: &RecipeBuildInput) -> T2aResult<HeadlessRecipe> {
    let entry_file = sanitize_entry_file_name(Some(&input.entry_file));
    let source_hash = hash_source_code(&input.source_code, &entry_file)?;
    let hash_input = RecipeHashInput {
        source_hash: source_hash.clone(),
        entry_file: entry_file.clone(),
        source_kind: input.source_kind,
        renderer_mode: input.renderer_mode,
        freeze_time_sec: input.options.freeze_time_sec,
        freeze_frame_index: input.options.freeze_frame_index,
        seed: input.options.seed,
        options: input.options.clone(),
        three_version: THREE_VERSION.to_string(),
        compiler_version: COMPILER_VERSION.to_string(),
    };
    let recipe_hash = hash_headless_recipe(&hash_input)?;
    let cli_command = build_cli_command(&entry_file, &input.options);
    let script_module_source =
        render_recipe_module(&entry_file, &source_hash, &recipe_hash, &input.options)?;
    let created_at_iso = input
        .created_at_iso
        .clone()
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    let recipe = HeadlessRecipe {
        schema_version: SCHEMA_VERSION.to_string(),
        recipe_hash,
        source_hash,
        entry_file,
        source_kind: input.source_kind,
        renderer_mode: input.renderer_mode,
        freeze_time_sec: input.options.freeze_time_sec,
        freeze_frame_index: input.options.freeze_frame_index,
        seed: input.options.seed,
        options: input.options.clone(),
        cli_command,
        script_module_source,
        three_version: THREE_VERSION.to_string(),
        compiler_version: COMPILER_VERSION.to_string(),
        created_at_iso,
    };
    let check = validate_headless_recipe(&recipe);
    if !check.ok {
        return Err(T2aError::Validation(format!(
            "generated HeadlessRecipe failed validation: {}",
            check.issues.join("; ")
        )));
    }
    Ok(recipe)
}

pub fn render_reproduce_ps1(recipe: &HeadlessRecipe) -> String {
    let args = format_cli_args(&recipe.entry_file, &recipe.options);
    let tail_args: Vec<String> = args
        .iter()
        .skip(2)
        .map(|a| powershell_quote(a))
        .collect();
    let entry_q = format!("'{}'", recipe.entry_file.replace('\'', "''"));
    format!(
        "param(\n    [string]$InputFile = {entry_q},\n    [string]$OutDir = './out'\n)\n$ErrorActionPreference = 'Stop'\n$env:T2A_SEED = '{}'\n$env:T2A_FREEZE_TIME_SEC = '{}'\n$env:T2A_RECIPE_HASH = '{}'\n& three2asset convert $InputFile --out-dir $OutDir {}\nif ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}\n",
        recipe.seed,
        recipe.freeze_time_sec,
        recipe.recipe_hash,
        tail_args.join(" ")
    )
}

pub fn render_reproduce_sh(recipe: &HeadlessRecipe) -> String {
    let args = format_cli_args(&recipe.entry_file, &recipe.options);
    let tail_args: Vec<String> = args.iter().skip(2).map(|a| posix_quote(a)).collect();
    let entry_q = posix_quote(&recipe.entry_file);
    format!(
        "#!/usr/bin/env sh\nset -eu\nINPUT_FILE=\"${{1:-{entry_q}}}\"\nOUT_DIR=\"${{2:-./out}}\"\nexport T2A_SEED='{}'\nexport T2A_FREEZE_TIME_SEC='{}'\nexport T2A_RECIPE_HASH='{}'\nexec three2asset convert \"$INPUT_FILE\" --out-dir \"$OUT_DIR\" {}\n",
        recipe.seed,
        recipe.freeze_time_sec,
        recipe.recipe_hash,
        tail_args.join(" ")
    )
}

pub fn write_recipe_bundle(out_dir: &Path, recipe: &HeadlessRecipe) -> T2aResult<RecipeBundlePaths> {
    fs::create_dir_all(out_dir)?;
    let recipe_json = out_dir.join("recipe.json");
    let reproduce_ps1 = out_dir.join("reproduce.ps1");
    let reproduce_sh = out_dir.join("reproduce.sh");
    fs::write(&recipe_json, serde_json::to_string_pretty(recipe)?)?;
    fs::write(&reproduce_ps1, render_reproduce_ps1(recipe))?;
    fs::write(&reproduce_sh, render_reproduce_sh(recipe))?;
    Ok(RecipeBundlePaths {
        recipe_json,
        reproduce_ps1,
        reproduce_sh,
    })
}
