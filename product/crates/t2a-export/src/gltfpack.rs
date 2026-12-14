use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use t2a_types::{EngineTarget, T2aError, T2aResult};

pub const WINDOWS_LONG_PATH_THRESHOLD: usize = 180;
static STAGE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GltfpackOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_path: Option<PathBuf>,
    #[serde(default)]
    pub unity_meshopt_package: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_max_texture_size: Option<u32>,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GltfpackRunResult {
    pub target: EngineTarget,
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub binary_path: PathBuf,
    pub args_used: Vec<String>,
    pub fallback_used: bool,
    pub staged_for_long_path: bool,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

struct TempStageGuard {
    dir: PathBuf,
}

impl TempStageGuard {
    fn create() -> T2aResult<Self> {
        let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = env::temp_dir().join(format!("t2a_gp_{pid}_{seq}"));
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }
}

impl Drop for TempStageGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn find_in_path(exe_names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in exe_names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn discover_gltfpack(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    if let Ok(env_val) = env::var("T2A_GLTFPACK_PATH") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let names: &[&str] = if cfg!(windows) {
        &["gltfpack.exe", "gltfpack"]
    } else {
        &["gltfpack"]
    };
    if let Some(found) = find_in_path(names) {
        return Some(found);
    }
    let home_dir = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME"))?;
    let bin_name = if cfg!(windows) {
        "gltfpack.exe"
    } else {
        "gltfpack"
    };
    let local_bin = PathBuf::from(home_dir).join(".local").join("bin").join(bin_name);
    if local_bin.is_file() {
        Some(local_bin)
    } else {
        None
    }
}

pub fn guard_reject_vrm(path: &Path) -> T2aResult<()> {
    let is_vrm = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("vrm"));
    if is_vrm {
        return Err(T2aError::Validation(format!(
            "GAME-001: meshopt packing is strictly forbidden on VRM avatar assets ('{}')",
            path.display()
        )));
    }
    Ok(())
}

pub fn validate_gltfpack_args(target: EngineTarget, args: &[String]) -> T2aResult<()> {
    if target == EngineTarget::Unity {
        for (idx, arg) in args.iter().enumerate() {
            let low = arg.to_ascii_lowercase();
            if low == "-cz" || low == "-tw" || low == "-ce=khr" {
                return Err(T2aError::Validation(format!(
                    "Unity 6 glTFast 6.2 forbids gltfpack flag '{arg}'"
                )));
            }
            if low == "-ce" {
                if let Some(next) = args.get(idx + 1) {
                    if next.eq_ignore_ascii_case("khr") {
                        return Err(T2aError::Validation(
                            "Unity 6 glTFast 6.2 forbids gltfpack flags '-ce khr'".to_string(),
                        ));
                    }
                }
            }
        }
    }
    if matches!(
        target,
        EngineTarget::Ue5 | EngineTarget::Godot | EngineTarget::Roblox
    ) && !args.iter().any(|a| a == "-noq")
    {
        return Err(T2aError::Validation(format!(
            "target {target:?} requires '-noq' for gltfpack"
        )));
    }
    Ok(())
}

pub fn build_gltfpack_args(
    target: EngineTarget,
    options: &GltfpackOptions,
) -> T2aResult<Vec<String>> {
    let mut args: Vec<String> = match target {
        EngineTarget::Unity => {
            let mut v = Vec::new();
            if options.unity_meshopt_package {
                v.push("-cc".to_string());
            }
            v.extend(["-vt", "16", "-kn", "-km", "-ke"].into_iter().map(str::to_string));
            v
        }
        EngineTarget::Ue5 | EngineTarget::Godot | EngineTarget::Roblox => {
            ["-noq", "-kn", "-km", "-ke"]
                .into_iter()
                .map(str::to_string)
                .collect()
        }
        EngineTarget::Web => {
            let mut v: Vec<String> = [
                "-cc",
                "-tc",
                "color",
                "-tu",
                "normal,attrib",
                "-vt",
                "16",
                "-kn",
                "-km",
                "-ke",
            ]
            .into_iter()
            .map(str::to_string)
            .collect();
            if let Some(limit) = options.web_max_texture_size {
                v.push("-tl".to_string());
                v.push(limit.to_string());
            }
            v
        }
        EngineTarget::R3f => {
            // WHY(compat): Drei useGLTF includes MeshoptDecoder without KTX2Loader; `-noq` avoids synthetic unnamed dequantization child nodes.
            ["-cc", "-noq", "-kn", "-km", "-ke"]
                .into_iter()
                .map(str::to_string)
                .collect()
        }
        EngineTarget::CanonicalGlb | EngineTarget::Usdz => {
            return Err(T2aError::Validation(format!(
                "gltfpack does not apply to target {target:?}"
            )));
        }
    };
    args.extend(options.extra_args.iter().cloned());
    validate_gltfpack_args(target, &args)?;
    Ok(args)
}

fn strip_ktx2_flag(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            if !arg.starts_with('-') {
                continue;
            }
        }
        if arg == "-tc" || arg == "-tu" || arg == "-tl" {
            skip_next = true;
            continue;
        }
        out.push(arg.clone());
    }
    out
}

