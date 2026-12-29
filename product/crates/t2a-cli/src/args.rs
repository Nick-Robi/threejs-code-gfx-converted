use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{Args, Parser, Subcommand};
use t2a_types::{ClayTopologyMode, EngineTarget, SsaaFactor, TextureResolution};

#[derive(Debug, Parser)]
#[command(
    name = "three2asset",
    version,
    about = "Three2Asset local-first Three.js / R3F / WebGPU+TSL code-to-asset compiler"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    #[command(about = "Draft or revise an editable Three.js concept and detailed model")]
    Design(crate::design::DesignArgs),
    #[command(about = "Run the zero-Blender Flagship v3 code-to-asset pipeline (GLB/VRM/NeDO/Turnaround)")]
    Flagship(Box<crate::flagship_cmd::FlagshipArgs>),
    #[command(about = "Launch the native Rust MCP JSON-RPC stdio server")]
    Mcp(crate::flagship_cmd::McpArgs),
    #[command(about = "Compose a calibrated 8-view turnaround PNG from rendered views")]
    Turnaround(crate::flagship_cmd::TurnaroundArgs),
    Convert(ConvertArgs),
    #[command(about = "Compile native WebGPU materials and components from a Three.js scene")]
    CompileMaterials(crate::native::NativeArgs),
    Probe(ProbeArgs),
    GoldSuite(GoldSuiteArgs),
    CorpusSuite(CorpusSuiteArgs),
    Serve(ServeArgs),
    EmitColabBatch(EmitColabBatchArgs),
    RenderGlb(RenderGlbArgs),
    VerifyGlb(VerifyGlbArgs),
}

