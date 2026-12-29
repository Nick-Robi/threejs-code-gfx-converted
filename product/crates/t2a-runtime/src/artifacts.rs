use std::fs;
use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use chrono::{SecondsFormat, Utc};
use t2a_ir::sha256_hex;
use t2a_types::{ArtifactMetadata, ArtifactStore, StoredArtifact, T2aError, T2aResult};
use thiserror::Error;

pub use crate::artifact_urls::{build_job_artifact_urls, mime_type_for_path};
use crate::artifact_urls::collect_rel_files_recursive;

#[derive(Debug, Error)]
pub enum ArtifactAccessError {
    #[error("forbidden artifact path: {0}")]
    Forbidden(String),
    #[error("artifact not found: {0}")]
    NotFound(String),
    #[error("artifact io error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<ArtifactAccessError> for T2aError {
    fn from(err: ArtifactAccessError) -> Self {
        match err {
            ArtifactAccessError::Forbidden(msg) => T2aError::Storage(format!("FORBIDDEN: {msg}")),
            ArtifactAccessError::NotFound(msg) => T2aError::NotFound(msg),
            ArtifactAccessError::Io(io) => T2aError::Io(io),
        }
    }
}

pub fn validate_safe_segment(segment: &str, label: &str) -> Result<(), ArtifactAccessError> {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.contains('/')
        || segment.contains('\\')
        || segment.contains('\0')
        || segment.contains(':')
        || !segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(ArtifactAccessError::Forbidden(format!(
            "invalid {label} '{segment}'"
        )));
    }
    Ok(())
}

fn split_safe_rel_path(raw: &str) -> Result<Vec<String>, ArtifactAccessError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains('\\')
        || trimmed.contains(':')
    {
        return Err(ArtifactAccessError::Forbidden(format!(
            "unsafe artifact key '{raw}'"
        )));
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") {
        return Err(ArtifactAccessError::Forbidden(format!(
            "encoded traversal in artifact key '{raw}'"
        )));
    }
    let mut parts = Vec::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if s.is_empty() || s == "." || s == ".." || s.contains(':') {
                    return Err(ArtifactAccessError::Forbidden(format!(
                        "unsafe path segment '{s}'"
                    )));
                }
                parts.push(s.to_string());
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) | Component::CurDir => {
                return Err(ArtifactAccessError::Forbidden(format!(
                    "disallowed path component in '{raw}'"
                )));
            }
        }
    }
    if parts.is_empty() {
        return Err(ArtifactAccessError::Forbidden(format!(
            "empty artifact path '{raw}'"
        )));
    }
    Ok(parts)
}

fn ensure_no_symlink_escape(
    base_canon: &Path,
    segments: &[String],
) -> Result<PathBuf, ArtifactAccessError> {
    let mut cur = base_canon.to_path_buf();
    for seg in segments {
        cur.push(seg);
        if let Ok(meta) = fs::symlink_metadata(&cur) {
            if meta.file_type().is_symlink() {
                return Err(ArtifactAccessError::Forbidden(format!(
                    "symlink traversal rejected at '{seg}'"
                )));
            }
            let canon = fs::canonicalize(&cur)?;
            if !canon.starts_with(base_canon) {
                return Err(ArtifactAccessError::Forbidden(format!(
                    "path escapes artifact root at '{seg}'"
                )));
            }
        }
    }
    Ok(cur)
}

#[derive(Debug, Clone)]
pub struct LocalArtifactStore {
    root_dir: PathBuf,
}

impl LocalArtifactStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> T2aResult<Self> {
        let dir = root_dir.into();
        fs::create_dir_all(&dir)?;
        let canon = fs::canonicalize(&dir)?;
        Ok(Self { root_dir: canon })
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn job_dir(&self, job_id: &str) -> Result<PathBuf, ArtifactAccessError> {
        validate_safe_segment(job_id, "job_id")?;
        ensure_no_symlink_escape(&self.root_dir, &[job_id.to_string()])
    }

    pub fn ensure_job_dir(&self, job_id: &str) -> Result<PathBuf, ArtifactAccessError> {
        let dir = self.job_dir(job_id)?;
        fs::create_dir_all(&dir)?;
        let canon = fs::canonicalize(&dir)?;
        if !canon.starts_with(&self.root_dir) {
            return Err(ArtifactAccessError::Forbidden(
                "job directory escaped root".to_string(),
            ));
        }
        Ok(canon)
    }

    pub fn resolve_key_for_write(&self, key: &str) -> Result<PathBuf, ArtifactAccessError> {
        let segs = split_safe_rel_path(key)?;
        ensure_no_symlink_escape(&self.root_dir, &segs)
    }

