import json, os, re
import bpy
import numpy as np

CHANNEL_INDEX = {"Red": 0, "Green": 1, "Blue": 2, "R": 0, "G": 1, "B": 2}

def sanitize_name(name):
    return re.sub(r"[^A-Za-z0-9_]+", "_", (name or "Material").strip()).strip("_") or "Material"

def _unique_name(name, seen):
    base, idx = sanitize_name(name), 2
    cand = base
    while cand in seen:
        cand, idx = f"{base}_{idx}", idx + 1
    seen.add(cand)
    return cand

def _socket_scalar(sock, fallback=1.0):
    val = getattr(sock, "default_value", fallback)
    return float(val[0]) if hasattr(val, "__len__") else float(val)

def _socket_rgba(sock, fallback=(1.0, 1.0, 1.0, 1.0)):
    val = getattr(sock, "default_value", fallback)
    return tuple(([float(x) for x in val] + [1.0, 1.0, 1.0, 1.0])[:4]) if hasattr(val, "__len__") else (float(val), float(val), float(val), 1.0)

def _trace_source(socket, depth=8):
    if socket is None or not socket.is_linked or depth <= 0: return None, None, None
    link = socket.links[0]
    node, from_sock = link.from_node, link.from_socket
    if node.type == "TEX_IMAGE": return node.image, None, None
    if node.type in ("SEPARATE_COLOR", "SEPARATE_RGB"):
        img, _, factor = _trace_source(node.inputs[0], depth - 1)
        return img, CHANNEL_INDEX.get(from_sock.name, 0), factor
    if node.type == "NORMAL_MAP": return _trace_source(node.inputs.get("Color"), depth - 1)
    if node.type == "MATH" and node.operation == "MULTIPLY":
        for li, ci in ((0, 1), (1, 0)):
            if node.inputs[li].is_linked:
                img, ch, fac = _trace_source(node.inputs[li], depth - 1)
                mul = _socket_scalar(node.inputs[ci], 1.0)
                return img, ch, (mul if fac is None else fac * mul)
    if node.type == "MIX" and getattr(node, "blend_type", "") == "MULTIPLY":
        a_in = node.inputs.get("A") or node.inputs.get("Color1") or node.inputs[6]
        b_in = node.inputs.get("B") or node.inputs.get("Color2") or node.inputs[7]
        for ls, cs in ((a_in, b_in), (b_in, a_in)):
            if ls.is_linked:
                img, ch, _ = _trace_source(ls, depth - 1)
                return img, ch, _socket_rgba(cs)
    for inp in node.inputs:
        if inp.is_linked:
            res = _trace_source(inp, depth - 1)
            if res[0] is not None: return res
    return None, None, None

def read_image_rgba(image):
    w, h = int(image.size[0]), int(image.size[1])
    if w <= 0 or h <= 0: return None
    buf = np.empty(w * h * 4, dtype=np.float32)
    image.pixels.foreach_get(buf)
    return buf.reshape((h, w, 4))

def resize_rgba(arr, target_h, target_w, is_normal=False):
    src_h, src_w = arr.shape[:2]
    if src_h == target_h and src_w == target_w: return arr
    ys, xs = np.linspace(0.0, src_h - 1.0, target_h, dtype=np.float32), np.linspace(0.0, src_w - 1.0, target_w, dtype=np.float32)
    y0, x0 = np.floor(ys).astype(np.int32), np.floor(xs).astype(np.int32)
    y1, x1 = np.minimum(y0 + 1, src_h - 1), np.minimum(x0 + 1, src_w - 1)
    wy, wx = (ys - y0)[:, None, None], (xs - x0)[None, :, None]
    out = (arr[y0][:, x0] * (1.0 - wx) + arr[y0][:, x1] * wx) * (1.0 - wy) + (arr[y1][:, x0] * (1.0 - wx) + arr[y1][:, x1] * wx) * wy
    if is_normal:
        xyz, out = out[:, :, :3] * 2.0 - 1.0, out.copy()
        out[:, :, :3] = (xyz / np.maximum(np.linalg.norm(xyz, axis=2, keepdims=True), 1e-6)) * 0.5 + 0.5
        out[:, :, 3] = 1.0
    return np.clip(out, 0.0, 1.0).astype(np.float32)

