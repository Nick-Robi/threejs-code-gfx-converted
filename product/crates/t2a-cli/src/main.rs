mod args;
mod commands;
mod design;
mod flagship_cmd;
mod native;
mod verify_cmd;

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use crate::args::{Cli, Commands};
use crate::commands::{
    run_convert, run_corpus_suite_cmd, run_emit_colab_batch, run_gold_suite_cmd, run_probe,
    run_render_glb, run_serve,
};
use crate::verify_cmd::run_verify_glb;

#[tokio::main]
async fn main() -> Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(filter)
        .try_init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Design(args) => design::run_design(args).await,
        Commands::Flagship(args) => flagship_cmd::run_flagship(*args).await,
        Commands::Mcp(args) => flagship_cmd::run_mcp(args).await,
        Commands::Turnaround(args) => flagship_cmd::run_turnaround(args),
        Commands::Convert(args) => run_convert(args).await,
        Commands::CompileMaterials(args) => native::run(args).await,
        Commands::Probe(args) => run_probe(args).await,
        Commands::GoldSuite(args) => run_gold_suite_cmd(args).await,
        Commands::CorpusSuite(args) => run_corpus_suite_cmd(args).await,
        Commands::Serve(args) => run_serve(args).await,
        Commands::EmitColabBatch(args) => run_emit_colab_batch(args),
        Commands::RenderGlb(args) => run_render_glb(args).await,
        Commands::VerifyGlb(args) => run_verify_glb(args).await,
    }
}
