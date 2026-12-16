use std::fs;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use clap::Args;
use serde_json::json;
use t2a_ir::flagship::{build_from_spec, interpret_flagship, FlagshipSpec};
use t2a_runtime::{
    compose_turnaround_from_dir, run_flagship_pipeline, FlagshipRunRequest,
    TurnaroundComposeRequest,
};
use t2a_server::mcp_stdio::run_mcp_stdio;
use t2a_server::ServerConfig;

use crate::args::{parse_resolution, parse_ssaa, parse_targets};

#[derive(Debug, Args)]
pub struct McpArgs {
    #[arg(long, default_value = ".t2a-data")]
    pub data_dir: PathBuf,
}

#[derive(Debug, Args)]
pub struct FlagshipArgs {
    #[arg(long)]
    pub prompt: Option<String>,
    #[arg(long)]
    pub spec_json: Option<PathBuf>,
    #[arg(long, alias = "out-dir", default_value = "out/flagship")]
    pub out: PathBuf,
    #[arg(long, default_value_t = false)]
    pub concept_only: bool,
    #[arg(long, alias = "resolution", default_value_t = 1024)]
    pub res: u32,
    #[arg(long, default_value_t = 1)]
    pub ssaa: u8,
    #[arg(long, default_value = "canonical-glb,web,unity,godot,ue5,roblox")]
    pub targets: String,
    #[arg(long, default_value_t = false)]
    pub no_vrm: bool,
    #[arg(long, default_value_t = false)]
    pub no_nedo: bool,
    #[arg(long, default_value_t = false)]
    pub no_turnaround: bool,
    #[arg(long, default_value_t = false)]
    pub no_physics_packs: bool,
    #[arg(long, default_value_t = false)]
    pub enable_blender: bool,
    #[arg(long, default_value_t = false)]
    pub bake_ao: bool,
    #[arg(long, default_value_t = false)]
    pub parity_qa: bool,
    #[arg(long, default_value_t = 512)]
    pub capture_res: u32,
    #[arg(long)]
    pub hair: Option<String>,
    #[arg(long)]
    pub top: Option<String>,
    #[arg(long)]
    pub bottom: Option<String>,
    #[arg(long)]
    pub footwear: Option<String>,
    #[arg(long)]
    pub outerwear: Option<String>,
    #[arg(long)]
    pub headwear: Option<String>,
    #[arg(long)]
    pub accessory: Option<String>,
    #[arg(long)]
    pub lighting: Option<String>,
    #[arg(long)]
    pub art_style: Option<String>,
    #[arg(long)]
    pub build: Option<String>,
    #[arg(long)]
    pub height_m: Option<f32>,
    #[arg(long)]
    pub head_ratio: Option<f32>,
    #[arg(long)]
    pub cloth_preset: Option<String>,
    #[arg(long)]
    pub primary_color: Option<String>,
    #[arg(long)]
    pub secondary_color: Option<String>,
    #[arg(long)]
    pub accent_color: Option<String>,
    #[arg(long)]
    pub hair_color: Option<String>,
    #[arg(long)]
    pub eye_color: Option<String>,
    #[arg(long)]
    pub skin_color: Option<String>,
    #[arg(long)]
    pub seed: Option<u32>,
    #[arg(long, default_value_t = false)]
    pub code_only: bool,
}

#[derive(Debug, Args)]
pub struct TurnaroundArgs {
    #[arg(long)]
    pub views_dir: PathBuf,
    #[arg(long, alias = "output")]
    pub out: PathBuf,
    #[arg(long, default_value_t = 168.0)]
    pub height_cm: f64,
    #[arg(long, default_value_t = 6.55)]
    pub head_ratio: f64,
    #[arg(long, default_value = "Three2Asset Calibrated Turnaround")]
    pub title: String,
    #[arg(long, default_value_t = 0)]
    pub triangles: u32,
    #[arg(long, default_value_t = 0)]
    pub bones: u32,
}

pub async fn run_mcp(args: McpArgs) -> Result<()> {
    let cfg = ServerConfig {
        host: "127.0.0.1".into(),
        port: 0,
        data_dir: args.data_dir,
        enable_blender: false,
        capture_width: 512,
        capture_height: 512,
    };
    run_mcp_stdio(cfg).await.map_err(|e| anyhow::anyhow!(e))
}

