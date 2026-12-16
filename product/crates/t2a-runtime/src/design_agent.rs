use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::time::timeout;
use uuid::Uuid;

use crate::design::MAX_JSON_BYTES;

const MISSING: &str =
    "Install the native Codex CLI on PATH or set T2A_CODEX_PATH to its absolute executable path.";
const SCRATCH_ERROR: &str = "Could not prepare the temporary Codex directory.";
const IO_ERROR: &str = "Could not communicate with Codex.";
const SCHEMA: &str = r#"{
    "type": "object", "additionalProperties": false,
    "required": ["summary", "source"],
    "properties": {
        "summary": {"type": "string"},
        "source": {"type": "string"}
    }
}"#;

struct Scratch(PathBuf);

impl Scratch {
    fn create() -> Result<Self, String> {
        let root = env::temp_dir().canonicalize().map_err(|_| SCRATCH_ERROR)?;
        let path = root.join(format!("t2a-design-{}", Uuid::new_v4()));
        let builder = &mut fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).map_err(|_| SCRATCH_ERROR)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn executable(path: PathBuf) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let file = path.canonicalize().ok()?;
    if !file.is_file() {
        return None;
    }
    #[cfg(windows)]
    if !file.extension()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if file.metadata().ok()?.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    Some(file)
}

fn find_codex(selected: Option<OsString>, search: Option<OsString>) -> Result<PathBuf, String> {
    if let Some(path) = selected {
        return executable(path.into()).ok_or_else(|| MISSING.into());
    }
    let cwd = env::current_dir()
        .and_then(fs::canonicalize)
        .map_err(|_| MISSING)?;
    let name = format!("codex{}", env::consts::EXE_SUFFIX);
    env::split_paths(&search.unwrap_or_default())
        .filter_map(|dir| executable(dir.join(&name)))
        .find(|path| !path.starts_with(&cwd))
        .ok_or_else(|| MISSING.into())
}

