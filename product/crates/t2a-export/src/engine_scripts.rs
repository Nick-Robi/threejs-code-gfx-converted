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
        while !seen.insert(candidate.clone()) {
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
    let lines = [
        "#if UNITY_EDITOR",
        "using System.IO;",
        "using System.Text.RegularExpressions;",
        "using UnityEditor;",
        "using UnityEngine;",
        "using UnityEngine.Rendering;",
        "",
        "public sealed class Three2AssetImportPostprocessor : AssetPostprocessor",
        "{",
        "    static string Sanitize(string name)",
        "    {",
        "        string s = Regex.Replace((name ?? \"Material\").Trim(), \"[^A-Za-z0-9_]+\", \"_\").Trim('_');",
        "        return string.IsNullOrEmpty(s) ? \"Material\" : s;",
        "    }",
        "",
        "    void OnPreprocessModel()",
        "    {",
        "        var m = (ModelImporter)assetImporter;",
        "        m.globalScale = 1f;",
        "        m.useFileScale = true;",
        "        m.importNormals = ModelImporterNormals.Import;",
        "        m.importTangents = ModelImporterTangents.Import;",
        "    }",
        "",
        "    void OnPreprocessTexture()",
        "    {",
        "        var ti = (TextureImporter)assetImporter;",
        "        string n = Path.GetFileNameWithoutExtension(assetPath);",
        "        if (n.EndsWith(\"_Normal_GL\"))",
        "        {",
        "            ti.textureType = TextureImporterType.NormalMap;",
        "            ti.sRGBTexture = false;",
        "        }",
        "        else if (n.EndsWith(\"_MetallicSmoothness\") || n.EndsWith(\"_MaskMap\") || n.EndsWith(\"_AO\"))",
        "        {",
        "            ti.sRGBTexture = false;",
        "        }",
        "    }",
        "",
        "    Material OnAssignMaterialModel(Material mat, Renderer r)",
        "    {",
        "        string texDir = Path.Combine(Path.GetDirectoryName(assetPath) ?? \"\", \"textures\");",
        "        string s = Sanitize(mat.name);",
        "        bool hdrp = GraphicsSettings.currentRenderPipeline != null",
        "            && GraphicsSettings.currentRenderPipeline.GetType().Name.Contains(\"HDRenderPipeline\");",
        "        Shader sh = Shader.Find(hdrp ? \"HDRP/Lit\" : \"Universal Render Pipeline/Lit\");",
        "        if (sh != null) mat.shader = sh;",
        "        Bind(mat, hdrp ? \"_BaseColorMap\" : \"_BaseMap\", texDir, $\"T_{s}_BaseMap.png\");",
        "        if (Bind(mat, hdrp ? \"_NormalMap\" : \"_BumpMap\", texDir, $\"T_{s}_Normal_GL.png\"))",
        "        {",
        "            mat.EnableKeyword(\"_NORMALMAP\");",
        "        }",
        "        if (hdrp)",
        "        {",
        "            if (Bind(mat, \"_MaskMap\", texDir, $\"T_{s}_MaskMap.png\")) mat.EnableKeyword(\"_MASKMAP\");",
        "            if (Bind(mat, \"_EmissiveColorMap\", texDir, $\"T_{s}_Emissive.png\"))",
        "            {",
        "                mat.EnableKeyword(\"_EMISSION\");",
        "                if (mat.HasProperty(\"_EmissiveColor\")) mat.SetColor(\"_EmissiveColor\", Color.white);",
        "            }",
        "        }",
        "        else",
        "        {",
        "            if (Bind(mat, \"_MetallicGlossMap\", texDir, $\"T_{s}_MetallicSmoothness.png\"))",
        "            {",
        "                mat.EnableKeyword(\"_METALLICSPECGLOSSMAP\");",
        "                if (mat.HasProperty(\"_Smoothness\")) mat.SetFloat(\"_Smoothness\", 1f);",
        "                if (mat.HasProperty(\"_Metallic\")) mat.SetFloat(\"_Metallic\", 1f);",
        "            }",
        "            Bind(mat, \"_OcclusionMap\", texDir, $\"T_{s}_AO.png\");",
        "            if (Bind(mat, \"_EmissionMap\", texDir, $\"T_{s}_Emissive.png\"))",
        "            {",
        "                mat.EnableKeyword(\"_EMISSION\");",
        "                if (mat.HasProperty(\"_EmissionColor\")) mat.SetColor(\"_EmissionColor\", Color.white);",
        "            }",
        "        }",
        "        return mat;",
        "    }",
        "",
        "    static bool Bind(Material m, string prop, string dir, string file)",
        "    {",
        "        string path = Path.Combine(dir, file).Replace(\"\\\\\", \"/\");",
        "        var tex = AssetDatabase.LoadAssetAtPath<Texture2D>(path);",
        "        if (tex == null || !m.HasProperty(prop)) return false;",
        "        m.SetTexture(prop, tex);",
        "        return true;",
        "    }",
        "}",
        "#endif",
    ];
    format!("{}\n", lines.join("\n"))
}

pub fn write_unity_import_postprocessor(out_dir: &Path) -> T2aResult<PathBuf> {
    fs::create_dir_all(out_dir)?;
    let path = out_dir.join("Three2AssetImportPostprocessor.cs");
    fs::write(&path, render_unity_import_postprocessor())?;
    Ok(path)
}