def clamp_resolution(arr, max_res, is_normal=False):
    h, w = arr.shape[:2]
    if max(h, w) <= max_res: return arr
    s = float(max_res) / float(max(h, w))
    return resize_rgba(arr, max(1, int(round(h * s))), max(1, int(round(w * s))), is_normal=is_normal)

def save_png(arr_rgba, out_path, colorspace="Non-Color", alpha=True):
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    h, w = int(arr_rgba.shape[0]), int(arr_rgba.shape[1])
    img = bpy.data.images.new("__t2a_tmp_export__", w, h, alpha=alpha, is_data=(colorspace != "sRGB"))
    try:
        img.colorspace_settings.name = colorspace
        img.pixels.foreach_set(np.ascontiguousarray(np.clip(arr_rgba, 0.0, 1.0), dtype=np.float32).ravel())
        img.filepath_raw, img.file_format = out_path, "PNG"
        img.save()
    finally:
        bpy.data.images.remove(img)
    return out_path

def _save_rel(arr, tex_dir, fname, out_dir, cs="Non-Color", alpha=False):
    return os.path.relpath(save_png(arr, os.path.join(tex_dir, fname), cs, alpha), out_dir)

def _extract_channel(socket, hw, default_val):
    img, ch, fac = _trace_source(socket)
    rgba = read_image_rgba(img) if img is not None else None
    if rgba is None: return np.full(hw, float(_socket_scalar(socket, default_val) if socket else default_val), dtype=np.float32)
    plane = resize_rgba(rgba, hw[0], hw[1])[:, :, ch if ch is not None else 0]
    if isinstance(fac, (int, float)): plane = plane * float(fac)
    elif isinstance(fac, tuple): plane = plane * float(fac[ch if ch is not None else 0])
    return np.clip(plane, 0.0, 1.0).astype(np.float32)

def _extract_rgba(socket, hw, default_rgba, is_normal=False):
    img, _, fac = _trace_source(socket)
    rgba = read_image_rgba(img) if img is not None else None
    if rgba is None:
        out = np.empty((hw[0], hw[1], 4), dtype=np.float32)
        out[:, :] = _socket_rgba(socket, default_rgba) if socket else default_rgba
        return out
    out = resize_rgba(rgba, hw[0], hw[1], is_normal=is_normal)
    if isinstance(fac, tuple) and not is_normal: out = out * np.array(fac, dtype=np.float32)[None, None, :]
    return np.clip(out, 0.0, 1.0).astype(np.float32)