pub fn needs_long_path_staging(input: &Path, output: &Path) -> bool {
    input.to_string_lossy().len() >= WINDOWS_LONG_PATH_THRESHOLD
        || output.to_string_lossy().len() >= WINDOWS_LONG_PATH_THRESHOLD
}

fn move_or_copy_file(src: &Path, dst: &Path) -> T2aResult<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    // WHY(platform): Windows rename fails across volumes or existing targets; copy+remove stays atomic-safe across drives.
    if fs::rename(src, dst).is_err() {
        fs::copy(src, dst)?;
        let _ = fs::remove_file(src);
    }
    Ok(())
}

fn invoke_gltfpack(
    bin: &Path,
    input: &Path,
    output: &Path,
    args: &[String],
) -> T2aResult<(i32, String, String)> {
    let out = Command::new(bin)
        .arg("-i")
        .arg(input)
        .arg("-o")
        .arg(output)
        .args(args)
        .output()
        .map_err(|err| {
            T2aError::Export(format!(
                "failed to spawn gltfpack '{}': {err}",
                bin.display()
            ))
        })?;
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    Ok((code, stdout, stderr))
}

pub fn run_gltfpack_preset(
    target: EngineTarget,
    input_path: &Path,
    output_path: &Path,
    options: &GltfpackOptions,
) -> T2aResult<GltfpackRunResult> {
    guard_reject_vrm(input_path)?;
    guard_reject_vrm(output_path)?;
    if !input_path.is_file() {
        return Err(T2aError::NotFound(format!(
            "gltfpack input file not found: '{}'",
            input_path.display()
        )));
    }
    let binary_path = discover_gltfpack(options.binary_path.as_deref()).ok_or_else(|| {
        T2aError::NotFound(
            "gltfpack binary not found in T2A_GLTFPACK_PATH, PATH, or ~/.local/bin".to_string(),
        )
    })?;

    let primary_args = build_gltfpack_args(target, options)?;
    let input_bytes = fs::metadata(input_path)?.len();
    let staged = needs_long_path_staging(input_path, output_path);
    let _stage_guard: Option<TempStageGuard>;
    let (work_in, work_out) = if staged {
        let guard = TempStageGuard::create()?;
        let s_in = guard.dir.join("in.glb");
        let s_out = guard.dir.join("out.glb");
        fs::copy(input_path, &s_in)?;
        _stage_guard = Some(guard);
        (s_in, s_out)
    } else {
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        _stage_guard = None;
        (input_path.to_path_buf(), output_path.to_path_buf())
    };

    let (mut code, mut stdout, mut stderr) =
        invoke_gltfpack(&binary_path, &work_in, &work_out, &primary_args)?;
    let mut args_used = primary_args;
    let mut fallback_used = false;

    let ok_primary = code == 0 && work_out.is_file() && fs::metadata(&work_out)?.len() > 0;
    if !ok_primary
        && matches!(target, EngineTarget::Web | EngineTarget::R3f)
        && args_used.iter().any(|a| a == "-tc" || a == "-tu")
    {
        let fallback_args = strip_ktx2_flag(&args_used);
        let _ = fs::remove_file(&work_out);
        let (fb_code, fb_out, fb_err) =
            invoke_gltfpack(&binary_path, &work_in, &work_out, &fallback_args)?;
        code = fb_code;
        stdout = fb_out;
        stderr = fb_err;
        args_used = fallback_args;
        fallback_used = true;
    }

    if code != 0 || !work_out.is_file() {
        return Err(T2aError::Export(format!(
            "gltfpack failed for {target:?} (exit {code}): {}",
            if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            }
        )));
    }
    if staged {
        move_or_copy_file(&work_out, output_path)?;
    }
    let output_bytes = fs::metadata(output_path)?.len();
    Ok(GltfpackRunResult {
        target,
        input_path: input_path.to_path_buf(),
        output_path: output_path.to_path_buf(),
        binary_path,
        args_used,
        fallback_used,
        staged_for_long_path: staged,
        input_bytes,
        output_bytes,
        exit_code: code,
        stdout,
        stderr,
    })
}