    pub fn resolve_job_artifact(
        &self,
        job_id: &str,
        rel_path: &str,
    ) -> Result<PathBuf, ArtifactAccessError> {
        let job_root = self.job_dir(job_id)?;
        let segs = split_safe_rel_path(rel_path)?;
        if !job_root.is_dir() {
            return Err(ArtifactAccessError::NotFound(format!(
                "job directory not found for '{job_id}'"
            )));
        }
        let job_canon = fs::canonicalize(&job_root)?;
        if !job_canon.starts_with(&self.root_dir) {
            return Err(ArtifactAccessError::Forbidden(
                "job root escaped store".to_string(),
            ));
        }
        let resolved = ensure_no_symlink_escape(&job_canon, &segs)?;
        if !resolved.is_file() {
            return Err(ArtifactAccessError::NotFound(format!(
                "artifact '{rel_path}' not found"
            )));
        }
        let file_canon = fs::canonicalize(&resolved)?;
        if !file_canon.starts_with(&job_canon) {
            return Err(ArtifactAccessError::Forbidden(
                "artifact file escaped job directory".to_string(),
            ));
        }
        Ok(file_canon)
    }

    pub fn list_job_relative_files(&self, job_id: &str) -> Result<Vec<String>, ArtifactAccessError> {
        let job_root = self.job_dir(job_id)?;
        if !job_root.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        collect_rel_files_recursive(&job_root, "", &mut out)?;
        out.sort();
        Ok(out)
    }
}

fn write_time(path: &Path) -> T2aResult<String> {
    let modified = fs::metadata(path)?.modified()?;
    Ok(chrono::DateTime::<Utc>::from(modified).to_rfc3339_opts(SecondsFormat::Millis, true))
}

fn metadata_for_file(key: &str, path: &Path) -> T2aResult<ArtifactMetadata> {
    let bytes = fs::read(path)?;
    Ok(ArtifactMetadata {
        key: key.to_string(),
        content_type: mime_type_for_path(path).to_string(),
        size_bytes: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
        created_at_iso: write_time(path)?,
    })
}

#[async_trait]
impl ArtifactStore for LocalArtifactStore {
    async fn put(&self, key: &str, data: &[u8], content_type: &str) -> T2aResult<ArtifactMetadata> {
        let path = self.resolve_key_for_write(key)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, data)?;
        Ok(ArtifactMetadata {
            key: key.to_string(),
            content_type: content_type.to_string(),
            size_bytes: data.len() as u64,
            sha256: sha256_hex(data),
            created_at_iso: write_time(&path)?,
        })
    }

    async fn get(&self, key: &str) -> T2aResult<Option<StoredArtifact>> {
        let path = self.resolve_key_for_write(key)?;
        if !path.is_file() {
            return Ok(None);
        }
        let data = fs::read(&path)?;
        let metadata = ArtifactMetadata {
            key: key.to_string(),
            content_type: mime_type_for_path(&path).to_string(),
            size_bytes: data.len() as u64,
            sha256: sha256_hex(&data),
            created_at_iso: write_time(&path)?,
        };
        Ok(Some(StoredArtifact { metadata, data }))
    }

    async fn head(&self, key: &str) -> T2aResult<Option<ArtifactMetadata>> {
        let path = self.resolve_key_for_write(key)?;
        if !path.is_file() {
            return Ok(None);
        }
        Ok(Some(metadata_for_file(key, &path)?))
    }

    async fn delete(&self, key: &str) -> T2aResult<bool> {
        let path = self.resolve_key_for_write(key)?;
        if !path.is_file() {
            return Ok(false);
        }
        fs::remove_file(&path)?;
        Ok(true)
    }

    async fn list(&self, prefix: Option<&str>) -> T2aResult<Vec<ArtifactMetadata>> {
        let prefix_filter = match prefix {
            Some(p) if !p.trim().is_empty() => {
                let mut prefix = split_safe_rel_path(p)?.join("/");
                if p.trim_end().ends_with('/') {
                    prefix.push('/');
                }
                Some(prefix)
            }
            _ => None,
        };
        let mut rels = Vec::new();
        collect_rel_files_recursive(&self.root_dir, "", &mut rels)?;
        let mut out = Vec::new();
        for rel in rels {
            if let Some(ref pref) = prefix_filter {
                if !rel.starts_with(pref) {
                    continue;
                }
            }
            let path = self.root_dir.join(&rel);
            if path.is_file() {
                out.push(metadata_for_file(&rel, &path)?);
            }
        }
        Ok(out)
    }

    fn resolve_local_path(&self, key: &str) -> Option<PathBuf> {
        self.resolve_key_for_write(key).ok()
    }
}