def extract_material_channels(mat, safe_name=None):
    nt = mat.node_tree if mat and mat.node_tree else None
    bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None) if nt else None
    occ_sock = next((n.inputs["Occlusion"] for n in nt.nodes if n.type == "GROUP" and n.node_tree and "Occlusion" in n.inputs), None) if nt else None
    keys = ("Base Color", "Normal", "Roughness", "Metallic", "Emission Color")
    sockets = [bsdf.inputs[k] for k in keys if bsdf and k in bsdf.inputs] + ([occ_sock] if occ_sock else [])
    max_h, max_w, found_tex = 64, 64, False
    for s in sockets:
        img, _, _ = _trace_source(s)
        if img is not None and img.size[0] > 0 and img.size[1] > 0:
            found_tex, max_w, max_h = True, max(max_w, int(img.size[0])), max(max_h, int(img.size[1]))
    hw = (max_h, max_w) if found_tex else (64, 64)
    em_sock = bsdf.inputs.get("Emission Color") if bsdf else None
    em_str = _socket_scalar(bsdf.inputs.get("Emission Strength"), 1.0) if (bsdf and "Emission Strength" in bsdf.inputs) else 1.0
    em_img, _, _ = _trace_source(em_sock)
    em_def = _socket_rgba(em_sock, (0.0, 0.0, 0.0, 1.0)) if em_sock else (0.0, 0.0, 0.0, 1.0)
    has_em = em_str > 0.0 and (em_img is not None or any(c > 1e-4 for c in em_def[:3]))
    return {
        "name": safe_name or sanitize_name(mat.name), "raw_name": mat.name, "resolution": [hw[1], hw[0]],
        "base_color": _extract_rgba(bsdf.inputs.get("Base Color") if bsdf else None, hw, (0.8, 0.8, 0.8, 1.0)),
        "normal_gl": _extract_rgba(bsdf.inputs.get("Normal") if bsdf else None, hw, (0.5, 0.5, 1.0, 1.0), is_normal=True),
        "ao": _extract_channel(occ_sock, hw, 1.0), "roughness": _extract_channel(bsdf.inputs.get("Roughness") if bsdf else None, hw, 0.5),
        "metallic": _extract_channel(bsdf.inputs.get("Metallic") if bsdf else None, hw, 0.0),
        "emissive": _extract_rgba(em_sock, hw, (0.0, 0.0, 0.0, 1.0)) if has_em else None,
    }

def _gray(plane):
    return np.stack([plane, plane, plane, np.ones_like(plane, dtype=np.float32)], axis=-1)

def _write_ue5_script(out_dir, manifest):
    lines = [
        "import json, os, unreal",
        f"MANIFEST = json.loads({json.dumps(manifest)!r})",
        "def run_import(dest_root='/Game/Three2Asset'):",
        "    tools, base_dir, tasks = unreal.AssetToolsHelpers.get_asset_tools(), os.path.dirname(os.path.abspath(__file__)), []",
        "    for mat_name, maps in MANIFEST.items():",
        "        for slot, rel_path in maps.items():",
        "            t = unreal.AssetImportTask()",
        "            t.filename, t.destination_path = os.path.join(base_dir, rel_path), f'{dest_root}/Textures'",
        "            t.automated = t.replace_existing = t.save = True; tasks.append((mat_name, slot, t))",
        "    tools.import_asset_tasks([x[2] for x in tasks])",
        "    for _, slot, task in tasks:",
        "        for p in task.imported_object_paths:",
        "            tex = unreal.EditorAssetLibrary.load_asset(p)",
        "            if not isinstance(tex, unreal.Texture2D): continue",
        "            if slot == 'orm': tex.srgb, tex.compression_settings = False, unreal.TextureCompressionSettings.TC_MASKS",
        "            elif slot == 'normal_dx': tex.srgb, tex.flip_green_channel, tex.compression_settings = False, False, unreal.TextureCompressionSettings.TC_NORMALMAP",
        "            unreal.EditorAssetLibrary.save_loaded_asset(tex)",
        "    return len(tasks)",
        "if __name__ == '__main__': run_import()",
    ]
    path = os.path.join(out_dir, "ue5_interchange_import.py")
    with open(path, "w", encoding="utf-8") as fh: fh.write("\n".join(lines) + "\n")
    return path