#[derive(Debug, Args)]
pub struct ConvertArgs {
    pub input: PathBuf,
    #[arg(long, help = "Also generate live engine shaders and a component-preserving native GLB")]
    pub native_materials: bool,
    #[arg(long, alias = "out-dir")]
    pub out: PathBuf,
    #[arg(long, alias = "resolution", default_value_t = 2048)]
    pub res: u32,
    #[arg(long, default_value_t = 2)]
    pub ssaa: u8,
    #[arg(long, default_value = "canonical-glb,ue5,unity,godot,roblox,web,usdz")]
    pub targets: String,
    #[arg(long, default_value_t = false, conflicts_with = "no_ao")]
    pub bake_ao: bool,
    #[arg(long, default_value_t = false)]
    pub no_ao: bool,
    #[arg(long, default_value_t = 64)]
    pub ao_rays: u32,
    #[arg(long, default_value = "hard-surface")]
    pub clay_mode: String,
    #[arg(long)]
    pub quad_faces: Option<u32>,
    #[arg(long, default_value_t = 512.0)]
    pub texels_per_unit: f32,
    #[arg(long, default_value_t = 40.0)]
    pub crease_angle: f32,
    #[arg(long, default_value_t = 1337)]
    pub seed: i64,
    #[arg(long, default_value_t = 0.0)]
    pub freeze_time: f64,
    #[arg(long, help = "Sample animated WebGPU unlit colors as glTF vertex color morph targets")]
    pub surface_motion: bool,
    #[arg(long, default_value_t = 0)]
    pub freeze_frame: u32,
    #[arg(long, default_value_t = 3.5714)]
    pub roblox_stud_scale: f32,
    #[arg(long, default_value_t = 20000)]
    pub max_tris_per_part: u32,
    #[arg(long, default_value_t = false)]
    pub no_blender: bool,
    #[arg(long, default_value_t = false)]
    pub no_qa: bool,
    #[arg(long, default_value_t = 512)]
    pub capture_res: u32,
    #[arg(long)]
    pub hero_res: Option<u32>,
    #[arg(long, default_value_t = false)]
    pub lods: bool,
    #[arg(long, default_value_t = false)]
    pub strict: bool,
    #[arg(long, value_name = "DIR", help = "Serve DIR to the source as /local/<path>")]
    pub assets: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct ProbeArgs {
    #[arg(long, default_value_t = false)]
    pub json: bool,
    #[arg(long, default_value_t = 20000)]
    pub timeout_ms: u64,
}

#[derive(Debug, Args)]
pub struct GoldSuiteArgs {
    #[arg(long, alias = "out")]
    pub out_dir: PathBuf,
    #[arg(long, alias = "resolution", default_value_t = 1024)]
    pub res: u32,
    #[arg(long, default_value_t = 2)]
    pub ssaa: u8,
    #[arg(long)]
    pub fixtures: Option<String>,
    #[arg(long, default_value_t = false)]
    pub bake_ao: bool,
    #[arg(long, default_value_t = false)]
    pub no_blender: bool,
    #[arg(long, default_value_t = false)]
    pub strict: bool,
}

#[derive(Debug, Args)]
pub struct CorpusSuiteArgs {
    #[arg(long, alias = "out")]
    pub out_dir: PathBuf,
    #[arg(long, alias = "resolution", default_value_t = 1024)]
    pub res: u32,
    #[arg(long, default_value_t = 2)]
    pub ssaa: u8,
    #[arg(long, default_value = "canonical-glb,web,unity,godot,ue5,roblox")]
    pub targets: String,
    #[arg(long)]
    pub category: Option<String>,
    #[arg(long, default_value_t = false)]
    pub archetypes_only: bool,
    #[arg(long)]
    pub cases: Option<String>,
    #[arg(long, default_value_t = false, conflicts_with = "no_ao")]
    pub bake_ao: bool,
    #[arg(long, default_value_t = false)]
    pub no_ao: bool,
    #[arg(long, default_value_t = false)]
    pub no_blender: bool,
    #[arg(long, default_value_t = false)]
    pub strict: bool,
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,
    #[arg(long, default_value_t = 4170)]
    pub port: u16,
    #[arg(long, default_value = ".t2a-data")]
    pub data_dir: PathBuf,
    #[arg(long, default_value_t = false)]
    pub no_blender: bool,
}

#[derive(Debug, Args)]
pub struct EmitColabBatchArgs {
    #[arg(long, alias = "out-dir")]
    pub out: PathBuf,
    #[arg(long, default_value = "G4")]
    pub gpu: String,
    #[arg(long)]
    pub fixtures: Option<String>,
    #[arg(long, default_value_t = 2048)]
    pub res: u32,
    #[arg(long, default_value_t = 2)]
    pub ssaa: u8,
    #[arg(long, default_value_t = false)]
    pub bake_ao: bool,
    #[arg(long, default_value_t = 1800)]
    pub timeout: u32,
}

#[derive(Debug, Args)]
pub struct RenderGlbArgs {
    pub input: PathBuf,
    #[arg(long, alias = "out-dir")]
    pub out: PathBuf,
    #[arg(long, alias = "resolution", default_value_t = 2048)]
    pub res: u32,
}

#[derive(Debug, Args)]
pub struct VerifyGlbArgs {
    pub input: PathBuf,
    #[arg(long)]
    pub ref_dir: PathBuf,
    #[arg(long, alias = "out-dir")]
    pub out: PathBuf,
    #[arg(long, default_value = "web")]
    pub target: String,
    #[arg(long)]
    pub framing_json: Option<PathBuf>,
    #[arg(long, alias = "resolution")]
    pub capture_res: Option<u32>,
    #[arg(long, default_value_t = false)]
    pub strict: bool,
}

pub fn parse_resolution(val: u32) -> Result<TextureResolution> {
    TextureResolution::try_from(val).map_err(|msg| anyhow::anyhow!(msg))
}

pub fn parse_ssaa(val: u8) -> Result<SsaaFactor> {
    SsaaFactor::try_from(val).map_err(|msg| anyhow::anyhow!(msg))
}

pub fn parse_clay_mode(raw: &str) -> Result<ClayTopologyMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "hard-surface" | "hardsurface" => Ok(ClayTopologyMode::HardSurface),
        "manifold" => Ok(ClayTopologyMode::Manifold),
        "quad" => Ok(ClayTopologyMode::Quad),
        other => bail!("invalid --clay-mode '{other}'; expected hard-surface|manifold|quad"),
    }
}

