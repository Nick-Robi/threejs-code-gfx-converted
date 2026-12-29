import json
import math
import os
import struct

import bpy
import numpy as np
from mathutils import Vector

ROBLOX_TRI_LIMIT = 20000


def checked_operator(operator, **kwargs):
    status = operator(**kwargs)
    if "FINISHED" not in status or "CANCELLED" in status:
        raise RuntimeError(f"Blender operator {operator} did not finish: {status}")


def _output_stamp(path):
    try:
        stat = os.stat(path)
    except FileNotFoundError:
        return None
    return stat.st_ino, stat.st_mtime_ns, stat.st_size


def checked_export(operator, *, filepath, **kwargs):
    before = _output_stamp(filepath)
    checked_operator(operator, filepath=filepath, **kwargs)
    after = _output_stamp(filepath)
    if not after or not after[-1] or before == after or not os.path.isfile(filepath):
        raise RuntimeError(f"Blender export produced no current nonempty file: {filepath}")


def reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.unit_settings.system = "METRIC"
    bpy.context.scene.unit_settings.scale_length = 1.0


def is_gltf_helper_object(obj):
    cols = [c.name for c in obj.users_collection]
    if cols and all(name == "glTF_not_exported" for name in cols):
        return True
    return any(pb.custom_shape == obj for a in bpy.context.scene.objects if a.type == "ARMATURE" and a.pose for pb in a.pose.bones)


def mesh_objects():
    # WHY(compat): Blender glTF import creates a bone display Icosphere filtered by `is_gltf_helper_object` in glTF_not_exported.
    return [o for o in bpy.context.scene.objects if o.type == "MESH" and not is_gltf_helper_object(o)]


def export_objects():
    return [
        o for o in bpy.context.scene.objects
        if o.type in ("MESH", "EMPTY", "ARMATURE") and not is_gltf_helper_object(o)
    ]


def scene_metrics(meshes):
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    lo = Vector((float("inf"), float("inf"), float("inf")))
    hi = Vector((float("-inf"), float("-inf"), float("-inf")))
    total_tris = max_mesh_tris = uv_oob_loops = uv_missing_meshes = 0
    max_scale_dev = 0.0
    for ob in meshes:
        ev = ob.evaluated_get(dg)
        me = ev.to_mesh()
        try:
            me.calc_loop_triangles()
            tri_count = len(me.loop_triangles)
            total_tris, max_mesh_tris = total_tris + tri_count, max(max_mesh_tris, tri_count)
            mw = ob.matrix_world
            for v in me.vertices:
                p = mw @ v.co
                lo.x, lo.y, lo.z = min(lo.x, p.x), min(lo.y, p.y), min(lo.z, p.z)
                hi.x, hi.y, hi.z = max(hi.x, p.x), max(hi.y, p.y), max(hi.z, p.z)
            if tri_count and (not me.uv_layers or not me.uv_layers[0].data or len(me.uv_layers[0].data) != len(me.loops)):
                uv_missing_meshes += 1
            elif me.uv_layers:
                uv_oob_loops += sum(
                    not math.isfinite(lp.uv.x) or not math.isfinite(lp.uv.y)
                    or lp.uv.x < -1e-4 or lp.uv.x > 1.0001 or lp.uv.y < -1e-4 or lp.uv.y > 1.0001
                    for lp in me.uv_layers[0].data
                )
        finally:
            ev.to_mesh_clear()
        s = ob.scale
        max_scale_dev = max(max_scale_dev, abs(s.x - 1.0), abs(s.y - 1.0), abs(s.z - 1.0))
    empty = total_tris == 0 or lo.x == float("inf")
    dims = Vector((0.0, 0.0, 0.0)) if empty else (hi - lo)
    return {
        "mesh_count": len(meshes), "tris": total_tris, "max_mesh_tris": max_mesh_tris,
        "dimensions": [round(dims.x, 5), round(dims.y, 5), round(dims.z, 5)],
        "bounds_min": [0.0, 0.0, 0.0] if empty else [round(lo.x, 5), round(lo.y, 5), round(lo.z, 5)],
        "bounds_max": [0.0, 0.0, 0.0] if empty else [round(hi.x, 5), round(hi.y, 5), round(hi.z, 5)],
        "max_scale_deviation": round(max_scale_dev, 5), "uv0_oob_loops": uv_oob_loops, "uv0_missing_meshes": uv_missing_meshes,
    }


