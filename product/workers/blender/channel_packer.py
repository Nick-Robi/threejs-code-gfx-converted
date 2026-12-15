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

def read_image_rgba(image, cache=None):
    if image is None: return None
    key = image.name
    if cache is not None and key in cache: return cache[key]
    w, h = int(image.size[0]), int(image.size[1])
    if w <= 0 or h <= 0: return None
    buf = np.empty(w * h * 4, dtype=np.float32)
    image.pixels.foreach_get(buf)
    arr = buf.reshape((h, w, 4))
    if cache is not None: cache[key] = arr
    return arr

def _packed_png8_bytes(img, hw):
    pf = getattr(img, "packed_file", None) if img is not None else None
    if pf is None or (int(img.size[1]), int(img.size[0])) != hw: return None
    raw = bytes(pf.data)
    return raw if len(raw) >= 26 and raw[:8] == b"\x89PNG\r\n\x1a\n" and raw[12:16] == b"IHDR" and raw[24] == 8 else None

def _socket_png_passthrough(socket, hw):
    img, ch, fac = _trace_source(socket)
    return _packed_png8_bytes(img, hw) if (img is not None and ch is None and fac is None) else None

def _orm_png_passthrough(occ_sock, rgh_sock, met_sock, hw):
    o_img, o_ch, o_fac = _trace_source(occ_sock)
    r_img, r_ch, r_fac = _trace_source(rgh_sock)
    m_img, m_ch, m_fac = _trace_source(met_sock)
    if o_img is not None and o_img == r_img == m_img and (o_ch, r_ch, m_ch) == (0, 1, 2) and o_fac is None and r_fac is None and m_fac is None:
        return _packed_png8_bytes(o_img, hw)
    return None

def _srgb_to_linear(rgb):
    c = np.clip(rgb, 0.0, 1.0)
    return np.where(c <= 0.04045, c / 12.92, np.power((c + 0.055) / 1.055, 2.4))


def _linear_to_srgb(rgb):
    c = np.clip(rgb, 0.0, 1.0)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * np.power(c, 1.0 / 2.4) - 0.055)