def _write_unity_postprocessor(out_dir):
    lines = [
        "#if UNITY_EDITOR",
        "using System.IO; using System.Text.RegularExpressions; using UnityEditor; using UnityEngine; using UnityEngine.Rendering;",
        "public sealed class Three2AssetFbxMaterialPostprocessor : AssetPostprocessor {",
        "    static string Sanitize(string name) { string s = Regex.Replace((name ?? \"Material\").Trim(), \"[^A-Za-z0-9_]+\", \"_\").Trim('_'); return string.IsNullOrEmpty(s) ? \"Material\" : s; }",
        "    void OnPreprocessModel() { var m = (ModelImporter)assetImporter; m.globalScale = 1f; m.useFileScale = true; m.importNormals = ModelImporterNormals.Import; m.importTangents = ModelImporterTangents.Import; }",
        "    void OnPreprocessTexture() {",
        "        var ti = (TextureImporter)assetImporter; string n = Path.GetFileNameWithoutExtension(assetPath);",
        "        if (n.EndsWith(\"_Normal_GL\")) { ti.textureType = TextureImporterType.NormalMap; ti.sRGBTexture = false; }",
        "        else if (n.EndsWith(\"_MetallicSmoothness\") || n.EndsWith(\"_MaskMap\") || n.EndsWith(\"_AO\")) ti.sRGBTexture = false;",
        "    }",
        "    Material OnAssignMaterialModel(Material mat, Renderer r) {",
        "        string texDir = Path.Combine(Path.GetDirectoryName(assetPath) ?? \"\", \"textures\"); string s = Sanitize(mat.name);",
        "        bool hdrp = GraphicsSettings.currentRenderPipeline != null && GraphicsSettings.currentRenderPipeline.GetType().Name.Contains(\"HDRenderPipeline\");",
        "        Shader sh = Shader.Find(hdrp ? \"HDRP/Lit\" : \"Universal Render Pipeline/Lit\"); if (sh != null) mat.shader = sh;",
        "        Bind(mat, hdrp ? \"_BaseColorMap\" : \"_BaseMap\", texDir, $\"T_{s}_BaseMap.png\");",
        "        if (Bind(mat, hdrp ? \"_NormalMap\" : \"_BumpMap\", texDir, $\"T_{s}_Normal_GL.png\")) mat.EnableKeyword(\"_NORMALMAP\");",
        "        if (hdrp) {",
        "            if (Bind(mat, \"_MaskMap\", texDir, $\"T_{s}_MaskMap.png\")) mat.EnableKeyword(\"_MASKMAP\");",
        "            if (Bind(mat, \"_EmissiveColorMap\", texDir, $\"T_{s}_Emissive.png\")) { mat.EnableKeyword(\"_EMISSION\"); if (mat.HasProperty(\"_EmissiveColor\")) mat.SetColor(\"_EmissiveColor\", Color.white); }",
        "        } else {",
        "            if (Bind(mat, \"_MetallicGlossMap\", texDir, $\"T_{s}_MetallicSmoothness.png\")) { mat.EnableKeyword(\"_METALLICSPECGLOSSMAP\"); if (mat.HasProperty(\"_Smoothness\")) mat.SetFloat(\"_Smoothness\", 1f); if (mat.HasProperty(\"_Metallic\")) mat.SetFloat(\"_Metallic\", 1f); }",
        "            Bind(mat, \"_OcclusionMap\", texDir, $\"T_{s}_AO.png\");",
        "            if (Bind(mat, \"_EmissionMap\", texDir, $\"T_{s}_Emissive.png\")) { mat.EnableKeyword(\"_EMISSION\"); if (mat.HasProperty(\"_EmissionColor\")) mat.SetColor(\"_EmissionColor\", Color.white); }",
        "        }",
        "        return mat;",
        "    }",
        "    static bool Bind(Material m, string p, string d, string f) { var t = AssetDatabase.LoadAssetAtPath<Texture2D>(Path.Combine(d, f).Replace(\"\\\\\", \"/\")); if (t == null || !m.HasProperty(p)) return false; m.SetTexture(p, t); return true; }",
        "}",
        "#endif",
    ]
    path = os.path.join(out_dir, "Three2AssetFbxMaterialPostprocessor.cs")
    with open(path, "w", encoding="utf-8") as fh: fh.write("\n".join(lines) + "\n")
    return path

