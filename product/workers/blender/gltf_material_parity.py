import argparse
import json
import math
import os
import struct
import sys

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)
from gltf_material_matching import _assignment_losses, _entry, base_material_name, match_materials
from gltf_texture_rebind import TextureCopier, read_glb, texture_max_dim, write_glb

GLB_MAGIC = 0x46546C67
CORE_DEFAULTS = {
    ("doubleSided",): False,
    ("alphaMode",): "OPAQUE",
    ("emissiveFactor",): [0.0, 0.0, 0.0],
    ("pbrMetallicRoughness", "baseColorFactor"): [1.0, 1.0, 1.0, 1.0],
    ("pbrMetallicRoughness", "metallicFactor"): 1.0,
    ("pbrMetallicRoughness", "roughnessFactor"): 1.0,
}
EXT_DEFAULTS = {
    "KHR_materials_clearcoat": {"clearcoatFactor": 0.0, "clearcoatRoughnessFactor": 0.0},
    "KHR_materials_transmission": {"transmissionFactor": 0.0},
    "KHR_materials_ior": {"ior": 1.5},
    "KHR_materials_volume": {"thicknessFactor": 0.0, "attenuationDistance": math.inf, "attenuationColor": [1.0, 1.0, 1.0]},
    "KHR_materials_sheen": {"sheenColorFactor": [0.0, 0.0, 0.0], "sheenRoughnessFactor": 0.0},
    "KHR_materials_iridescence": {
        "iridescenceFactor": 0.0, "iridescenceIor": 1.3,
        "iridescenceThicknessMinimum": 100.0, "iridescenceThicknessMaximum": 400.0,
    },
    "KHR_materials_anisotropy": {"anisotropyStrength": 0.0, "anisotropyRotation": 0.0},
    "KHR_materials_specular": {"specularFactor": 1.0, "specularColorFactor": [1.0, 1.0, 1.0]},
    "KHR_materials_emissive_strength": {"emissiveStrength": 1.0},
    "KHR_materials_dispersion": {"dispersion": 0.0},
}
EXT_GATES = {
    "KHR_materials_clearcoat": "clearcoatFactor",
    "KHR_materials_sheen": None,
    "KHR_materials_iridescence": "iridescenceFactor",
    "KHR_materials_anisotropy": "anisotropyStrength",
}
CORE_TEXTURE_SLOTS = (
    ("pbrMetallicRoughness", "baseColorTexture"), ("pbrMetallicRoughness", "metallicRoughnessTexture"),
    ("normalTexture",), ("occlusionTexture",), ("emissiveTexture",),
)
TEXTURE_SCALARS = {"texCoord": 0, "scale": 1.0, "strength": 1.0}
TEXTURE_SCALAR_SLOTS = {"texCoord": None, "scale": "ormalTexture", "strength": "occlusionTexture"}
SAMPLER_DEFAULTS = {"wrapS": 10497, "wrapT": 10497, "magFilter": None, "minFilter": None}
TRANSFORM_DEFAULTS = {"offset": [0.0, 0.0], "rotation": 0.0, "scale": [1.0, 1.0]}
UNLIT = ("extensions", "KHR_materials_unlit")
REL_TOL = 2e-5
PATH_SEP = "/"
BLENDER_GLB_PRESETS = ("roblox/asset_roblox.glb", "roblox/asset_roblox_opt.glb")


def read_glb_json(path):
    with open(path, "rb") as fh:
        head = fh.read(20)
        if len(head) < 20 or struct.unpack_from("<I", head, 0)[0] != GLB_MAGIC or head[16:20] != b"JSON":
            raise ValueError(f"Not a GLB container: {path}")
        return json.loads(fh.read(struct.unpack_from("<I", head, 12)[0]).decode("utf-8"))


def write_glb_json(path, doc):
    with open(path, "rb") as fh:
        raw = fh.read()
    jlen = struct.unpack_from("<I", raw, 12)[0]
    body = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    body += b" " * ((4 - (len(body) % 4)) % 4)
    tail = raw[20 + jlen :]
    with open(path, "wb") as fh:
        fh.write(struct.pack("<III", GLB_MAGIC, 2, 20 + len(body) + len(tail)) + struct.pack("<I4s", len(body), b"JSON") + body + tail)


