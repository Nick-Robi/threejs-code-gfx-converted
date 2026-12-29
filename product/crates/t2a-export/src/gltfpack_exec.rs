use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use t2a_types::{EngineTarget, T2aError, T2aResult};

use crate::glb_lod_prune::prune_degenerate_lod_triangles;
use crate::gltfpack::{
    build_gltfpack_args, build_gltfpack_lod_args, discover_gltfpack, guard_reject_vrm,
    needs_long_path_staging, strip_ktx2_flag, GltfpackOptions, GltfpackRunResult,
};
use crate::preset_material_guard::restore_material_alpha_semantics;

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(1);

pub(crate) fn find_in_path(exe_names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in exe_names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

struct TempStageGuard {
    dir: PathBuf,
}

impl TempStageGuard {
    fn create() -> T2aResult<Self> {
        let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = env::temp_dir().join(format!("t2a_gp_{pid}_{seq}"));
        fs::create_dir(&dir)?;
        Ok(Self { dir })
    }
}

impl Drop for TempStageGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn prepare_staged_paths(
    input_path: &Path,
    output_path: &Path,
) -> T2aResult<(bool, Option<TempStageGuard>, PathBuf, PathBuf)> {
    let staged = needs_long_path_staging(input_path, output_path);
    if staged {
        let guard = TempStageGuard::create()?;
        let s_in = guard.dir.join("in.glb");
        let s_out = guard.dir.join("out.glb");
        fs::copy(input_path, &s_in)?;
        Ok((true, Some(guard), s_in, s_out))
    } else {
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok((false, None, input_path.to_path_buf(), output_path.to_path_buf()))
    }
}

fn move_or_copy_file(src: &Path, dst: &Path) -> T2aResult<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    // WHY(platform): Windows cannot rename across volumes. Publish a complete sibling on the destination volume.
    if fs::rename(src, dst).is_err() {
        copy_to_destination(fs::File::open(src)?, dst)?;
        let _ = fs::remove_file(src);
    }
    Ok(())
}

fn copy_to_destination(mut src: impl std::io::Read, dst: &Path) -> std::io::Result<()> {
    let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let sibling = dst.with_file_name(format!(".t2a-{}-{seq}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&sibling)?;
    let copied = std::io::copy(&mut src, &mut file).and_then(|_| file.sync_all());
    drop(file);
    let result = copied.and_then(|()| fs::rename(&sibling, dst));
    if result.is_err() {
        let _ = fs::remove_file(&sibling);
    }
    result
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
    let (staged, _stage_guard, work_in, work_out) = prepare_staged_paths(input_path, output_path)?;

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
    restore_material_alpha_semantics(&work_in, &work_out)?;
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

#[test]
fn audit_interrupted_cross_volume_copy_keeps_destination() {
    use std::io::{self, Read};

    struct FailedRead;
    impl Read for FailedRead {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("interrupted copy"))
        }
    }

    let guard = TempStageGuard::create().unwrap();
    let dst = guard.dir.join("sentinel.txt");
    fs::write(&dst, b"previous").unwrap();
    let interrupted = b"partial".as_slice().chain(FailedRead);
    assert!(copy_to_destination(interrupted, &dst).is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"previous");
    assert_eq!(fs::read_dir(&guard.dir).unwrap().count(), 1);
    copy_to_destination(b"complete".as_slice(), &dst).unwrap();
    assert_eq!(fs::read(&dst).unwrap(), b"complete");
}

pub fn run_gltfpack_lod(
    input_path: &Path,
    output_path: &Path,
    ratio: f32,
    max_error: f32,
    options: &GltfpackOptions,
) -> T2aResult<GltfpackRunResult> {
    guard_reject_vrm(input_path)?;
    guard_reject_vrm(output_path)?;
    if !input_path.is_file() {
        return Err(T2aError::NotFound(format!(
            "gltfpack LOD input file not found: '{}'",
            input_path.display()
        )));
    }
    let binary_path = discover_gltfpack(options.binary_path.as_deref()).ok_or_else(|| {
        T2aError::NotFound(
            "gltfpack binary not found in T2A_GLTFPACK_PATH, PATH, or ~/.local/bin".to_string(),
        )
    })?;

    let input_bytes = fs::metadata(input_path)?.len();
    let (staged, _stage_guard, work_in, work_out) = prepare_staged_paths(input_path, output_path)?;

    let args_used = build_gltfpack_lod_args(&work_in, &work_out, ratio, max_error);
    let out = Command::new(&binary_path)
        .args(&args_used)
        .output()
        .map_err(|err| {
            T2aError::Export(format!(
                "failed to spawn gltfpack LOD '{}': {err}",
                binary_path.display()
            ))
        })?;
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if code != 0 || !work_out.is_file() {
        return Err(T2aError::Export(format!(
            "gltfpack LOD failed (exit {code}): {}",
            if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            }
        )));
    }
    // WHY(invariant): `prune_degenerate_lod_triangles` strips zero-area slivers emitted by `run_gltfpack_lod` before Blender audit.
    prune_degenerate_lod_triangles(&work_out)?;
    restore_material_alpha_semantics(&work_in, &work_out)?;
    if staged {
        move_or_copy_file(&work_out, output_path)?;
    }
    let output_bytes = fs::metadata(output_path)?.len();
    Ok(GltfpackRunResult {
        target: EngineTarget::CanonicalGlb,
        input_path: input_path.to_path_buf(),
        output_path: output_path.to_path_buf(),
        binary_path,
        args_used,
        fallback_used: false,
        staged_for_long_path: staged,
        input_bytes,
        output_bytes,
        exit_code: code,
        stdout,
        stderr,
    })
}
