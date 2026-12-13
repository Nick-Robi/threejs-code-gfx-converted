use std::fs;
use std::path::Path;

use t2a_types::{EngineTarget, JobArtifactUrls, JobPresetFileEntry};

use crate::artifacts::ArtifactAccessError;

pub fn mime_type_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("glb") => "model/gltf-binary",
        Some("gltf") => "model/gltf+json",
        Some("json") => "application/json",
        Some("zip") => "application/zip",
        Some("usdz") => "model/vnd.usdz+zip",
        Some("txt" | "md" | "py" | "cs" | "sh" | "ps1" | "js" | "mjs" | "ts" | "tsx") => {
            "text/plain; charset=utf-8"
        }
        _ => "application/octet-stream",
    }
}

pub(crate) fn collect_rel_files_recursive(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<String>,
) -> Result<(), ArtifactAccessError> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let ftype = entry.file_type()?;
        if ftype.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if ftype.is_dir() {
            collect_rel_files_recursive(&entry.path(), &rel, out)?;
        } else if ftype.is_file() {
            out.push(rel);
        }
    }
    Ok(())
}

fn preset_target_from_dir(dir_name: &str) -> Option<EngineTarget> {
    match dir_name {
        "ue5" => Some(EngineTarget::Ue5),
        "unity" => Some(EngineTarget::Unity),
        "godot" => Some(EngineTarget::Godot),
        "roblox" => Some(EngineTarget::Roblox),
        "web" => Some(EngineTarget::Web),
        "usdz" => Some(EngineTarget::Usdz),
        "r3f" => Some(EngineTarget::R3f),
        _ => None,
    }
}

pub fn build_job_artifact_urls(
    job_id: &str,
    job_dir: &Path,
    rel_files: &[String],
) -> JobArtifactUrls {
    let mut urls = JobArtifactUrls::default();
    let base = format!("/api/jobs/{job_id}/artifacts");
    for rel in rel_files {
        let url = format!("{base}/{rel}");
        match rel.as_str() {
            "canonical/asset.glb" => urls.canonical_glb_url = Some(url),
            "asset-bundle.zip" => urls.bundle_zip_url = Some(url),
            "qa-contact-sheet.png" => urls.contact_sheet_url = Some(url),
            "manifest.json" => urls.manifest_url = Some(url),
            "recipe.json" => urls.headless_recipe_url = Some(url),
            "canonical/skeleton-ir.json" => urls.skeleton_ir_url = Some(url),
            _ if rel.starts_with("heatmaps/") => {
                if let Some(stem) = Path::new(rel).file_stem().and_then(|s| s.to_str()) {
                    urls.heatmap_urls.insert(stem.to_string(), url);
                }
            }
            _ if rel.starts_with("qa-work/ref/lit/") => {
                if let Some(stem) = Path::new(rel).file_stem().and_then(|s| s.to_str()) {
                    urls.reference_urls.insert(stem.to_string(), url);
                }
            }
            _ if rel.starts_with("qa-work/candidate/lit/") => {
                if let Some(stem) = Path::new(rel).file_stem().and_then(|s| s.to_str()) {
                    urls.candidate_urls.insert(stem.to_string(), url);
                }
            }
            _ if rel.starts_with("textures/") => {
                if let Some(name) = Path::new(rel).file_name().and_then(|s| s.to_str()) {
                    urls.texture_urls.insert(name.to_string(), url);
                }
            }
            _ if rel.starts_with("presets/") => {
                let parts: Vec<&str> = rel.split('/').collect();
                if parts.len() >= 3 {
                    if let Some(target) = preset_target_from_dir(parts[1]) {
                        let size_bytes = fs::metadata(job_dir.join(rel))
                            .map(|m| m.len())
                            .unwrap_or(0);
                        let name = parts.last().copied().unwrap_or(rel).to_string();
                        urls.preset_files.push(JobPresetFileEntry {
                            target,
                            name,
                            relative_path: rel.clone(),
                            url,
                            size_bytes,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    urls
}