fn resolve_flagship_spec(args: &FlagshipArgs) -> Result<FlagshipSpec> {
    let mut spec = match (&args.spec_json, &args.prompt) {
        (Some(path), _) => {
            let raw = fs::read_to_string(path)
                .with_context(|| format!("failed reading --spec-json {}", path.display()))?;
            serde_json::from_str::<FlagshipSpec>(&raw)
                .with_context(|| format!("invalid FlagshipSpec JSON in {}", path.display()))?
        }
        (None, Some(prompt)) => interpret_flagship(prompt),
        (None, None) => bail!("provide either --prompt or --spec-json"),
    };
    let str_overrides: [(&Option<String>, &mut String); 17] = [
        (&args.hair, &mut spec.wardrobe.hair_style),
        (&args.top, &mut spec.wardrobe.top),
        (&args.bottom, &mut spec.wardrobe.bottom),
        (&args.footwear, &mut spec.wardrobe.footwear),
        (&args.outerwear, &mut spec.wardrobe.outerwear),
        (&args.headwear, &mut spec.wardrobe.headwear),
        (&args.accessory, &mut spec.wardrobe.accessory),
        (&args.lighting, &mut spec.shading.lighting_mood),
        (&args.art_style, &mut spec.art_style),
        (&args.build, &mut spec.build),
        (&args.cloth_preset, &mut spec.physics.cloth_preset),
        (&args.primary_color, &mut spec.palette.primary),
        (&args.secondary_color, &mut spec.palette.secondary),
        (&args.accent_color, &mut spec.palette.accent),
        (&args.hair_color, &mut spec.palette.hair),
        (&args.eye_color, &mut spec.palette.eye),
        (&args.skin_color, &mut spec.palette.skin),
    ];
    for (src, dst) in str_overrides {
        if let Some(val) = src {
            *dst = val.clone();
        }
    }
    if let Some(h) = args.height_m {
        spec.height = h.clamp(1.45, 2.10);
    }
    if let Some(r) = args.head_ratio {
        spec.head_ratio = r.clamp(5.5, 8.0);
    }
    if let Some(seed) = args.seed {
        spec.seed = seed;
    }
    spec.validate().map_err(|msg| anyhow::anyhow!(msg))?;
    Ok(spec)
}

pub async fn run_flagship(args: FlagshipArgs) -> Result<()> {
    let spec = resolve_flagship_spec(&args)?;
    if args.code_only {
        let design = build_from_spec(&spec).map_err(|msg| anyhow::anyhow!(msg))?;
        fs::create_dir_all(&args.out)
            .with_context(|| format!("failed creating {}", args.out.display()))?;
        let spec_path = args.out.join("spec.json");
        let concept_path = args.out.join("concept.js");
        let model_path = args.out.join("model.js");
        fs::write(&spec_path, serde_json::to_string_pretty(&design.spec)?)?;
        fs::write(&concept_path, &design.concept)?;
        fs::write(&model_path, &design.model)?;
        let out = json!({
            "codeOnly": true,
            "usedBlender": false,
            "detailed": !args.concept_only,
            "outDir": args.out,
            "specPath": spec_path,
            "conceptPath": concept_path,
            "modelPath": model_path,
            "category": design.spec.category,
            "preset": design.spec.preset,
            "artStyle": design.spec.art_style,
            "summary": design.summary,
            "spec": design.spec,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    let resolution = parse_resolution(args.res)?;
    let ssaa = parse_ssaa(args.ssaa)?;
    let targets = parse_targets(&args.targets)?;
    let req = FlagshipRunRequest {
        spec,
        detailed: !args.concept_only,
        out_dir: args.out,
        resolution,
        ssaa,
        targets,
        export_vrm: !args.no_vrm,
        export_physics_packs: !args.no_physics_packs,
        export_rigged_glb: true,
        run_nedo_drape: !args.no_nedo,
        render_turnaround: !args.no_turnaround,
        enable_blender: args.enable_blender,
        run_parity_qa: args.parity_qa,
        bake_ao: args.bake_ao,
        capture_res: args.capture_res,
    };
    let report = run_flagship_pipeline(req).await?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

pub fn run_turnaround(args: TurnaroundArgs) -> Result<()> {
    let req = TurnaroundComposeRequest {
        views_dir: args.views_dir,
        output_png: args.out,
        title: args.title,
        height_cm: args.height_cm,
        head_ratio: args.head_ratio,
        triangle_count: args.triangles,
        bone_count: args.bones,
        palette: Vec::new(),
    };
    let res = compose_turnaround_from_dir(&req)?;
    println!("{}", serde_json::to_string_pretty(&res)?);
    Ok(())
}