def _get(node, path):
    for key in path:
        if not isinstance(node, dict) or key not in node:
            return None
        node = node[key]
    return node


def _valid_sources(doc, texture):
    sources = [texture["source"]] if "source" in texture else []
    extensions = texture.get("extensions", {})
    if not isinstance(extensions, dict):
        return False
    for name in ("KHR_texture_basisu", "EXT_texture_webp", "EXT_texture_avif", "MSFT_texture_dds"):
        if name in extensions:
            sources.append(_get(extensions, (name, "source")))
    return bool(sources) and all(_entry(doc, "images", idx) is not None for idx in sources)


def _texture_signature(doc, info, out, path):
    out[path + ("#bound",)] = False
    if info is None:
        return
    tex = _entry(doc, "textures", _get(info, ("index",)))
    smp = _entry(doc, "samplers", tex["sampler"]) if tex and "sampler" in tex else {}
    xform = _get(info, ("extensions", "KHR_texture_transform"))
    xform = {} if xform is None else xform
    if tex is None or not _valid_sources(doc, tex) or smp is None or not isinstance(xform, dict):
        out[path + ("#invalid",)] = True
        return
    coord = xform.get("texCoord", info.get("texCoord", 0))
    if type(coord) is not int or coord < 0:
        out[path + ("#invalid",)] = True
        return
    out[path + ("#bound",)] = True
    for key, default in TEXTURE_SCALARS.items():
        if TEXTURE_SCALAR_SLOTS[key] is None or path[-1].endswith(TEXTURE_SCALAR_SLOTS[key]):
            out[path + (key,)] = coord if key == "texCoord" else info.get(key, default)
    for key, default in SAMPLER_DEFAULTS.items():
        out[path + ("#sampler", key)] = smp.get(key, default)
    for key, default in TRANSFORM_DEFAULTS.items():
        out[path + ("#transform", key)] = xform.get(key, default)


def _extension_active(name, ext):
    if name not in EXT_GATES or ext is None:
        return ext is not None
    gate = EXT_GATES[name]
    if gate is None:
        return any(abs(float(c)) > 0.0 for c in ext.get("sheenColorFactor", [0.0, 0.0, 0.0]))
    return abs(float(ext.get(gate, EXT_DEFAULTS[name][gate]))) > 0.0


def material_signature(doc, mat):
    out = {("extras",): mat.get("extras")}
    for path, default in CORE_DEFAULTS.items():
        val = _get(mat, path)
        out[path] = default if val is None else val
    if out[("alphaMode",)] == "MASK":
        out[("alphaCutoff",)] = mat.get("alphaCutoff", 0.5)
    for path in CORE_TEXTURE_SLOTS:
        _texture_signature(doc, _get(mat, path), out, path)
    exts = mat.get("extensions") or {}
    out[UNLIT] = "KHR_materials_unlit" in exts
    for name in sorted(set(EXT_DEFAULTS) | (set(exts) - {"KHR_materials_unlit"})):
        ext = exts.get(name)
        defaults = EXT_DEFAULTS.get(name, {})
        active = _extension_active(name, ext)
        merged = dict(defaults)
        if active:
            merged.update(ext or {})
        for key, val in merged.items():
            path = ("extensions", name, key)
            if isinstance(val, dict) and "index" in val:
                _texture_signature(doc, val, out, path)
            else:
                out[path] = val
    return out