pub fn parse_targets(csv: &str) -> Result<Vec<EngineTarget>> {
    let mut out = Vec::new();
    for raw in csv.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let target = match raw.to_ascii_lowercase().as_str() {
            "canonical-glb" | "canonical" | "glb" => EngineTarget::CanonicalGlb,
            "ue5" | "unreal" => EngineTarget::Ue5,
            "unity" => EngineTarget::Unity,
            "godot" => EngineTarget::Godot,
            "roblox" => EngineTarget::Roblox,
            "web" => EngineTarget::Web,
            "usdz" | "usd" => EngineTarget::Usdz,
            "r3f" | "tsx" => EngineTarget::R3f,
            other => bail!(
                "invalid target '{other}'; expected canonical-glb|ue5|unity|godot|roblox|web|usdz|r3f"
            ),
        };
        if !out.contains(&target) {
            out.push(target);
        }
    }
    if out.is_empty() {
        bail!("--targets must specify at least one target");
    }
    Ok(out)
}

pub fn parse_fixture_list(raw: Option<&str>) -> Vec<String> {
    raw.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

pub fn resolve_convert_bake_ao(args: &ConvertArgs) -> bool {
    // WHY(compat): `ConversionOptions` defaults `bake_ao` to true and recipe scripts pass `--no-ao` when disabling AO.
    !args.no_ao
}

pub fn resolve_corpus_bake_ao(args: &CorpusSuiteArgs) -> bool {
    !args.no_ao
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_ao_flag_matches_recipe_contract() {
        let def = Cli::try_parse_from(["three2asset", "convert", "a.js", "--out", "out"])
            .expect("default convert args");
        let Commands::Convert(a) = def.command else {
            panic!("expected convert")
        };
        assert!(resolve_convert_bake_ao(&a));

        let with_rays = Cli::try_parse_from(["three2asset", "convert", "a.js", "--out-dir", "out", "--ao-rays", "64"])
            .expect("recipe ao-rays args");
        let Commands::Convert(a) = with_rays.command else { panic!("expected convert") };
        assert!(resolve_convert_bake_ao(&a));
        assert_eq!(a.ao_rays, 64);

        let no_ao = Cli::try_parse_from(["three2asset", "convert", "a.js", "--out", "out", "--no-ao"])
            .expect("no-ao args");
        let Commands::Convert(a) = no_ao.command else { panic!("expected convert") };
        assert!(!resolve_convert_bake_ao(&a));

        let explicit = Cli::try_parse_from(["three2asset", "convert", "a.js", "--out", "out", "--bake-ao"])
            .expect("explicit bake-ao args");
        let Commands::Convert(a) = explicit.command else { panic!("expected convert") };
        assert!(resolve_convert_bake_ao(&a));

        assert!(Cli::try_parse_from(["three2asset", "convert", "a.js", "--out", "out", "--bake-ao", "--no-ao"]).is_err());
    }

    #[test]
    fn corpus_suite_cli_parses_all_flags() {
        let parsed = Cli::try_parse_from([
            "three2asset", "corpus-suite", "--out-dir", "out/corpus-suite", "--resolution", "1024",
            "--ssaa", "2", "--targets", "canonical-glb,web,unity,godot,ue5,roblox", "--category", "humanoids",
            "--archetypes-only", "--cases", "c1,c2", "--no-ao", "--no-blender", "--strict",
        ]).expect("parse corpus-suite args");
        let Commands::CorpusSuite(c) = parsed.command else { panic!("expected corpus-suite") };
        assert_eq!(c.res, 1024);
        assert_eq!(c.ssaa, 2);
        assert!(c.archetypes_only);
        assert!(c.no_blender);
        assert!(c.strict);
        assert!(!resolve_corpus_bake_ao(&c));
        assert_eq!(c.category.as_deref(), Some("humanoids"));
        assert_eq!(parse_fixture_list(c.cases.as_deref()), vec!["c1", "c2"]);
    }

    #[test]
    fn verify_glb_cli_parses_all_flags() {
        let parsed = Cli::try_parse_from([
            "three2asset", "verify-glb", "preset.glb", "--ref-dir", "qa-work/reference", "--out", "qa-verify/web",
            "--target", "roblox", "--framing-json", "qa-work/qa-framing.json", "--capture-res", "512", "--strict",
        ]).expect("parse verify-glb args");
        let Commands::VerifyGlb(v) = parsed.command else { panic!("expected verify-glb") };
        assert_eq!(v.input, PathBuf::from("preset.glb"));
        assert_eq!(v.ref_dir, PathBuf::from("qa-work/reference"));
        assert_eq!(v.out, PathBuf::from("qa-verify/web"));
        assert_eq!(v.target, "roblox");
        assert_eq!(v.capture_res, Some(512));
        assert!(v.strict);
    }
}
