use std::env;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use t2a_types::{EngineTarget, T2aError, T2aResult};

pub use crate::glb_lod_prune::prune_degenerate_lod_triangles;
pub use crate::gltfpack_exec::{run_gltfpack_lod, run_gltfpack_preset};

pub const WINDOWS_LONG_PATH_THRESHOLD: usize = 180;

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
    let lossy_color = |idx: usize| args.get(idx + 1).is_none_or(|c| c.starts_with('-') || c.contains("color"));
    if target == EngineTarget::Web
        && (0..args.len()).any(|i| matches!(args[i].as_str(), "-tw" | "-tc") && lossy_color(i))
    {
        return Err(T2aError::Validation(
            "Web preset forbids lossy WebP/ETC1S baseColor ('-tw'/'-tc' on color): albedo dE00 exceeds 3.0".to_string(),
        ));
    }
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
        EngineTarget::Ue5
            | EngineTarget::Godot
            | EngineTarget::Roblox
            | EngineTarget::Unity
            | EngineTarget::Web
            | EngineTarget::R3f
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
            // WHY(invariant): 14/16-bit position grids tilt mm-scale faces into back-to-back audit hits; `-noq` keeps canonical vertices bit-exact.
            v.extend(["-noq", "-kn", "-km", "-ke"].into_iter().map(str::to_string));
            v
        }
        EngineTarget::Ue5 | EngineTarget::Godot | EngineTarget::Roblox => {
            ["-noq", "-kn", "-km", "-ke"]
                .into_iter()
                .map(str::to_string)
                .collect()
        }
        EngineTarget::Web => {
            // WHY(spec): glTF EXT_texture_webp lossy 4:2:0 and KTX2 basisu mips push baseColor past dE00 3.0, so color stays PNG; normal/ORM use UASTC.
            let mut v: Vec<String> = [
                "-cc",
                "-noq",
                "-tu",
                "normal,attrib",
                "-tq",
                "10",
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

pub(crate) fn strip_ktx2_flag(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            if !arg.starts_with('-') {
                continue;
            }
        }
        if arg == "-tc" || arg == "-tu" || arg == "-tw" || arg == "-tq" || arg == "-tl" {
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

pub fn build_gltfpack_lod_args(input: &Path, output: &Path, ratio: f32, max_error: f32) -> Vec<String> {
    vec![
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-o".to_string(),
        output.to_string_lossy().to_string(),
        "-noq".to_string(),
        "-si".to_string(),
        format!("{ratio:.2}"),
        "-se".to_string(),
        format!("{max_error:.3}"),
        "-slb".to_string(),
        "-sv".to_string(),
        "-kv".to_string(),
        "-kn".to_string(),
        "-km".to_string(),
        "-ke".to_string(),
    ]
}
