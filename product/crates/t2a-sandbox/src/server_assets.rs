use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use t2a_types::{T2aError, T2aResult};

pub(crate) const SANDBOX_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Three2Asset Sandbox</title>
  <style>
    html, body, #t2a-root { margin: 0; padding: 0; width: 100%; height: 100%; overflow: hidden; background: #10141c; }
  </style>
</head>
<body>
  <div id="t2a-root"></div>
  <script type="module">
    try {
      await import("/vendor.min.js");
      const blobMap = typeof globalThis.__T2A_VENDOR_GET_BLOB_MAP__ === "function"
        ? globalThis.__T2A_VENDOR_GET_BLOB_MAP__()
        : {};
      if (Object.keys(blobMap).length > 0) {
        const im = document.createElement("script");
        im.type = "importmap";
        im.textContent = JSON.stringify({ imports: blobMap });
        document.head.appendChild(im);
        try {
          await import("three");
          globalThis.__T2A_IMPORT_MAP_READY__ = true;
        } catch {
          globalThis.__T2A_IMPORT_MAP_READY__ = false;
        }
      }
      await import("/runtime.min.js");
      globalThis.__T2A_SANDBOX_READY__ = true;
    } catch (err) {
      globalThis.__T2A_SANDBOX_BOOT_ERROR__ = err instanceof Error ? (err.stack || err.message) : String(err);
      console.error("Sandbox boot error:", err);
    }
  </script>
</body>
</html>
"#;

pub(crate) struct SandboxBundles {
    pub vendor_js: Arc<Vec<u8>>,
    pub runtime_js: Arc<Vec<u8>>,
    pub basis_js: Option<Arc<Vec<u8>>>,
    pub basis_wasm: Option<Arc<Vec<u8>>>,
}

static BUNDLE_CACHE: OnceLock<SandboxBundles> = OnceLock::new();

fn has_sandbox_bundles(dir: &Path) -> bool {
    dir.join("vendor.min.js").is_file() && dir.join("runtime.min.js").is_file()
}

fn find_assets_upward(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let cand = dir.join("product").join("assets").join("sandbox");
        if has_sandbox_bundles(&cand) {
            return Some(cand);
        }
        let alt = dir.join("assets").join("sandbox");
        if has_sandbox_bundles(&alt) {
            return Some(alt);
        }
        cur = dir.parent();
    }
    None
}

pub fn resolve_sandbox_assets_dir() -> T2aResult<PathBuf> {
    if let Ok(env_dir) = std::env::var("T2A_SANDBOX_ASSETS_DIR") {
        let p = PathBuf::from(env_dir);
        if has_sandbox_bundles(&p) {
            return Ok(p);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(found) = find_assets_upward(&cwd) {
            return Ok(found);
        }
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(found) = find_assets_upward(manifest_dir) {
        return Ok(found);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if let Some(found) = find_assets_upward(parent) {
                return Ok(found);
            }
        }
    }
    Err(T2aError::NotFound(
        "could not locate product/assets/sandbox/{vendor.min.js,runtime.min.js}".to_string(),
    ))
}

pub(crate) fn load_sandbox_bundles() -> T2aResult<&'static SandboxBundles> {
    if let Some(cached) = BUNDLE_CACHE.get() {
        return Ok(cached);
    }
    let dir = resolve_sandbox_assets_dir()?;
    let vendor_js = Arc::new(std::fs::read(dir.join("vendor.min.js"))?);
    let runtime_js = Arc::new(std::fs::read(dir.join("runtime.min.js"))?);
    let basis_dir = dir.join("basis");
    let basis_js = basis_dir
        .join("basis_transcoder.js")
        .is_file()
        .then(|| std::fs::read(basis_dir.join("basis_transcoder.js")).map(Arc::new))
        .transpose()?;
    let basis_wasm = basis_dir
        .join("basis_transcoder.wasm")
        .is_file()
        .then(|| std::fs::read(basis_dir.join("basis_transcoder.wasm")).map(Arc::new))
        .transpose()?;
    let _ = BUNDLE_CACHE.set(SandboxBundles {
        vendor_js,
        runtime_js,
        basis_js,
        basis_wasm,
    });
    BUNDLE_CACHE
        .get()
        .ok_or_else(|| T2aError::Sandbox("failed to cache sandbox bundles".to_string()))
}

pub(crate) fn sanitize_user_rel_path(raw: &str) -> Option<String> {
    let cleaned = raw.replace('\\', "/");
    let mut parts = Vec::new();
    for seg in cleaned.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains('\0') {
            return None;
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

pub(crate) fn resolve_local_file(root: &Path, raw: &str) -> Option<(PathBuf, &'static str)> {
    let rel = sanitize_user_rel_path(raw)?;
    // WHY(invariant): `canonicalize` runs before `starts_with` so symlinks and junctions cannot escape the chosen root.
    let file = std::fs::canonicalize(root.join(rel)).ok()?;
    if !file.starts_with(root) || !file.is_file() {
        return None;
    }
    let ext = file.extension()?.to_str()?.to_ascii_lowercase();
    let content_type = match ext.as_str() {
        "json" => "application/json",
        "bin" => "application/octet-stream",
        "webp" => "image/webp",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ktx2" => "image/ktx2",
        "hdr" => "image/vnd.radiance",
        "exr" => "image/x-exr",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        _ => return None,
    };
    Some((file, content_type))
}

pub(crate) fn lookup_user_module(modules: &HashMap<String, String>, rel: &str) -> Option<String> {
    if let Some(code) = modules.get(rel) {
        return Some(code.clone());
    }
    for ext in [".js", ".mjs", ".ts", ".tsx", ".jsx"] {
        if let Some(code) = modules.get(&format!("{rel}{ext}")) {
            return Some(code.clone());
        }
    }
    for idx in ["index.js", "index.mjs", "index.ts", "index.tsx", "index.jsx"] {
        if let Some(code) = modules.get(&format!("{rel}/{idx}")) {
            return Some(code.clone());
        }
    }
    None
}
