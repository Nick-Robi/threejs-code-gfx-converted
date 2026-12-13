use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use t2a_ir::sha256_hex;
use t2a_types::{
    BundleFileEntry, EngineTarget, ExportBundleManifest, T2aError, T2aResult, SCHEMA_VERSION,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

pub const ALLOWED_TOP_LEVEL_FILES: &[&str] = &[
    "manifest.json",
    "recipe.json",
    "reproduce.ps1",
    "reproduce.sh",
    "qa-contact-sheet.png",
    "parity-report.json",
];

pub const ALLOWED_TOP_LEVEL_DIRS: &[&str] = &["canonical", "textures", "presets"];

#[derive(Debug, Clone)]
pub struct BundleManifestInput {
    pub asset_id: String,
    pub asset_name: String,
    pub source_hash: String,
    pub recipe_hash: String,
    pub targets: Vec<EngineTarget>,
    pub created_at_iso: String,
    pub canonical_glb: String,
    pub headless_recipe: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZipPackageResult {
    pub zip_path: PathBuf,
    pub sha256: String,
    pub byte_length: u64,
    pub included_files: Vec<String>,
    pub excluded_top_level: Vec<String>,
}

pub fn is_allowed_bundle_rel_path(rel_posix: &str) -> bool {
    if rel_posix.is_empty()
        || rel_posix.starts_with('/')
        || rel_posix.ends_with('/')
        || rel_posix.contains('\\')
        || rel_posix.contains('\0')
    {
        return false;
    }
    let parts: Vec<&str> = rel_posix.split('/').collect();
    if parts
        .iter()
        .any(|seg| seg.is_empty() || *seg == "." || *seg == "..")
    {
        return false;
    }
    if parts.len() == 1 {
        ALLOWED_TOP_LEVEL_FILES.contains(&parts[0])
    } else {
        ALLOWED_TOP_LEVEL_DIRS.contains(&parts[0])
    }
}

fn collect_recursive_files(
    dir: &Path,
    rel_prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> T2aResult<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let meta = entry.file_type()?;
        if meta.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = format!("{rel_prefix}/{name}");
        let path = entry.path();
        if meta.is_dir() {
            collect_recursive_files(&path, &rel, out)?;
        } else if meta.is_file() && is_allowed_bundle_rel_path(&rel) {
            out.push((rel, path));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectedBundleFiles {
    pub included: Vec<(String, PathBuf)>,
    pub excluded_top_level: Vec<String>,
}

pub fn collect_allowlisted_bundle_files(bundle_dir: &Path) -> T2aResult<CollectedBundleFiles> {
    if !bundle_dir.is_dir() {
        return Err(T2aError::NotFound(format!(
            "bundle directory not found: '{}'",
            bundle_dir.display()
        )));
    }
    let mut included = Vec::new();
    let mut excluded = BTreeSet::new();

    let mut top_entries: Vec<_> = fs::read_dir(bundle_dir)?.collect::<Result<Vec<_>, _>>()?;
    top_entries.sort_by_key(|e| e.file_name());

    for entry in top_entries {
        let meta = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().to_string();
        if meta.is_symlink() {
            excluded.insert(name);
            continue;
        }
        let path = entry.path();
        if meta.is_file() {
            if ALLOWED_TOP_LEVEL_FILES.contains(&name.as_str()) {
                included.push((name, path));
            } else {
                excluded.insert(name);
            }
        } else if meta.is_dir() {
            if ALLOWED_TOP_LEVEL_DIRS.contains(&name.as_str()) {
                collect_recursive_files(&path, &name, &mut included)?;
            } else {
                excluded.insert(format!("{name}/"));
            }
        }
    }
    included.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(CollectedBundleFiles {
        included,
        excluded_top_level: excluded.into_iter().collect(),
    })
}

pub fn build_and_write_manifest(
    bundle_dir: &Path,
    input: &BundleManifestInput,
) -> T2aResult<ExportBundleManifest> {
    let collected = collect_allowlisted_bundle_files(bundle_dir)?;
    let mut entries = Vec::with_capacity(collected.included.len());
    for (rel, full_path) in collected.included {
        if rel == "manifest.json" {
            continue;
        }
        let bytes = fs::read(&full_path)?;
        entries.push(BundleFileEntry {
            relative_path: rel,
            byte_length: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
    }
    let manifest = ExportBundleManifest {
        schema_version: SCHEMA_VERSION.to_string(),
        asset_id: input.asset_id.clone(),
        asset_name: input.asset_name.clone(),
        source_hash: input.source_hash.clone(),
        recipe_hash: input.recipe_hash.clone(),
        targets: input.targets.clone(),
        created_at_iso: input.created_at_iso.clone(),
        canonical_glb: input.canonical_glb.clone(),
        headless_recipe: input.headless_recipe.clone(),
        files: entries,
    };
    let manifest_path = bundle_dir.join("manifest.json");
    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    Ok(manifest)
}

fn fixed_zip_timestamp() -> DateTime {
    DateTime::from_date_and_time(2025, 1, 1, 0, 0, 0).unwrap_or_default()
}

pub fn package_deterministic_zip(
    bundle_dir: &Path,
    zip_path: &Path,
) -> T2aResult<ZipPackageResult> {
    let collected = collect_allowlisted_bundle_files(bundle_dir)?;
    let files = collected.included;
    let excluded_top_level = collected.excluded_top_level;
    if files.is_empty() {
        return Err(T2aError::Export(format!(
            "no allowlisted files found in '{}'",
            bundle_dir.display()
        )));
    }
    if let Some(parent) = zip_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file = File::create(zip_path)?;
    let mut writer = ZipWriter::new(file);
    let ts = fixed_zip_timestamp();
    let mut included_files = Vec::with_capacity(files.len());

    for (rel, full_path) in &files {
        let perms = if rel.ends_with(".sh") { 0o755 } else { 0o644 };
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(6))
            .last_modified_time(ts)
            .unix_permissions(perms);
        writer
            .start_file(rel, opts)
            .map_err(|err| T2aError::Export(format!("zip start_file '{rel}' failed: {err}")))?;
        let data = fs::read(full_path)?;
        writer.write_all(&data)?;
        included_files.push(rel.clone());
    }
    writer
        .finish()
        .map_err(|err| T2aError::Export(format!("zip finish failed: {err}")))?;

    let zip_bytes = fs::read(zip_path)?;
    let sha256 = sha256_hex(&zip_bytes);
    let byte_length = zip_bytes.len() as u64;
    Ok(ZipPackageResult {
        zip_path: zip_path.to_path_buf(),
        sha256,
        byte_length,
        included_files,
        excluded_top_level,
    })
}
