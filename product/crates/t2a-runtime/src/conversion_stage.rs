use std::fs;
use std::path::{Path, PathBuf};

use t2a_ir::sha256_hex;
use t2a_types::{ExportBundleManifest, T2aError, T2aResult};

pub(crate) struct ConversionStage(pub PathBuf);
impl Drop for ConversionStage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl ConversionStage {
    pub fn new(out: &Path) -> T2aResult<Self> {
        let stage = out.join(format!(".conversion-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&stage)?;
        Ok(Self(stage))
    }
    pub fn publish_files(&self, out: &Path, include_bundle: bool) -> T2aResult<()> {
        let mut files = Vec::new();
        crate::artifact_urls::collect_rel_files_recursive(&self.0, "", &mut files)?;
        if !include_bundle {
            files.retain(|rel| !matches!(rel.as_str(), "manifest.json" | "asset-bundle.zip"));
        }
        files.sort_by_key(|rel| matches!(rel.as_str(), "manifest.json" | "asset-bundle.zip"));
        for rel in &files {
            let path = publish_path(out, rel)?;
            if path.exists() && !path.is_file() {
                return Err(T2aError::Export(format!(
                    "output is not a regular file: {}",
                    path.display()
                )));
            }
        }
        retire_outputs(out, |rel| {
            matches!(
                rel,
                "qa-contact-sheet.png"
                    | "parity-report.json"
                    | "recipe.json"
                    | "reproduce.ps1"
                    | "reproduce.sh"
            ) && !self.0.join(rel).is_file()
        })?;
        let backup = out.join(format!(".previous-{}", uuid::Uuid::new_v4()));
        for rel in files {
            let target = out.join(&rel);
            if (rel.starts_with("qa-work/") || rel.starts_with("renders/")) && target.is_file() {
                let previous = backup.join(&rel);
                if let Some(parent) = previous.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&target, previous)?;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(self.0.join(&rel), target)?;
        }
        Ok(())
    }

    pub fn publish(
        &self,
        out: &Path,
        run: &mut crate::pipeline::PipelineRunResult,
        include_bundle: bool,
    ) -> T2aResult<()> {
        for path in run
            .engine_bundle_paths
            .values_mut()
            .chain([&mut run.canonical_glb_path, &mut run.zip_path])
            .chain(run.contact_sheet_path.iter_mut())
            .chain(run.showcase_render_paths.iter_mut())
        {
            *path = out.join(
                path.strip_prefix(&self.0)
                    .map_err(|e| T2aError::Validation(e.to_string()))?,
            );
        }
        self.publish_files(out, include_bundle)
    }
}

fn publish_path(out: &Path, rel: &str) -> T2aResult<PathBuf> {
    let mut path = out.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || matches!(part, "." | "..") || part.contains(['\\', ':']) {
            return Err(T2aError::Validation("invalid output path".into()));
        }
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_symlink() => {
                return Err(T2aError::Validation("linked output path".into()))
            }
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
    }
    Ok(path)
}

fn retire_outputs(out: &Path, stale: impl Fn(&str) -> bool) -> T2aResult<()> {
    let manifest = publish_path(out, "manifest.json")?;
    if !manifest.is_file() {
        return Ok(());
    }
    let Ok(previous) = serde_json::from_slice::<ExportBundleManifest>(&fs::read(manifest)?) else {
        return Ok(());
    };
    let backup = out.join(format!(".previous-{}", uuid::Uuid::new_v4()));
    for entry in previous.files.iter().filter(|f| stale(&f.relative_path)) {
        let path = publish_path(out, &entry.relative_path)?;
        if !path.is_file()
            || fs::metadata(&path)?.len() != entry.byte_length
            || sha256_hex(&fs::read(&path)?) != entry.sha256
        {
            continue;
        }
        let saved = backup.join(&entry.relative_path);
        if let Some(parent) = saved.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&path, saved)?;
        for parent in path
            .ancestors()
            .skip(1)
            .take_while(|p| *p != out && p.starts_with(out))
        {
            if fs::remove_dir(parent).is_err() {
                break;
            }
        }
    }
    Ok(())
}

pub(crate) fn retire_character_outputs(out: &Path) -> T2aResult<()> {
    retire_outputs(out, |rel| {
        matches!(
            rel,
            "canonical/asset_physics.glb" | "canonical/character.vrm" | "vrm/character.vrm"
        ) || rel.starts_with("physics/")
            || rel.starts_with("physics-packs/")
    })
}
