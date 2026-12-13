use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::analyzer::analyze_code_capabilities;

fn resolve_local_import_file(base_dir: &Path, spec: &str) -> Option<PathBuf> {
    let raw = base_dir.join(spec);
    if raw.is_file() {
        return fs::canonicalize(&raw).ok();
    }
    for ext in ["ts", "tsx", "js", "jsx", "mjs"] {
        let mut os = raw.as_os_str().to_os_string();
        os.push(".");
        os.push(ext);
        let cand = PathBuf::from(os);
        if cand.is_file() {
            return fs::canonicalize(&cand).ok();
        }
    }
    for idx in ["index.ts", "index.tsx", "index.js", "index.jsx", "index.mjs"] {
        let cand = raw.join(idx);
        if cand.is_file() {
            return fs::canonicalize(&cand).ok();
        }
    }
    None
}

fn common_ancestor_dir(paths: &[PathBuf]) -> Option<PathBuf> {
    let first_parent = paths.first()?.parent()?;
    let mut prefix: Vec<Component<'_>> = first_parent.components().collect();
    for p in &paths[1..] {
        let comps: Vec<Component<'_>> = p.parent()?.components().collect();
        let common = prefix
            .iter()
            .zip(comps.iter())
            .take_while(|(a, b)| a == b)
            .count();
        prefix.truncate(common);
    }
    if prefix.is_empty() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in prefix {
        out.push(c.as_os_str());
    }
    Some(out)
}

fn path_to_posix_rel(path: &Path, root: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let segs: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if segs.is_empty() {
        None
    } else {
        Some(segs.join("/"))
    }
}

pub fn collect_imported_local_files(
    entry_path: &Path,
    source_code: &str,
) -> (String, BTreeMap<String, String>) {
    let fallback_name = entry_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("entry.js")
        .to_string();
    let Ok(entry_canon) = fs::canonicalize(entry_path) else {
        return (fallback_name, BTreeMap::new());
    };
    // WHY(invariant): Walk only imports from `analyze_code_capabilities` so unrelated sibling files never break transpilation.
    let mut visited: HashSet<PathBuf> = HashSet::from([entry_canon.clone()]);
    let mut collected: Vec<(PathBuf, String)> = Vec::new();
    let mut queue: VecDeque<(PathBuf, String)> =
        VecDeque::from([(entry_canon.clone(), source_code.to_string())]);

    while let Some((cur_path, cur_src)) = queue.pop_front() {
        let name_hint = cur_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("module.tsx");
        let Ok(analysis) = analyze_code_capabilities(&cur_src, name_hint) else {
            continue;
        };
        let Some(base_dir) = cur_path.parent() else {
            continue;
        };
        for spec in analysis.imports {
            if !spec.starts_with("./") && !spec.starts_with("../") {
                continue;
            }
            if collected.len() >= 64 {
                break;
            }
            let Some(resolved) = resolve_local_import_file(base_dir, &spec) else {
                continue;
            };
            if !visited.insert(resolved.clone()) {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&resolved) {
                collected.push((resolved.clone(), text.clone()));
                queue.push_back((resolved, text));
            }
        }
    }

    if collected.is_empty() {
        return (fallback_name, BTreeMap::new());
    }
    let mut all_paths = Vec::with_capacity(collected.len() + 1);
    all_paths.push(entry_canon.clone());
    for (p, _) in &collected {
        all_paths.push(p.clone());
    }
    let Some(root) = common_ancestor_dir(&all_paths) else {
        return (fallback_name, BTreeMap::new());
    };
    let entry_rel = path_to_posix_rel(&entry_canon, &root).unwrap_or(fallback_name);
    let mut extra_files = BTreeMap::new();
    for (p, text) in collected {
        if let Some(rel) = path_to_posix_rel(&p, &root) {
            extra_files.insert(rel, text);
        }
    }
    (entry_rel, extra_files)
}