def pack_ue5_textures(materials, out_dir):
    tex_dir, manifest, seen = os.path.join(out_dir, "textures"), {}, set()
    for mat in materials:
        ch = extract_material_channels(mat, _unique_name(mat.name, seen))
        stem, normal_dx = f"T_{ch['name']}", ch["normal_gl"].copy()
        normal_dx[:, :, 1] = 1.0 - normal_dx[:, :, 1]
        orm = np.stack([ch["ao"], ch["roughness"], ch["metallic"], np.ones_like(ch["ao"], dtype=np.float32)], axis=-1)
        entry = {"base_color": _save_rel(ch["base_color"], tex_dir, f"{stem}_BaseColor.png", out_dir, "sRGB", True), "normal_dx": _save_rel(normal_dx, tex_dir, f"{stem}_Normal_DX.png", out_dir), "orm": _save_rel(orm, tex_dir, f"{stem}_ORM.png", out_dir)}
        if ch["emissive"] is not None: entry["emissive"] = _save_rel(ch["emissive"], tex_dir, f"{stem}_Emissive.png", out_dir, "sRGB", False)
        manifest[ch["name"]] = entry
    return {"materials": manifest, "import_script": _write_ue5_script(out_dir, manifest)}

def pack_unity_textures(materials, out_dir):
    tex_dir, manifest, seen = os.path.join(out_dir, "textures"), {}, set()
    for mat in materials:
        ch = extract_material_channels(mat, _unique_name(mat.name, seen))
        stem, zeros, smooth = f"T_{ch['name']}", np.zeros_like(ch["roughness"], dtype=np.float32), 1.0 - ch["roughness"]
        entry = {
            "base_map": _save_rel(ch["base_color"], tex_dir, f"{stem}_BaseMap.png", out_dir, "sRGB", True),
            "normal_gl": _save_rel(ch["normal_gl"], tex_dir, f"{stem}_Normal_GL.png", out_dir),
            "urp_metallic_smoothness": _save_rel(np.stack([ch["metallic"], zeros, zeros, smooth], axis=-1), tex_dir, f"{stem}_MetallicSmoothness.png", out_dir, "Non-Color", True),
            "urp_ao": _save_rel(_gray(ch["ao"]), tex_dir, f"{stem}_AO.png", out_dir),
            "hdrp_mask_map": _save_rel(np.stack([ch["metallic"], ch["ao"], zeros, smooth], axis=-1), tex_dir, f"{stem}_MaskMap.png", out_dir, "Non-Color", True),
        }
        if ch["emissive"] is not None: entry["emissive"] = _save_rel(ch["emissive"], tex_dir, f"{stem}_Emissive.png", out_dir, "sRGB", False)
        manifest[ch["name"]] = entry
    return {"materials": manifest, "postprocessor_script": _write_unity_postprocessor(out_dir)}

def pack_roblox_textures(materials, out_dir, max_res=1024):
    tex_dir, manifest, seen = os.path.join(out_dir, "textures"), {}, set()
    for mat in materials:
        ch = extract_material_channels(mat, _unique_name(mat.name, seen))
        p, bc = f"{ch['name']}_", clamp_resolution(ch["base_color"], max_res)
        nm, rg, mt = clamp_resolution(ch["normal_gl"], max_res, is_normal=True), clamp_resolution(_gray(ch["roughness"]), max_res), clamp_resolution(_gray(ch["metallic"]), max_res)
        entry = {
            "color_map": _save_rel(bc, tex_dir, f"{p}ColorMap.png", out_dir, "sRGB", True), "normal_map": _save_rel(nm, tex_dir, f"{p}NormalMap.png", out_dir),
            "roughness_map": _save_rel(rg, tex_dir, f"{p}RoughnessMap.png", out_dir), "metalness_map": _save_rel(mt, tex_dir, f"{p}MetalnessMap.png", out_dir),
            "resolution": [int(bc.shape[1]), int(bc.shape[0])],
        }
        if ch["emissive"] is not None:
            em = clamp_resolution(ch["emissive"], max_res)
            entry["emissive_mask"] = _save_rel(_gray(0.2126 * em[:, :, 0] + 0.7152 * em[:, :, 1] + 0.0722 * em[:, :, 2]), tex_dir, f"{p}EmissiveMask.png", out_dir)
        manifest[ch["name"]] = entry
    return {"materials": manifest, "max_res": int(max_res)}