def _box_downsample_rgba(arr, target_h, target_w):
    src_h, src_w = arr.shape[:2]
    dy = np.arange(target_h, dtype=np.int64)
    dx = np.arange(target_w, dtype=np.int64)
    y0 = (dy * src_h) // target_h
    y1 = np.minimum(src_h, np.maximum(y0 + 1, ((dy + 1) * src_h + target_h - 1) // target_h))
    x0 = (dx * src_w) // target_w
    x1 = np.minimum(src_w, np.maximum(x0 + 1, ((dx + 1) * src_w + target_w - 1) // target_w))
    counts = ((y1 - y0)[:, None] * (x1 - x0)[None, :]).astype(np.float64)
    out = np.empty((target_h, target_w, arr.shape[2]), dtype=np.float32)
    sat = np.zeros((src_h + 1, src_w + 1), dtype=np.float64)
    for c in range(arr.shape[2]):
        np.cumsum(arr[:, :, c], axis=0, dtype=np.float64, out=sat[1:, 1:])
        np.cumsum(sat[1:, 1:], axis=1, dtype=np.float64, out=sat[1:, 1:])
        box = sat[y1[:, None], x1[None, :]] - sat[y0[:, None], x1[None, :]] - sat[y1[:, None], x0[None, :]] + sat[y0[:, None], x0[None, :]]
        out[:, :, c] = (box / counts).astype(np.float32)
    return out


def resize_rgba(arr, target_h, target_w, is_normal=False, is_srgb=False):
    src_h, src_w = arr.shape[:2]
    if src_h == target_h and src_w == target_w: return arr
    # WHY(spec): Downscaling glTF sRGB and normal maps must box-average in linear light or unit-vector space to prevent aliasing.
    work = arr.astype(np.float32, copy=True)
    if is_normal:
        work[:, :, :3] = work[:, :, :3] * 2.0 - 1.0
    elif is_srgb:
        work[:, :, :3] = _srgb_to_linear(work[:, :, :3])
    if src_h > target_h or src_w > target_w:
        out = _box_downsample_rgba(work, target_h, target_w)
    else:
        ys, xs = np.linspace(0.0, src_h - 1.0, target_h, dtype=np.float32), np.linspace(0.0, src_w - 1.0, target_w, dtype=np.float32)
        y0, x0 = np.floor(ys).astype(np.int32), np.floor(xs).astype(np.int32)
        y1, x1 = np.minimum(y0 + 1, src_h - 1), np.minimum(x0 + 1, src_w - 1)
        wy, wx = (ys - y0)[:, None, None], (xs - x0)[None, :, None]
        out = (work[y0][:, x0] * (1.0 - wx) + work[y0][:, x1] * wx) * (1.0 - wy) + (work[y1][:, x0] * (1.0 - wx) + work[y1][:, x1] * wx) * wy
    if is_normal:
        out[:, :, :3] = (out[:, :, :3] / np.maximum(np.linalg.norm(out[:, :, :3], axis=2, keepdims=True), 1e-6)) * 0.5 + 0.5
        out[:, :, 3] = 1.0
    elif is_srgb:
        out[:, :, :3] = _linear_to_srgb(out[:, :, :3])
    return np.clip(out, 0.0, 1.0).astype(np.float32)

def clamp_resolution(arr, max_res, is_normal=False, is_srgb=False):
    h, w = arr.shape[:2]
    if max(h, w) <= max_res: return arr
    s = float(max_res) / float(max(h, w))
    return resize_rgba(arr, max(1, int(round(h * s))), max(1, int(round(w * s))), is_normal=is_normal, is_srgb=is_srgb)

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

def _save_rel(arr, tex_dir, fname, out_dir, cs="Non-Color", alpha=False, raw_png=None):
    out_path = os.path.join(tex_dir, fname)
    if raw_png is not None:
        os.makedirs(os.path.dirname(out_path), exist_ok=True)
        with open(out_path, "wb") as fh: fh.write(raw_png)
        return os.path.relpath(out_path, out_dir)
    return os.path.relpath(save_png(arr() if callable(arr) else arr, out_path, cs, alpha), out_dir)

def _extract_channel(socket, hw, default_val, cache=None):
    img, ch, fac = _trace_source(socket)
    rgba = read_image_rgba(img, cache) if img is not None else None
    if rgba is None: return np.full(hw, float(_socket_scalar(socket, default_val) if socket else default_val), dtype=np.float32)
    plane = resize_rgba(rgba, hw[0], hw[1])[:, :, ch if ch is not None else 0]
    if isinstance(fac, (int, float)): plane = plane * float(fac)
    elif isinstance(fac, tuple): plane = plane * float(fac[ch if ch is not None else 0])
    return np.clip(plane, 0.0, 1.0).astype(np.float32)

def _extract_rgba(socket, hw, default_rgba, is_normal=False, is_srgb=False, cache=None):
    img, _, fac = _trace_source(socket)
    rgba = read_image_rgba(img, cache) if img is not None else None
    if rgba is None:
        out = np.empty((hw[0], hw[1], 4), dtype=np.float32)
        out[:, :] = _socket_rgba(socket, default_rgba) if socket else default_rgba
        return out
    out = resize_rgba(rgba, hw[0], hw[1], is_normal=is_normal, is_srgb=is_srgb)
    if isinstance(fac, tuple) and not is_normal: out = out * np.array(fac, dtype=np.float32)[None, None, :]
    return np.clip(out, 0.0, 1.0).astype(np.float32)

def extract_material_channels(mat, safe_name=None, lazy=False):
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
    bc_sock = bsdf.inputs.get("Base Color") if bsdf else None
    nm_sock = bsdf.inputs.get("Normal") if bsdf else None
    rg_sock = bsdf.inputs.get("Roughness") if bsdf else None
    mt_sock = bsdf.inputs.get("Metallic") if bsdf else None
    em_sock = bsdf.inputs.get("Emission Color") if bsdf else None
    em_str = _socket_scalar(bsdf.inputs.get("Emission Strength"), 1.0) if (bsdf and "Emission Strength" in bsdf.inputs) else 1.0
    em_img, _, _ = _trace_source(em_sock)
    em_def = _socket_rgba(em_sock, (0.0, 0.0, 0.0, 1.0)) if em_sock else (0.0, 0.0, 0.0, 1.0)
    has_em = em_str > 0.0 and (em_img is not None or any(c > 1e-4 for c in em_def[:3]))
    cache = {}
    wrap = (lambda fn: fn) if lazy else (lambda fn: fn())
    return {
        "name": safe_name or sanitize_name(mat.name), "raw_name": mat.name, "resolution": [hw[1], hw[0]],
        "base_color": wrap(lambda: _extract_rgba(bc_sock, hw, (0.8, 0.8, 0.8, 1.0), is_srgb=True, cache=cache)),
        "normal_gl": wrap(lambda: _extract_rgba(nm_sock, hw, (0.5, 0.5, 1.0, 1.0), is_normal=True, cache=cache)),
        "ao": wrap(lambda: _extract_channel(occ_sock, hw, 1.0, cache=cache)),
        "roughness": wrap(lambda: _extract_channel(rg_sock, hw, 0.5, cache=cache)),
        "metallic": wrap(lambda: _extract_channel(mt_sock, hw, 0.0, cache=cache)),
        "emissive": (wrap(lambda: _extract_rgba(em_sock, hw, (0.0, 0.0, 0.0, 1.0), is_srgb=True, cache=cache)) if has_em else None),
        "raw_png": {
            "base_color": _socket_png_passthrough(bc_sock, hw),
            "normal_gl": _socket_png_passthrough(nm_sock, hw),
            "orm": _orm_png_passthrough(occ_sock, rg_sock, mt_sock, hw),
            "emissive": _socket_png_passthrough(em_sock, hw) if (has_em and abs(em_str - 1.0) <= 1e-4) else None,
        },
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

UNITY_POSTPROCESSOR = r"""#if UNITY_EDITOR
using System.IO; using System.Text.RegularExpressions;
using UnityEditor; using UnityEngine; using UnityEngine.Rendering;
public sealed class Three2AssetImportPostprocessor : AssetPostprocessor {
    public override uint GetVersion() => 1;
    string Folder => Path.GetDirectoryName(assetPath).Replace('\\', '/');
    bool IsBundle => Path.GetFileName(assetPath) == "asset_unity.fbx" && Directory.Exists(Folder + "/textures")
        && Directory.GetFiles(Folder + "/textures", "T_*_BaseMap.png").Length > 0;
    void OnPreprocessModel() {
        if (!IsBundle) return;
        var m = (ModelImporter)assetImporter;
        m.globalScale = 1f; m.useFileScale = true;
        m.importNormals = ModelImporterNormals.Import; m.importTangents = ModelImporterTangents.Import;
    }
    void OnPreprocessTexture() {
        var match = Regex.Match(assetPath, @"^(.+)/textures/(T_[A-Za-z0-9_]+)_(Normal_GL|MetallicSmoothness|MaskMap|AO)\.png$");
        if (!match.Success || !File.Exists(match.Groups[1].Value + "/asset_unity.fbx")
            || !File.Exists(Folder + "/" + match.Groups[2].Value + "_BaseMap.png")) return;
        var ti = (TextureImporter)assetImporter;
        if (match.Groups[3].Value == "Normal_GL") ti.textureType = TextureImporterType.NormalMap;
        ti.sRGBTexture = false;
    }
    void OnPreprocessMaterialDescription(UnityEditor.AssetImporters.MaterialDescription desc, Material mat, AnimationClip[] clips) {
        if (!IsBundle) return;
        string stem = Regex.Replace(mat.name.Trim(), "[^A-Za-z0-9_]+", "_").Trim('_');
        string prefix = Folder + "/textures/T_" + (stem == "" ? "Material" : stem) + "_";
        var pipeline = GraphicsSettings.currentRenderPipeline;
        bool hdrp = pipeline != null && pipeline.GetType().Name.Contains("HDRenderPipeline");
        var shader = Shader.Find(hdrp ? "HDRP/Lit" : pipeline == null ? "Standard" : "Universal Render Pipeline/Lit");
        if (!shader || !File.Exists(prefix + "BaseMap.png")) return;
        mat.shader = shader;
        bool Bind(string slot, string suffix) {
            var tex = AssetDatabase.LoadAssetAtPath<Texture2D>(prefix + suffix + ".png");
            if (!tex || !mat.HasProperty(slot)) return false;
            mat.SetTexture(slot, tex); return true;
        }
        Bind(hdrp ? "_BaseColorMap" : pipeline == null ? "_MainTex" : "_BaseMap", "BaseMap");
        mat.SetColor(pipeline == null ? "_Color" : "_BaseColor", Color.white);
        if (Bind(hdrp ? "_NormalMap" : "_BumpMap", "Normal_GL")) mat.EnableKeyword("_NORMALMAP");
        if (Bind(hdrp ? "_MaskMap" : "_MetallicGlossMap", hdrp ? "MaskMap" : "MetallicSmoothness")) {
            mat.EnableKeyword(hdrp ? "_MASKMAP" : pipeline == null ? "_METALLICGLOSSMAP" : "_METALLICSPECGLOSSMAP");
            mat.SetFloat(pipeline == null ? "_GlossMapScale" : "_Smoothness", 1f); mat.SetFloat("_Metallic", 1f);
        }
        if (!hdrp && Bind("_OcclusionMap", "AO") && pipeline != null) mat.EnableKeyword("_OCCLUSIONMAP");
        if (Bind(hdrp ? "_EmissiveColorMap" : "_EmissionMap", "Emissive")) {
            mat.EnableKeyword(hdrp ? "_EMISSIVE_COLOR_MAP" : "_EMISSION");
            mat.SetColor(hdrp ? "_EmissiveColor" : "_EmissionColor", Color.white);
        }
    }
}
#endif
"""

def _write_unity_postprocessor(out_dir):
    name = "Three2AssetFbxMaterialPostprocessor"
    path = os.path.join(out_dir, name + ".cs")
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(UNITY_POSTPROCESSOR.replace("Three2AssetImportPostprocessor", name))
    return path

def pack_ue5_textures(materials, out_dir):
    tex_dir, manifest, seen = os.path.join(out_dir, "textures"), {}, set()
    for mat in materials:
        ch = extract_material_channels(mat, _unique_name(mat.name, seen), lazy=True)
        raw = ch["raw_png"]
        stem, normal_dx = f"T_{ch['name']}", ch["normal_gl"]().copy()
        normal_dx[:, :, 1] = 1.0 - normal_dx[:, :, 1]
        mk_orm = lambda: np.stack([a := ch["ao"](), ch["roughness"](), ch["metallic"](), np.ones_like(a, dtype=np.float32)], axis=-1)
        entry = {
            "base_color": _save_rel(ch["base_color"], tex_dir, f"{stem}_BaseColor.png", out_dir, "sRGB", True, raw["base_color"]),
            "normal_dx": _save_rel(normal_dx, tex_dir, f"{stem}_Normal_DX.png", out_dir),
            "orm": _save_rel(mk_orm, tex_dir, f"{stem}_ORM.png", out_dir, raw_png=raw["orm"]),
        }
        if ch["emissive"] is not None: entry["emissive"] = _save_rel(ch["emissive"], tex_dir, f"{stem}_Emissive.png", out_dir, "sRGB", False, raw["emissive"])
        manifest[ch["name"]] = entry
    return {"materials": manifest, "import_script": _write_ue5_script(out_dir, manifest)}

def pack_unity_textures(materials, out_dir):
    tex_dir, manifest, seen = os.path.join(out_dir, "textures"), {}, set()
    for mat in materials:
        ch = extract_material_channels(mat, _unique_name(mat.name, seen), lazy=True)
        raw = ch["raw_png"]
        ao, rgh, met = ch["ao"](), ch["roughness"](), ch["metallic"]()
        stem, zeros, smooth = f"T_{ch['name']}", np.zeros_like(rgh, dtype=np.float32), 1.0 - rgh
        entry = {
            "base_map": _save_rel(ch["base_color"], tex_dir, f"{stem}_BaseMap.png", out_dir, "sRGB", True, raw["base_color"]),
            "normal_gl": _save_rel(ch["normal_gl"], tex_dir, f"{stem}_Normal_GL.png", out_dir, raw_png=raw["normal_gl"]),
            "urp_metallic_smoothness": _save_rel(np.stack([met, zeros, zeros, smooth], axis=-1), tex_dir, f"{stem}_MetallicSmoothness.png", out_dir, "Non-Color", True),
            "urp_ao": _save_rel(_gray(ao), tex_dir, f"{stem}_AO.png", out_dir),
            "hdrp_mask_map": _save_rel(np.stack([met, ao, zeros, smooth], axis=-1), tex_dir, f"{stem}_MaskMap.png", out_dir, "Non-Color", True),
        }
        if ch["emissive"] is not None: entry["emissive"] = _save_rel(ch["emissive"], tex_dir, f"{stem}_Emissive.png", out_dir, "sRGB", False, raw["emissive"])
        manifest[ch["name"]] = entry
    return {"materials": manifest, "postprocessor_script": _write_unity_postprocessor(out_dir)}

def pack_roblox_textures(materials, out_dir, max_res=1024):
    tex_dir, manifest, seen = os.path.join(out_dir, "textures"), {}, set()
    for mat in materials:
        ch = extract_material_channels(mat, _unique_name(mat.name, seen))
        p, bc = f"{ch['name']}_", clamp_resolution(ch["base_color"], max_res, is_srgb=True)
        nm, rg, mt = clamp_resolution(ch["normal_gl"], max_res, is_normal=True), clamp_resolution(_gray(ch["roughness"]), max_res), clamp_resolution(_gray(ch["metallic"]), max_res)
        entry = {
            "color_map": _save_rel(bc, tex_dir, f"{p}ColorMap.png", out_dir, "sRGB", True), "normal_map": _save_rel(nm, tex_dir, f"{p}NormalMap.png", out_dir),
            "roughness_map": _save_rel(rg, tex_dir, f"{p}RoughnessMap.png", out_dir), "metalness_map": _save_rel(mt, tex_dir, f"{p}MetalnessMap.png", out_dir),
            "resolution": [int(bc.shape[1]), int(bc.shape[0])],
        }
        if ch["emissive"] is not None:
            em = clamp_resolution(ch["emissive"], max_res, is_srgb=True)
            entry["emissive_mask"] = _save_rel(_gray(0.2126 * em[:, :, 0] + 0.7152 * em[:, :, 1] + 0.0722 * em[:, :, 2]), tex_dir, f"{p}EmissiveMask.png", out_dir)
        manifest[ch["name"]] = entry
    return {"materials": manifest, "max_res": int(max_res)}


def _node_is_normal_tex(img_node):
    return any(lk.to_node.type == "NORMAL_MAP" or lk.to_socket.name == "Normal" for out in img_node.outputs for lk in out.links)


def clone_materials_clamped(materials, max_res):
    mat_map, img_map, tmp_mats, tmp_imgs = {}, {}, [], []
    for mat in materials:
        nt = mat.node_tree if mat and mat.node_tree else None
        if not nt or not any(n.type == "TEX_IMAGE" and n.image is not None and max(int(n.image.size[0]), int(n.image.size[1])) > max_res for n in nt.nodes):
            continue
        m_copy = mat.copy()
        tmp_mats.append(m_copy)
        mat_map[mat] = m_copy
        for n in m_copy.node_tree.nodes:
            if n.type != "TEX_IMAGE" or n.image is None or max(int(n.image.size[0]), int(n.image.size[1])) <= max_res:
                continue
            orig_img, is_norm = n.image, _node_is_normal_tex(n)
            cs = orig_img.colorspace_settings.name
            is_srgb = (not is_norm) and (cs == "sRGB")
            key = (orig_img.name, is_norm, is_srgb)
            if key not in img_map:
                rgba = read_image_rgba(orig_img)
                if rgba is None:
                    continue
                clamped = clamp_resolution(rgba, max_res, is_normal=is_norm, is_srgb=is_srgb)
                ch, cw = int(clamped.shape[0]), int(clamped.shape[1])
                i_copy = bpy.data.images.new(f"__t2a_rbx_{orig_img.name}", cw, ch, alpha=True, is_data=(cs != "sRGB"))
                i_copy.colorspace_settings.name = cs
                i_copy.pixels.foreach_set(np.ascontiguousarray(np.clip(clamped, 0.0, 1.0), dtype=np.float32).ravel())
                i_copy.pack()
                tmp_imgs.append(i_copy)
                img_map[key] = i_copy
            n.image = img_map[key]
    return mat_map, tmp_mats, tmp_imgs
