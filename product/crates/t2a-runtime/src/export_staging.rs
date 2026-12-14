use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use t2a_export::{
    run_blender_convert_engines, BlenderBridgeConfig, BlenderConvertRequest,
    ROBLOX_DEFAULT_MAX_RES,
};
use t2a_types::{EngineTarget, T2aResult};

static STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

pub(crate) struct TempStageDir {
    pub(crate) dir: PathBuf,
}

impl TempStageDir {
    pub(crate) fn create(prefix: &str) -> T2aResult<Self> {
        let dir = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            STAGE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }
}

impl Drop for TempStageDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub(crate) fn long_path_safe(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if raw.len() >= 240 && !raw.starts_with(r"\\?\") {
            return PathBuf::from(format!(r"\\?\{}", raw.replace('/', "\\")));
        }
    }
    path.to_path_buf()
}

pub(crate) fn copy_dir_recursive(src: &Path, dst: &Path) -> T2aResult<()> {
    let safe_dst = long_path_safe(dst);
    fs::create_dir_all(&safe_dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            let safe_target = long_path_safe(&dst_path);
            if let Some(parent) = safe_target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src_path, &safe_target)?;
        }
    }
    Ok(())
}

pub(crate) fn run_blender_convert_staged(
    bridge_cfg: &BlenderBridgeConfig,
    canonical_glb_path: &Path,
    presets_root: &Path,
    targets: &[EngineTarget],
    roblox_studs: bool,
) -> T2aResult<()> {
    // WHY(platform): Pixar OpenUSD inside Blender on Windows fails MAX_PATH (>260 chars) on deep output dirs.
    let needs_staging = cfg!(windows) && presets_root.as_os_str().len() > 120;
    if !needs_staging {
        return run_blender_convert_engines(
            bridge_cfg,
            &BlenderConvertRequest {
                input_glb: canonical_glb_path.to_path_buf(),
                out_dir: presets_root.to_path_buf(),
                targets: targets.to_vec(),
                roblox_studs,
                roblox_max_res: ROBLOX_DEFAULT_MAX_RES,
            },
        )
        .map(|_| ());
    }
    let stage = TempStageDir::create("t2a-bl")?;
    let stage_in = stage.dir.join("in.glb");
    let stage_out = stage.dir.join("out");
    fs::create_dir_all(&stage_out)?;
    fs::copy(long_path_safe(canonical_glb_path), &stage_in)?;
    run_blender_convert_engines(
        bridge_cfg,
        &BlenderConvertRequest {
            input_glb: stage_in,
            out_dir: stage_out.clone(),
            targets: targets.to_vec(),
            roblox_studs,
            roblox_max_res: ROBLOX_DEFAULT_MAX_RES,
        },
    )?;
    copy_dir_recursive(&stage_out, presets_root)
}