def restore_gltf_tangent_handedness(glb_path):
    # WHY(compat): Blender `import_scene.gltf` and glTF export flip V UVs, inverting `TANGENT`.w vs OpenGL `bufferViews`.
    with open(glb_path, "rb") as fh:
        raw = bytearray(fh.read())
    if len(raw) < 28 or raw[:4] != b"glTF":
        return
    jlen = struct.unpack_from("<I", raw, 12)[0]
    if 20 + jlen + 8 > len(raw) or raw[20 + jlen + 4 : 20 + jlen + 8] != b"BIN\x00":
        return
    boff = 20 + jlen + 8
    doc = json.loads(raw[20 : 20 + jlen].decode("utf-8"))
    bvs, accs = doc.get("bufferViews") or [], doc.get("accessors") or []
    seen, dirty, json_dirty = set(), False, False
    for m in doc.get("meshes") or ():
        for pr in m.get("primitives") or ():
            acc_idx = (pr.get("attributes") or {}).get("TANGENT")
            if acc_idx is None or acc_idx in seen or acc_idx >= len(accs):
                continue
            seen.add(acc_idx)
            acc = accs[acc_idx]
            bv_idx = acc.get("bufferView")
            if bv_idx is None or bv_idx >= len(bvs):
                continue
            bv = bvs[bv_idx]
            if acc.get("componentType") != 5126 or acc.get("type") != "VEC4" or bv.get("byteStride", 0) not in (0, 16):
                continue
            cnt = int(acc.get("count", 0))
            off = boff + int(bv.get("byteOffset", 0)) + int(acc.get("byteOffset", 0))
            if cnt <= 0 or off + cnt * 16 > len(raw):
                continue
            arr = np.frombuffer(raw, dtype=np.float32, count=cnt * 4, offset=off).reshape(cnt, 4).copy()
            arr[:, 3] *= -1.0
            raw[off : off + cnt * 16] = arr.tobytes()
            dirty = True
            if isinstance(acc.get("min"), list) and isinstance(acc.get("max"), list) and len(acc["min"]) == 4 and len(acc["max"]) == 4:
                lo, hi = acc["min"][3], acc["max"][3]
                acc["min"][3], acc["max"][3] = -hi, -lo
                json_dirty = True
    if not dirty:
        return
    if json_dirty:
        new_j = json.dumps(doc, separators=(",", ":")).encode("utf-8")
        new_j_padded = new_j + b" " * ((4 - (len(new_j) % 4)) % 4)
        bin_tail = raw[20 + jlen :]
        total_len = 20 + len(new_j_padded) + len(bin_tail)
        raw = bytearray(struct.pack("<III", 0x46546C67, 2, total_len) + struct.pack("<I4s", len(new_j_padded), b"JSON") + new_j_padded + bin_tail)
    with open(glb_path, "wb") as fh:
        fh.write(raw)


def roundtrip_verify(fmt, path, source_dims, scale_factor, is_roblox=False):
    if not os.path.isfile(path) or os.path.getsize(path) == 0:
        return {"file": path, "ok": False, "error": "missing or empty file"}
    reset_scene()
    if fmt == "fbx":
        checked_operator(bpy.ops.import_scene.fbx, filepath=path)
    elif fmt == "usd":
        checked_operator(bpy.ops.wm.usd_import, filepath=path)
    else:
        checked_operator(bpy.ops.import_scene.gltf, filepath=path)
    metrics = scene_metrics(mesh_objects())
    skel_nodes = len([o for o in bpy.context.scene.objects if o.type in ("EMPTY", "ARMATURE")])
    expected = [round(d * scale_factor, 5) for d in source_dims]
    rel_errs = [
        (abs(g - e) / max(e, 1e-6)) * 100.0 if e > 1e-6 else (0.0 if g <= 1e-4 else 100.0)
        for g, e in zip(metrics["dimensions"], expected)
    ]
    max_err_pct = round(max(rel_errs) if rel_errs else 100.0, 4)
    ok = metrics["mesh_count"] > 0 and metrics["tris"] > 0 and max_err_pct <= 1.0
    if is_roblox:
        ok = ok and metrics["max_mesh_tris"] <= ROBLOX_TRI_LIMIT and metrics["uv0_oob_loops"] == 0 and metrics["uv0_missing_meshes"] == 0
    return {
        "file": path, "format": fmt, "file_bytes": os.path.getsize(path), "ok": ok,
        "mesh_count": metrics["mesh_count"], "skeleton_node_count": skel_nodes,
        "tris": metrics["tris"], "max_mesh_tris": metrics["max_mesh_tris"],
        "dimensions": metrics["dimensions"], "expected_dimensions": expected,
        "max_dim_rel_error_pct": max_err_pct, "max_scale_deviation": metrics["max_scale_deviation"],
        "uv0_oob_loops": metrics["uv0_oob_loops"], "uv0_missing_meshes": metrics["uv0_missing_meshes"],
    }
