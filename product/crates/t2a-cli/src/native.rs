use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use clap::Args;
use serde_json::{json, Value};
use t2a_ir::collect_imported_local_files;
use t2a_runtime::PipelineRunRequest;
use t2a_types::ConversionOptions;

#[derive(Args, Debug)]
pub struct NativeArgs {
    input: PathBuf,
    #[arg(long)]
    out: PathBuf,
    #[arg(long)]
    assets: Option<PathBuf>,
    #[arg(
        long,
        help = "Embed the compiled programs in a previously generated canonical GLB from this same input"
    )]
    glb: Option<PathBuf>,
    #[arg(long,default_value_t=512,value_parser=clap::value_parser!(u32).range(1..=4096))]
    width: u32,
    #[arg(long,default_value_t=512,value_parser=clap::value_parser!(u32).range(1..=4096))]
    height: u32,
    #[arg(long, default_value_t = 1337)]
    seed: i64,
}

pub async fn run(args: NativeArgs) -> Result<()> {
    let source = fs::read_to_string(&args.input)
        .with_context(|| format!("cannot read {}", args.input.display()))?;
    let (entry, extra) = collect_imported_local_files(&args.input, &source);
    let options = ConversionOptions {
        seed: args.seed,
        ..Default::default()
    };
    let mut req = PipelineRunRequest::new(
        "compile-materials",
        source,
        entry,
        options,
        args.out.clone(),
    );
    req.extra_files = extra;
    req.local_assets = args.assets;
    req.capture_width = args.width;
    req.capture_height = args.height;
    let summary = compile(req, &args.out, args.glb.as_deref()).await?;
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

pub async fn compile(
    req: PipelineRunRequest,
    dir: &Path,
    fallback: Option<&Path>,
) -> Result<Value> {
    ensure!(
        !dir.exists(),
        "choose a new native output directory, {} already exists",
        dir.display()
    );
    let parent = dir.parent().context("missing output directory")?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".t2a-materials-{}", std::process::id()));
    fs::create_dir(&tmp)?;
    let result = async {
        let manifest = t2a_runtime::native_material::capture(&req, &tmp).await?;
        t2a_export::native_unity::generate(&tmp, &manifest)?;
        t2a_export::native_spirv::generate(&tmp, &manifest)?;
        for (name, body) in [
            (
                "pack.mjs",
                include_str!("../../../workers/native-web/pack.mjs"),
            ),
            (
                "player.html",
                include_str!("../../../workers/native-web/player.html"),
            ),
            (
                "native.js",
                include_str!("../../../workers/native-web/native.js"),
            ),
            (
                "controls.js",
                include_str!("../../../workers/native-web/controls.js"),
            ),
        ] {
            fs::write(tmp.join(name), body)?;
        }
        if let Some(path) = fallback {
            t2a_export::native_package::write(&tmp, &manifest, path)?;
        } else {
            t2a_export::native_package::write_raw(&tmp, &manifest)?;
        }
        fs::rename(&tmp, dir)?;
        Ok(json!({
            "directory":dir,
            "fallback":if fallback.is_some(){"baked"}else{"raw first pose"},
            "glb":dir.join("asset.glb"),
            "gltf":dir.join("asset.gltf"),
            "draws":manifest["draws"].as_array().map(Vec::len),
            "textures":manifest["textures"].as_array().map(Vec::len),
            "bytes":manifest["bytes"],
            "times":manifest["times"]
        }))
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    result
}
