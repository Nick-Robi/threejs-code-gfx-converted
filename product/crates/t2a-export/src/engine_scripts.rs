use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use t2a_types::T2aResult;

pub fn sanitize_material_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_under = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
            prev_under = false;
        } else if !prev_under && !out.is_empty() {
            out.push('_');
            prev_under = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "Material".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn allocate_unique_material_names<'a>(
    raw_names: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for raw in raw_names {
        let base = sanitize_material_stem(raw);
        let mut candidate = base.clone();
        let mut suffix = 2u32;
        while !seen.insert(candidate.to_ascii_lowercase()) {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        result.push(candidate);
    }
    result
}

pub fn render_ue5_interchange_script(
    manifest: &BTreeMap<String, BTreeMap<String, String>>,
) -> T2aResult<String> {
    let manifest_json = serde_json::to_string(manifest)?;
    let escaped_json = serde_json::to_string(&manifest_json)?;
    let lines = [
        "import json, os, unreal".to_string(),
        format!("MANIFEST = json.loads({escaped_json})"),
        "def run_import(dest_root='/Game/Three2Asset'):".to_string(),
        "    tools = unreal.AssetToolsHelpers.get_asset_tools()".to_string(),
        "    base_dir = os.path.dirname(os.path.abspath(__file__))".to_string(),
        "    tasks = []".to_string(),
        "    for mat_name, maps in MANIFEST.items():".to_string(),
        "        for slot, rel_path in maps.items():".to_string(),
        "            t = unreal.AssetImportTask()".to_string(),
        "            t.filename = os.path.join(base_dir, rel_path)".to_string(),
        "            t.destination_path = f'{dest_root}/Textures'".to_string(),
        "            t.automated = True".to_string(),
        "            t.replace_existing = True".to_string(),
        "            t.save = True".to_string(),
        "            tasks.append((mat_name, slot, t))".to_string(),
        "    tools.import_asset_tasks([x[2] for x in tasks])".to_string(),
        "    for _, slot, task in tasks:".to_string(),
        "        for p in task.imported_object_paths:".to_string(),
        "            tex = unreal.EditorAssetLibrary.load_asset(p)".to_string(),
        "            if not isinstance(tex, unreal.Texture2D):".to_string(),
        "                continue".to_string(),
        "            if slot == 'orm':".to_string(),
        "                tex.srgb = False".to_string(),
        "                tex.compression_settings = unreal.TextureCompressionSettings.TC_MASKS".to_string(),
        "            elif slot == 'normal_dx':".to_string(),
        "                tex.srgb = False".to_string(),
        "                tex.flip_green_channel = False".to_string(),
        "                tex.compression_settings = unreal.TextureCompressionSettings.TC_NORMALMAP".to_string(),
        "            unreal.EditorAssetLibrary.save_loaded_asset(tex)".to_string(),
        "    return len(tasks)".to_string(),
        "if __name__ == '__main__':".to_string(),
        "    run_import()".to_string(),
    ];
    Ok(format!("{}\n", lines.join("\n")))
}

pub fn write_ue5_interchange_script(
    out_dir: &Path,
    manifest: &BTreeMap<String, BTreeMap<String, String>>,
) -> T2aResult<PathBuf> {
    fs::create_dir_all(out_dir)?;
    let path = out_dir.join("ue5_interchange_import.py");
    let content = render_ue5_interchange_script(manifest)?;
    fs::write(&path, content)?;
    Ok(path)
}

pub fn render_unity_import_postprocessor() -> String {
    // WHY(invariant): The Blender worker and native exporter must emit the same callbacks from `UNITY_POSTPROCESSOR`.
    let worker = include_str!("../../../workers/blender/channel_packer.py");
    let (_, literal) = worker
        .split_once("UNITY_POSTPROCESSOR = r\"\"\"")
        .expect("missing Unity postprocessor template");
    let (script, _) = literal
        .split_once("\"\"\"")
        .expect("unterminated Unity postprocessor template");
    script.replace("\r\n", "\n")
}

pub fn write_unity_import_postprocessor(out_dir: &Path) -> T2aResult<PathBuf> {
    // WHY(invariant): Unity skips `Editor~` on import so only the project-wide copy registers `PrefabMenu`.
    let editor = out_dir.join("Editor~");
    fs::create_dir_all(&editor)?;
    let prefab = include_str!("../../../workers/unity/Editor/Three2AssetPrefab.cs");
    fs::write(editor.join("Three2AssetPrefab.cs"), prefab.replace("\r\n", "\n"))?;
    fs::write(out_dir.join("INSTALL.txt"), UNITY_INSTALL)?;
    let path = out_dir.join("Three2AssetImportPostprocessor.cs");
    fs::write(&path, render_unity_import_postprocessor())?;
    Ok(path)
}

const UNITY_INSTALL: &str = "Unity 6\n\
Keep this bundle outside Assets. Review the two editor scripts before installing them.\n\
Once per project, copy Three2AssetImportPostprocessor.cs and Editor~/Three2AssetPrefab.cs\n\
to Assets/Editor. Skip existing copies. Wait for compilation.\n\
For each pack, copy only asset_unity.fbx and the textures folder with its PNG maps\n\
into a new folder under Assets. Do not copy additional scripts or the whole bundle.\n\
Select one or more FBX files in the Project window, then choose\n\
Assets/Three2Asset/Create Prefab from Selected FBX. A new prefab appears beside each FBX.\n\
Keep the FBX, textures and any generated Humanoid Avatar .asset with the prefab.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_packs_supply_one_installable_editor_menu() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out")
            .join(format!("d2-verify-export-{}", std::process::id()));
        fs::create_dir_all(root.parent().unwrap()).unwrap();
        fs::create_dir(&root).unwrap();
        let mut hashes = HashSet::new();
        for pack in ["first", "second"] {
            let export = root.join(pack);
            let bundle = export.join("presets/unity");
            let importer = write_unity_import_postprocessor(&bundle).unwrap();
            assert_eq!(fs::read_to_string(importer).unwrap(), render_unity_import_postprocessor());
            let script = fs::read_to_string(bundle.join("Editor~/Three2AssetPrefab.cs")).unwrap();
            let install = fs::read_to_string(bundle.join("INSTALL.txt")).unwrap();
            assert!(script.contains("[MenuItem(PrefabMenu)]"));
            assert!(script.contains("PrefabUtility.SaveAsPrefabAsset"));
            assert!(install.contains("Assets/Three2Asset/Create Prefab from Selected FBX"));
            assert!(install.contains("Once per project"));
            assert!(!bundle.join("Editor/Three2AssetPrefab.cs").exists());
            let zip = crate::package_deterministic_zip(&export, &export.join("bundle.zip")).unwrap();
            assert!(zip.included_files.iter().any(|p| p == "presets/unity/Editor~/Three2AssetPrefab.cs"));
            hashes.insert(zip.sha256);
        }
        assert_eq!(hashes.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