fn command(binary: &Path, dir: &Path) -> Command {
    let mut cmd = Command::new(binary);
    cmd.current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("USERPROFILE", dir)
        .env("TMPDIR", dir)
        .env("TMP", dir)
        .env("TEMP", dir);
    // WHY(compat): With `--ignore-user-config`, Codex still resolves its own sign-in from `CODEX_HOME`.
    let home = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|dir| dir.join(".codex")));
    if let Some(path) = home.filter(|path| path.is_absolute()) {
        cmd.env("CODEX_HOME", path);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
        if let Some(root) = env::var_os("SystemRoot") {
            cmd.env("SystemRoot", root);
        }
    }
    cmd.args(["--no-daemon", "--ask-for-approval", "never", "exec"])
        .args(["-m", "gpt-6.3-astra"])
        .args(["--sandbox", "read-only", "--skip-git-repo-check"])
        .args(["--ephemeral", "--ignore-user-config", "--ignore-rules"])
        .args(["-c", "project_doc_max_bytes=0", "-c", "mcp_servers={}"])
        .args(["-c", r#"web_search="disabled""#])
        .args(["--enable", "skip_host_skill_discovery"]);
    for feature in [
        "apps",
        "plugins",
        "hooks",
        "memories",
        "multi_agent",
        "shell_tool",
        "shell_snapshot",
        "unified_exec",
        "code_mode_host",
        "browser_use",
        "computer_use",
        "view_image",
        "image_generation",
        "skill_mcp_dependency_install",
    ] {
        cmd.args(["--disable", feature]);
    }
    cmd.args(["--color", "never", "--output-schema", "response.json", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    cmd
}

async fn exchange(child: &mut Child, brief: &str) -> Result<String, &'static str> {
    let mut input = child.stdin.take().ok_or(IO_ERROR)?;
    let output = child.stdout.take().ok_or(IO_ERROR)?;
    let send = async move {
        input
            .write_all(brief.as_bytes())
            .await
            .map_err(|_| IO_ERROR)
    };
    let receive = async move {
        let mut bytes = Vec::new();
        output
            .take(MAX_JSON_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| IO_ERROR)?;
        if bytes.len() > MAX_JSON_BYTES {
            return Err("Codex output exceeded the design size limit.");
        }
        String::from_utf8(bytes).map_err(|_| "Codex returned invalid UTF-8.")
    };
    let (_, response) = tokio::try_join!(send, receive)?;
    if !child.wait().await.map_err(|_| IO_ERROR)?.success() {
        return Err(
            "Codex failed. Check your sign-in, CLI version and access to gpt-6.3-astra, or import a design manually.",
        );
    }
    Ok(response)
}

async fn run(binary: &Path, brief: &str, limit: Duration) -> Result<String, String> {
    let scratch = Scratch::create()?;
    fs::write(scratch.0.join("response.json"), SCHEMA).map_err(|_| SCRATCH_ERROR)?;
    let mut child = command(binary, &scratch.0).spawn().map_err(|_| MISSING)?;
    let result = timeout(limit, exchange(&mut child, brief))
        .await
        .unwrap_or(Err(
            "Codex timed out. Try a shorter description or import a design manually.",
        ));
    if result.is_err() {
        let _ = child.kill().await;
    }
    result.map_err(String::from)
}

pub(crate) async fn request(brief: &str) -> Result<String, String> {
    let binary = find_codex(env::var_os("T2A_CODEX_PATH"), env::var_os("PATH"))?;
    run(&binary, brief, Duration::from_secs(180)).await
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::design::{author_brief, import_design};

    const FAKE: &str = r#"
use std::{env, fs, io, process, thread, time};

fn main() {
    let cwd = env::current_dir().unwrap();
    let exe = env::current_exe().unwrap();
    let test_dir = exe.parent().unwrap();
    fs::write(test_dir.join("workdir"), cwd.to_str().unwrap()).unwrap();
    assert_ne!(cwd, test_dir);
    assert_eq!(fs::read_dir(&cwd).unwrap().count(), 1);
    let schema = fs::read_to_string("response.json").unwrap();
    assert!(schema.contains("additionalProperties"));
    assert!(schema.contains("\"source\"") && schema.contains("\"summary\""));
    assert!(!schema.contains("\"concept\"") && !schema.contains("\"model\""));
    for key in ["PATH", "CARGO_MANIFEST_DIR", "OPENAI_API_KEY", "GEMINI_API_KEY", "T2A_CODEX_PATH"] {
        assert!(env::var_os(key).is_none());
    }
    let args = env::args().skip(1).collect::<Vec<_>>().join(" ");
    for required in ["--ask-for-approval never exec", "--sandbox read-only", "--ephemeral",
        "--skip-git-repo-check", "--ignore-user-config", "project_doc_max_bytes=0",
        "--disable shell_tool", "--disable unified_exec", "--disable plugins", "--disable hooks",
        "--disable apps", "exec -m gpt-6.3-astra ", "--output-schema response.json -"] {
        assert!(args.contains(required));
    }
    assert!(!args.contains("opal"));
    let input = io::read_to_string(io::stdin()).unwrap();
    assert!(input.contains("opal"));
    if input.contains("abort-fixture") {
        eprintln!("private diagnostic");
        print!("private response");
        process::exit(19);
    }
    if input.contains("large-fixture") {
        print!("{}", "a".repeat(2 * 1024 * 1024));
    } else if input.contains("slow-fixture") {
        thread::sleep(time::Duration::from_secs(15));
    } else {
        assert_eq!(input, fs::read_to_string(test_dir.join("brief")).unwrap());
        print!("{}", fs::read_to_string(test_dir.join("answer")).unwrap());
    }
}
"#;

    fn build_fixture(dir: &Path) -> PathBuf {
        let path = dir.join(format!("codex{}", env::consts::EXE_SUFFIX));
        let mut compiler = std::process::Command::new("rustc")
            .current_dir(dir)
            .args(["--edition=2021", "--crate-name", "fixture", "-", "-o"])
            .arg(&path)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        compiler
            .stdin
            .take()
            .unwrap()
            .write_all(FAKE.as_bytes())
            .unwrap();
        assert!(compiler.wait().unwrap().success());
        path
    }

    #[test]
    fn missing_and_relative_paths_fail_without_fallback() {
        assert_eq!(find_codex(None, None).unwrap_err(), MISSING);
        assert_eq!(find_codex(Some("codex".into()), None).unwrap_err(), MISSING);
        let unavailable = env::temp_dir()
            .join("absent")
            .join(Uuid::new_v4().to_string());
        assert_eq!(
            find_codex(Some(unavailable.into()), None).unwrap_err(),
            MISSING
        );
    }

    #[tokio::test]
    async fn isolated_native_provider_has_bounded_private_io_and_cleans_up() {
        let fixture = Scratch::create().unwrap();
        let dir = &fixture.0;
        let path = build_fixture(dir);
        let search = Some(dir.as_os_str().to_owned());
        assert!(find_codex(Some(dir.join("missing").into()), search.clone()).is_err());
        let binary = find_codex(None, search).unwrap();
        assert_eq!(binary, find_codex(Some(path.into()), None).unwrap());
        let brief = author_brief("opal lantern & \"filigree\"").unwrap();
        let design = t2a_ir::design::draft("Orange backpack").unwrap();
        fs::write(dir.join("brief"), &brief).unwrap();
        let answer = serde_json::json!({"summary": design.summary, "source": design.concept});
        fs::write(dir.join("answer"), answer.to_string()).unwrap();
        let cleaned = || {
            let cwd = fs::read_to_string(dir.join("workdir")).unwrap();
            assert!(!Path::new(&cwd).exists());
            fs::remove_file(dir.join("workdir")).unwrap();
        };
        let response = run(&binary, &brief, Duration::from_secs(5)).await.unwrap();
        assert_eq!(import_design(&response).unwrap().model, design.model);
        cleaned();

        for (case, expected, seconds) in [
            ("abort-fixture", "Codex failed", 5),
            ("large-fixture", "size limit", 5),
            ("slow-fixture", "timed out", 1),
        ] {
            let err = run(
                &binary,
                &format!("opal {case}"),
                Duration::from_secs(seconds),
            )
            .await
            .unwrap_err();
            assert!(err.contains(expected), "{err}");
            assert!(!err.contains("private") && !err.contains("opal"));
            cleaned();
        }
    }
}