def _values_equal(a, b):
    if isinstance(a, bool) or isinstance(b, bool) or isinstance(a, str) or isinstance(b, str) or a is None or b is None:
        return a == b
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(_values_equal(x, y) for x, y in zip(a, b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(_values_equal(a[key], b[key]) for key in a)
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        if math.isinf(a) or math.isinf(b):
            return a == b
        return abs(float(a) - float(b)) <= REL_TOL * max(1.0, abs(float(a)), abs(float(b)))
    return a == b


def _json_safe(val):
    if isinstance(val, float) and math.isinf(val):
        return "Infinity"
    return val


def used_material_indices(doc):
    return {
        pr["material"] for mesh in doc.get("meshes") or () for pr in mesh.get("primitives") or ()
        if isinstance(pr.get("material"), int)
    }


def diff_materials(source_doc, candidate_doc):
    losses = []
    src_mats, cand_mats = source_doc.get("materials") or [], candidate_doc.get("materials") or []
    used = used_material_indices(source_doc)
    pairs = dict(match_materials(source_doc, candidate_doc))
    for s_idx, c_idx in pairs.items():
        s_mat = src_mats[s_idx]
        name = s_mat.get("name", f"#{s_idx}")
        if c_idx is None:
            if s_idx in used:
                losses.append({"material": name, "property": "#material", "source": "present", "candidate": "missing or ambiguous"})
            continue
        c_mat = cand_mats[c_idx]
        if c_mat.get("name", "") != s_mat.get("name", ""):
            losses.append({"material": name, "property": "name", "source": s_mat.get("name"), "candidate": c_mat.get("name")})
        s_sig, c_sig = material_signature(source_doc, s_mat), material_signature(candidate_doc, c_mat)
        unbound = [p[:-1] for p in set(s_sig) | set(c_sig) if p[-1] == "#bound" and s_sig.get(p) != c_sig.get(p)]
        for path in sorted(set(s_sig) | set(c_sig), key=lambda p: PATH_SEP.join(p)):
            s_val, c_val = s_sig.get(path), c_sig.get(path)
            if path[-1] != "#bound" and any(path[: len(slot)] == slot for slot in unbound):
                continue
            if path[-1] == "#invalid" or not _values_equal(s_val, c_val):
                losses.append({
                    "material": name, "property": PATH_SEP.join(path),
                    "source": _json_safe(s_val), "candidate": _json_safe(c_val),
                })
    if not any(loss["property"] == "#material" for loss in losses):
        losses.extend(_assignment_losses(source_doc, candidate_doc, pairs))
    return losses


def _is_restorable(path):
    return not any(part.startswith("#") for part in path)


def _set_path(mat, path, value):
    node = mat
    for key in path[:-1]:
        node = node.setdefault(key, {})
    node[path[-1]] = value


def _drop_path(mat, path):
    node = mat
    for key in path[:-1]:
        node = node.get(key) if isinstance(node, dict) else None
        if node is None:
            return
    node.pop(path[-1], None)


def restore_material_properties(source_doc, candidate_doc):
    restored = []
    src_mats, cand_mats = source_doc.get("materials") or [], candidate_doc.get("materials") or []
    for s_idx, c_idx in match_materials(source_doc, candidate_doc):
        if c_idx is None:
            continue
        s_mat, c_mat = src_mats[s_idx], cand_mats[c_idx]
        name = s_mat.get("name", f"#{s_idx}")
        if c_mat.get("name", "") != s_mat.get("name", "") and "name" in s_mat:
            restored.append({"material": name, "property": "name", "from": c_mat.get("name"), "to": s_mat["name"]})
            c_mat["name"] = s_mat["name"]
        s_sig, c_sig = material_signature(source_doc, s_mat), material_signature(candidate_doc, c_mat)
        for path in sorted(set(s_sig) | set(c_sig), key=lambda p: PATH_SEP.join(p)):
            if not _is_restorable(path) or _values_equal(s_sig.get(path), c_sig.get(path)):
                continue
            slot_bound = path[:-1] + ("#bound",)
            if (slot_bound in s_sig or slot_bound in c_sig) and c_sig.get(slot_bound) is not True:
                continue
            if path[-1] == "texCoord" and slot_bound in s_sig and path in s_sig:
                xform = _get(c_mat, path[:-1] + ("extensions", "KHR_texture_transform"))
                if isinstance(xform, dict) and "texCoord" in xform:
                    xform["texCoord"] = s_sig[path]
                else:
                    _set_path(c_mat, path, s_sig[path])
            elif path == UNLIT:
                if s_sig[path]:
                    _set_path(c_mat, path, {})
                else:
                    _drop_path(c_mat, path)
            else:
                raw = _get(s_mat, path)
                if raw is None:
                    _drop_path(c_mat, path)
                else:
                    _set_path(c_mat, path, raw)
            restored.append({
                "material": name, "property": PATH_SEP.join(path),
                "from": _json_safe(c_sig.get(path)), "to": _json_safe(s_sig.get(path)),
            })
    _sync_extensions_used(candidate_doc)
    return restored


def _sync_extensions_used(doc):
    used = set(doc.get("extensionsUsed") or [])
    needed = {ext for mat in doc.get("materials") or [] for ext in (mat.get("extensions") or {})}
    if needed - used:
        doc["extensionsUsed"] = sorted(used | needed)


def rebind_extension_textures(source, candidate, max_texture_dim=None):
    (source_doc, source_blob), (candidate_doc, candidate_blob) = source, candidate
    copier = TextureCopier(source_doc, source_blob, candidate_doc, candidate_blob)
    rebound, downgrades = [], []
    src_mats, cand_mats = source_doc.get("materials") or [], candidate_doc.get("materials") or []
    for s_idx, c_idx in match_materials(source_doc, candidate_doc):
        if c_idx is None:
            continue
        s_mat, c_mat = src_mats[s_idx], cand_mats[c_idx]
        s_sig, c_sig = material_signature(source_doc, s_mat), material_signature(candidate_doc, c_mat)
        lost = [p[:-1] for p in s_sig if p[0] == "extensions" and p[-1] == "#bound" and s_sig[p] is True and c_sig.get(p) is not True]
        for slot in sorted(lost):
            info = _get(s_mat, slot)
            dim = texture_max_dim(source_doc, source_blob, info["index"])
            entry = {"material": s_mat.get("name", f"#{s_idx}"), "property": PATH_SEP.join(slot), "max_dim": dim}
            if dim is None:
                continue
            if max_texture_dim and dim > max_texture_dim:
                downgrades.append({**entry, "downgrade": "extension_texture_omitted", "cap": int(max_texture_dim)})
                continue
            _set_path(c_mat, slot, copier.copy_texture_info(info))
            rebound.append(entry)
    _sync_extensions_used(candidate_doc)
    return rebound, downgrades


def enforce_material_parity(source_glb, candidate_glb, max_texture_dim=None):
    (source_doc, source_blob), (candidate_doc, candidate_blob) = read_glb(source_glb), read_glb(candidate_glb)
    restored = restore_material_properties(source_doc, candidate_doc)
    rebound, downgrades = rebind_extension_textures((source_doc, source_blob), (candidate_doc, candidate_blob), max_texture_dim)
    if restored or rebound:
        write_glb(candidate_glb, candidate_doc, candidate_blob)
        candidate_doc = read_glb_json(candidate_glb)
    waived = {(d["material"], d["property"] + PATH_SEP + "#bound") for d in downgrades}
    remaining = [loss for loss in diff_materials(source_doc, candidate_doc) if (loss["material"], loss["property"]) not in waived]
    return {"ok": not remaining, "restored": restored, "rebound_textures": rebound, "downgrades": downgrades, "unrestored": remaining}


def _candidate_glbs(asset_dir, include_all):
    presets = os.path.join(asset_dir, "presets")
    found = []
    for root, _, files in os.walk(presets):
        for fname in sorted(files):
            rel = os.path.relpath(os.path.join(root, fname), presets).replace(os.sep, "/")
            if fname.endswith(".glb") and (include_all or rel in BLENDER_GLB_PRESETS):
                found.append(rel)
    return sorted(found)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="gltf_material_parity.py")
    ap.add_argument("--production-root", required=True)
    ap.add_argument("--candidate-root", default="")
    ap.add_argument("--out", default="")
    ap.add_argument("--all-glb", action="store_true")
    args = ap.parse_args(argv)
    report, total = {}, 0
    for slug in sorted(os.listdir(args.production_root)):
        asset_dir = os.path.join(args.production_root, slug)
        canonical = os.path.join(asset_dir, "canonical", "asset.glb")
        if not os.path.isfile(canonical):
            continue
        source_doc = read_glb_json(canonical)
        cand_dir = os.path.join(args.candidate_root, slug) if args.candidate_root else asset_dir
        for rel in _candidate_glbs(cand_dir, args.all_glb):
            losses = diff_materials(source_doc, read_glb_json(os.path.join(cand_dir, "presets", rel)))
            report[f"{slug}/{rel}"] = losses
            total += len(losses)
            for loss in losses:
                print(f"{slug}/{rel}: {loss['material']}: {loss['property']}: {loss['source']!r} -> {loss['candidate']!r}")
    print(f"assets_compared={len(report)} losses={total}")
    if args.out:
        with open(args.out, "w", encoding="utf-8") as fh:
            json.dump({"losses": total, "files": report}, fh, indent=2)
    return 1 if total or not report else 0


if __name__ == "__main__":
    raise SystemExit(main())
