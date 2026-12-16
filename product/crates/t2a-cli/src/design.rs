use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Error, Result};
use clap::{ArgGroup, Args};
use t2a_ir::design::{revise, Design};
use t2a_runtime::design::{author, author_brief, import_design, preview};

#[derive(Debug, Args)]
#[command(groups([
    ArgGroup::new("source")
        .required(true)
        .args(["prompt", "from_concept", "from_design"]),
    ArgGroup::new("authoring")
        .args(["codex", "author_brief"])
        .conflicts_with_all(["from_concept", "from_design"]),
]))]
pub struct DesignArgs {
    #[arg(
        long,
        value_name = "TEXT",
        help = "Describe an asset for local authoring by default"
    )]
    prompt: Option<String>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Rebuild a local concept after editing its SPEC"
    )]
    from_concept: Option<PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Validate and import a complete design.json"
    )]
    from_design: Option<PathBuf>,
    #[arg(long, value_name = "PATH", help = "Create a new output directory")]
    out: PathBuf,
    #[arg(long, help = "Send the prompt to Codex for custom authoring")]
    codex: bool,
    #[arg(long, help = "Render lit views of the concept in the sandbox")]
    preview: bool,
    #[arg(
        long,
        conflicts_with = "preview",
        help = "Write only author-brief.txt for manual authoring"
    )]
    author_brief: bool,
}

fn read_input(path: &Path) -> Result<String> {
    const MAX_BYTES: u64 = 512 * 1024;
    let metadata = fs::metadata(path).with_context(|| format!("cannot read {path:?}"))?;
    ensure!(metadata.is_file(), "expected a regular file at {path:?}");
    let mut input = String::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut input)
        .with_context(|| format!("cannot read UTF-8 from {path:?}"))?;
    ensure!(
        input.len() as u64 <= MAX_BYTES,
        "input exceeds 512 KiB at {path:?}"
    );
    Ok(input)
}

struct NewOutput<'a> {
    dir: &'a Path,
    files: Vec<PathBuf>,
    views: Option<PathBuf>,
}

impl<'a> NewOutput<'a> {
    fn create(dir: &'a Path) -> Result<Self> {
        let parent = dir.parent().context("--out must name a new directory")?;
        fs::create_dir_all(parent).with_context(|| format!("cannot create {parent:?}"))?;
        fs::create_dir(dir)
            .with_context(|| format!("--out must be a new directory, cannot create {dir:?}"))?;
        Ok(Self {
            dir,
            files: Vec::new(),
            views: None,
        })
    }

    fn write(&mut self, name: &str, data: &[u8]) -> Result<()> {
        let path = self.dir.join(name);
        let mut file =
            File::create_new(&path).with_context(|| format!("cannot create {path:?}"))?;
        self.files.push(path);
        file.write_all(data)
            .with_context(|| format!("cannot write {name}"))
    }

    async fn save(&mut self, design: Design, render: bool) -> Result<()> {
        if render {
            let views = self.dir.join("views");
            fs::create_dir(&views).context("cannot create the preview directory")?;
            self.views = Some(views.clone());
            let frames = preview(&design.concept, &views).await.map_err(Error::msg)?;
            ensure!(
                !frames.is_empty() && frames.iter().all(|path| path.is_file()),
                "preview did not produce the requested views"
            );
        }
        self.write("concept.js", design.concept.as_bytes())?;
        self.write("model.js", design.model.as_bytes())?;
        self.write("design.json", &serde_json::to_vec_pretty(&design)?)
    }

    fn rollback(self) -> Result<()> {
        if let Some(views) = self.views {
            fs::remove_dir_all(views)?;
        }
        for path in self.files {
            fs::remove_file(path)?;
        }
        fs::remove_dir(self.dir)?;
        Ok(())
    }
}

async fn generate(args: &DesignArgs, output: &mut NewOutput<'_>) -> Result<()> {
    let design = match (&args.prompt, &args.from_concept, &args.from_design) {
        (Some(prompt), None, None) if args.author_brief => {
            let brief = author_brief(prompt).map_err(Error::msg)?;
            return output.write("author-brief.txt", brief.as_bytes());
        }
        (Some(prompt), None, None) => author(prompt, args.codex).await,
        (None, Some(path), None) => revise(&read_input(path)?),
        (None, None, Some(path)) => import_design(&read_input(path)?),
        _ => bail!("choose exactly one of --prompt, --from-concept or --from-design"),
    }
    .map_err(Error::msg)?;
    output.save(design, args.preview).await
}

fn quoted(path: &Path) -> String {
    let escape = if cfg!(windows) { "''" } else { "'\\''" };
    format!("'{}'", path.to_string_lossy().replace('\'', escape))
}

pub async fn run_design(args: DesignArgs) -> Result<()> {
    let dir = &args.out;
    let mut name = dir
        .file_name()
        .context("--out must name a new directory")?
        .to_os_string();
    let mut output = NewOutput::create(dir)?;
    if let Err(err) = generate(&args, &mut output).await {
        return match output.rollback() {
            Ok(()) => Err(err),
            Err(cleanup) => Err(err.context(format!("could not clean up {dir:?} ({cleanup})"))),
        };
    }
    if args.author_brief {
        name.push("-design");
        println!("Wrote {}", dir.join("author-brief.txt").display());
        println!(
            "Save the author's JSON response as {} and run",
            dir.join("design.json").display()
        );
        println!(
            "three2asset design --from-design {} --out {}",
            quoted(&dir.join("design.json")),
            quoted(&dir.with_file_name(name))
        );
    } else {
        name.push("-job");
        println!(
            "Wrote concept.js, model.js and design.json in {}",
            dir.display()
        );
        if let Some(views) = output.views {
            println!("Concept views are in {}", views.display());
        }
        println!("After reviewing the model, run");
        println!("three2asset convert {} --out {} --targets canonical-glb,unity,ue5 --res 1024 --ssaa 2 --capture-res 512",
            quoted(&dir.join("model.js")), quoted(&dir.with_file_name(name)));
    }
    Ok(())
}
