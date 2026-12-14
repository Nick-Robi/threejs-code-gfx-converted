import argparse
import json
import os
import shutil
import subprocess
import sys

import bpy
from mathutils import Vector

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)
import channel_packer as packer

VALID_TARGETS = ("ue5", "unity", "godot", "roblox", "usdz")
ROBLOX_TRI_LIMIT = 20000
METERS_TO_STUDS = 1.0 / 0.28
FBX_COMMON = dict(
    use_selection=True, object_types={"MESH", "EMPTY", "ARMATURE"}, use_mesh_modifiers=True, apply_unit_scale=True,
    axis_forward="-Z", axis_up="Y", mesh_smooth_type="FACE", use_triangles=True, use_tspace=True,
    add_leaf_bones=False, path_mode="COPY", embed_textures=False, bake_anim=False,
)
GLTF_COMMON = dict(
    use_selection=True, export_format="GLB", export_yup=True, export_apply=True, export_texcoords=True,
    export_normals=True, export_materials="EXPORT", export_image_format="AUTO", export_animations=False,
    export_meshopt_compression_enable=False, export_draco_mesh_compression_enable=False,
)


def _parse_args(argv):
    ap = argparse.ArgumentParser(prog="convert_engines.py")
    ap.add_argument("--input", required=True)
    ap.add_argument("--out-dir", required=True)
    ap.add_argument("--targets", default="ue5,unity,godot,roblox,usdz")
    ap.add_argument("--roblox-studs", action="store_true")
    ap.add_argument("--roblox-max-res", type=int, default=1024)
    ap.add_argument("--gltfpack", default="")
    return ap.parse_args(argv[argv.index("--") + 1 :] if "--" in argv else [])


def _reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.unit_settings.system = "METRIC"
    bpy.context.scene.unit_settings.scale_length = 1.0


def _select_only(objects):
    for obj in bpy.context.scene.objects:
        obj.select_set(obj in objects)
    if objects:
        bpy.context.view_layer.objects.active = objects[0]


def _is_gltf_helper_object(obj):
    cols = [c.name for c in obj.users_collection]
    if cols and all(name == "glTF_not_exported" for name in cols):
        return True
    return any(pb.custom_shape == obj for a in bpy.context.scene.objects if a.type == "ARMATURE" and a.pose for pb in a.pose.bones)


def _mesh_objects():
    # WHY(compat): Blender glTF import creates a bone display Icosphere filtered by `_is_gltf_helper_object` in glTF_not_exported.
    return [o for o in bpy.context.scene.objects if o.type == "MESH" and not _is_gltf_helper_object(o)]


def _export_objects():
    return [
        o for o in bpy.context.scene.objects
        if o.type in ("MESH", "EMPTY", "ARMATURE") and not _is_gltf_helper_object(o)
    ]


def _scene_metrics(meshes):
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    lo = Vector((float("inf"), float("inf"), float("inf")))
    hi = Vector((float("-inf"), float("-inf"), float("-inf")))
    total_tris = max_mesh_tris = uv_oob_loops = 0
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
            if me.uv_layers:
                uv_oob_loops += sum(
                    lp.uv.x < -1e-4 or lp.uv.x > 1.0001 or lp.uv.y < -1e-4 or lp.uv.y > 1.0001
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
        "max_scale_deviation": round(max_scale_dev, 5), "uv0_oob_loops": uv_oob_loops,
    }


def _collect_materials(meshes):
    seen, mats = set(), []
    for ob in meshes:
        for slot in ob.material_slots:
            if slot.material is not None and slot.material.name not in seen:
                seen.add(slot.material.name)
                mats.append(slot.material)
    return mats


def _find_gltfpack(explicit_path):
    if explicit_path and os.path.isfile(explicit_path):
        return explicit_path
    found = shutil.which("gltfpack")
    if found:
        return found
    default_win = os.path.join(os.path.expanduser("~"), ".local", "bin", "gltfpack.exe")
    return default_win if os.path.isfile(default_win) else None


def _fix_uv_axis(vals):
    if not vals:
        return None, False
    lo, hi = min(vals), max(vals)
    if lo >= -1e-4 and hi <= 1.0001:
        return None, False
    if lo >= -0.01 and hi <= 1.01:
        return [max(0.0, min(1.0, v)) for v in vals], True
    span = max(hi - lo, 1e-6)
    return [max(0.0, min(1.0, (v - lo) / span)) for v in vals], True


def _ensure_roblox_mesh(ob, scale_factor):
    me = ob.data
    if scale_factor != 1.0:
        for v in me.vertices:
            v.co *= scale_factor
        ob.location *= scale_factor
    me.calc_loop_triangles()
    orig_tris, cur_tris, decimated = len(me.loop_triangles), len(me.loop_triangles), False
    for _ in range(4):
        if cur_tris <= ROBLOX_TRI_LIMIT:
            break
        decimated = True
        mod = ob.modifiers.new(name="__t2a_decimate__", type="DECIMATE")
        mod.decimate_type = "COLLAPSE"
        mod.ratio = max(0.05, min(0.95, (ROBLOX_TRI_LIMIT * 0.94) / float(cur_tris)))
        with bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob]):
            bpy.ops.object.modifier_apply(modifier=mod.name)
        ob.data.calc_loop_triangles()
        cur_tris = len(ob.data.loop_triangles)
    uv_clamped = False
    if ob.data.uv_layers:
        uv_layer = ob.data.uv_layers[0].data
        new_u, ch_u = _fix_uv_axis([lp.uv.x for lp in uv_layer])
        new_v, ch_v = _fix_uv_axis([lp.uv.y for lp in uv_layer])
        uv_clamped = ch_u or ch_v
        if new_u is not None:
            for lp, u_val in zip(uv_layer, new_u):
                lp.uv.x = u_val
        if new_v is not None:
            for lp, v_val in zip(uv_layer, new_v):
                lp.uv.y = v_val
    return {"object": ob.name, "orig_tris": orig_tris, "final_tris": cur_tris, "decimated": decimated, "uv0_clamped": uv_clamped}


def _export_ue5(export_objs, materials, target_dir):
    os.makedirs(target_dir, exist_ok=True)
    _select_only(export_objs)
    fbx_path, usd_path = os.path.join(target_dir, "asset_ue5.fbx"), os.path.join(target_dir, "asset_ue5.usd")
    bpy.ops.export_scene.fbx(filepath=fbx_path, apply_scale_options="FBX_SCALE_UNITS", **FBX_COMMON)
    bpy.ops.wm.usd_export(
        filepath=usd_path, selected_objects_only=True, export_materials=True, generate_preview_surface=True,
        generate_materialx_network=True, export_textures_mode="NEW", relative_paths=True, export_animation=False,
    )
    tex_info = packer.pack_ue5_textures(materials, target_dir)
    return {
        "fbx": fbx_path, "usd": usd_path, "textures": tex_info["materials"],
        "import_script": tex_info["import_script"], "verify_files": [("fbx", fbx_path, 1.0), ("usd", usd_path, 1.0)],
    }


def _has_rotated_hierarchy_or_armature(export_objs):
    for ob in export_objs:
        if ob.type == "ARMATURE" or ob.parent is not None or (ob.type == "EMPTY" and bool(ob.children)):
            return True
        q = ob.matrix_local.to_quaternion()
        if abs(q.w - 1.0) > 1e-4 and abs(q.w + 1.0) > 1e-4:
            return True
    return False


def _export_unity(export_objs, materials, target_dir):
    os.makedirs(target_dir, exist_ok=True)
    _select_only(export_objs)
    fbx_path = os.path.join(target_dir, "asset_unity.fbx")
    # WHY(compat): Blender `export_scene.fbx` bake_space_transform corrupts child transforms under rotated parent pivots or armatures.
    bake_space = not _has_rotated_hierarchy_or_armature(export_objs)
    bpy.ops.export_scene.fbx(filepath=fbx_path, apply_scale_options="FBX_SCALE_ALL", bake_space_transform=bake_space, **FBX_COMMON)
    tex_info = packer.pack_unity_textures(materials, target_dir)
    return {
        "fbx": fbx_path, "textures": tex_info["materials"],
        "postprocessor_script": tex_info["postprocessor_script"], "verify_files": [("fbx", fbx_path, 1.0)],
    }


def _export_godot(export_objs, target_dir, gltfpack_bin):
    os.makedirs(target_dir, exist_ok=True)
    _select_only(export_objs)
    glb_path = os.path.join(target_dir, "asset_godot.glb")
    bpy.ops.export_scene.gltf(filepath=glb_path, export_tangents=True, export_extras=True, **GLTF_COMMON)
    used_gltfpack, gp_ok, gp_rc, gp_err = False, True, None, ""
    if gltfpack_bin:
        tmp_path = os.path.join(target_dir, "asset_godot_opt.glb")
        proc = subprocess.run([gltfpack_bin, "-i", glb_path, "-o", tmp_path, "-noq", "-kn", "-km", "-ke"], capture_output=True, text=True, check=False)
        gp_rc, gp_err = proc.returncode, (proc.stderr or proc.stdout).strip()[:400]
        if proc.returncode == 0 and os.path.isfile(tmp_path) and os.path.getsize(tmp_path) > 0:
            os.replace(tmp_path, glb_path)
            used_gltfpack = True
        else:
            gp_ok = False
            if os.path.exists(tmp_path):
                os.remove(tmp_path)
    return {
        "glb": glb_path, "gltfpack_applied": used_gltfpack, "gltfpack_ok": gp_ok,
        "gltfpack_returncode": gp_rc, "gltfpack_stderr": gp_err, "verify_files": [("glb", glb_path, 1.0)],
    }


def _export_roblox(meshes, materials, target_dir, use_studs, max_res):
    os.makedirs(target_dir, exist_ok=True)
    scale_factor = METERS_TO_STUDS if use_studs else 1.0
    clones, mesh_reports, tmp_mats, tmp_imgs = [], [], [], []
    try:
        mat_map, tmp_mats, tmp_imgs = packer.clone_materials_clamped(materials, max_res)
        for ob in meshes:
            dup = ob.copy()
            dup.data = ob.data.copy()
            for idx, m in enumerate(dup.data.materials):
                if m in mat_map:
                    dup.data.materials[idx] = mat_map[m]
            dup.parent = None
            dup.matrix_world = ob.matrix_world.copy()
            bpy.context.collection.objects.link(dup)
            with bpy.context.temp_override(object=dup, active_object=dup, selected_objects=[dup]):
                bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
            mesh_reports.append(_ensure_roblox_mesh(dup, scale_factor))
            clones.append(dup)
        _select_only(clones)
        glb_path = os.path.join(target_dir, "asset_roblox.glb")
        bpy.ops.export_scene.gltf(filepath=glb_path, **GLTF_COMMON)
    finally:
        for dup in clones:
            me = dup.data
            bpy.data.objects.remove(dup, do_unlink=True)
            if me and me.users == 0:
                bpy.data.meshes.remove(me)
        for m in tmp_mats:
            if m and m.users == 0:
                bpy.data.materials.remove(m)
        for im in tmp_imgs:
            if im and im.users == 0:
                bpy.data.images.remove(im)
    tex_info = packer.pack_roblox_textures(materials, target_dir, max_res=max_res)
    return {
        "glb": glb_path, "studs_scaled": bool(use_studs), "scale_factor": round(scale_factor, 6),
        "meshes": mesh_reports, "textures": tex_info["materials"], "verify_files": [("glb", glb_path, scale_factor)],
    }


def _export_usdz(export_objs, target_dir):
    os.makedirs(target_dir, exist_ok=True)
    _select_only(export_objs)
    usdz_path = os.path.join(target_dir, "asset.usdz")
    bpy.ops.wm.usd_export(
        filepath=usdz_path, selected_objects_only=True, export_materials=True, generate_preview_surface=True,
        export_textures_mode="NEW", relative_paths=True, export_animation=False,
    )
    return {"usdz": usdz_path, "verify_files": [("usd", usdz_path, 1.0)]}


def _roundtrip_verify(fmt, path, source_dims, scale_factor, is_roblox=False):
    if not os.path.isfile(path) or os.path.getsize(path) == 0:
        return {"file": path, "ok": False, "error": "missing or empty file"}
    _reset_scene()
    if fmt == "fbx":
        bpy.ops.import_scene.fbx(filepath=path)
    elif fmt == "usd":
        bpy.ops.wm.usd_import(filepath=path)
    else:
        bpy.ops.import_scene.gltf(filepath=path)
    metrics = _scene_metrics(_mesh_objects())
    skel_nodes = len([o for o in bpy.context.scene.objects if o.type in ("EMPTY", "ARMATURE")])
    expected = [round(d * scale_factor, 5) for d in source_dims]
    rel_errs = [
        (abs(g - e) / max(e, 1e-6)) * 100.0 if e > 1e-6 else (0.0 if g <= 1e-4 else 100.0)
        for g, e in zip(metrics["dimensions"], expected)
    ]
    max_err_pct = round(max(rel_errs) if rel_errs else 100.0, 4)
    ok = metrics["mesh_count"] > 0 and metrics["tris"] > 0 and max_err_pct <= 1.0
    if is_roblox:
        ok = ok and metrics["max_mesh_tris"] <= ROBLOX_TRI_LIMIT and metrics["uv0_oob_loops"] == 0
    return {
        "file": path, "format": fmt, "file_bytes": os.path.getsize(path), "ok": ok,
        "mesh_count": metrics["mesh_count"], "skeleton_node_count": skel_nodes,
        "tris": metrics["tris"], "max_mesh_tris": metrics["max_mesh_tris"],
        "dimensions": metrics["dimensions"], "expected_dimensions": expected,
        "max_dim_rel_error_pct": max_err_pct, "max_scale_deviation": metrics["max_scale_deviation"],
        "uv0_oob_loops": metrics["uv0_oob_loops"],
    }


def run(input_path, out_dir, targets, roblox_studs=False, roblox_max_res=1024, gltfpack_path=""):
    input_abs, out_abs = os.path.abspath(input_path), os.path.abspath(out_dir)
    if not os.path.isfile(input_abs):
        raise FileNotFoundError(f"Input GLB not found: {input_abs}")
    os.makedirs(out_abs, exist_ok=True)
    _reset_scene()
    bpy.ops.import_scene.gltf(filepath=input_abs, import_pack_images=True)
    meshes = _mesh_objects()
    export_objs = _export_objects()
    if not meshes:
        raise ValueError("Imported GLB contains zero mesh objects")
    source_metrics = _scene_metrics(meshes)
    if source_metrics["tris"] <= 0:
        raise ValueError("Imported GLB contains zero triangles")
    materials, gltfpack_bin = _collect_materials(meshes), _find_gltfpack(gltfpack_path)
    material_names = [m.name for m in materials]
    target_results, verify_queue = {}, []
    # WHY(invariant): `_export_usdz` and `_export_ue5` read shared Blender images; run `_export_roblox` last and isolated.
    exec_targets = [t for t in targets if t != "roblox"] + [t for t in targets if t == "roblox"]
    for tgt in exec_targets:
        tdir = os.path.join(out_abs, tgt)
        if tgt == "ue5":
            info = _export_ue5(export_objs, materials, tdir)
        elif tgt == "unity":
            info = _export_unity(export_objs, materials, tdir)
        elif tgt == "godot":
            info = _export_godot(export_objs, tdir, gltfpack_bin)
        elif tgt == "roblox":
            info = _export_roblox(meshes, materials, tdir, roblox_studs, roblox_max_res)
        elif tgt == "usdz":
            info = _export_usdz(export_objs, tdir)
        else:
            raise ValueError(f"Unsupported target: {tgt}")
        for fmt, fpath, sfac in info.pop("verify_files"):
            verify_queue.append((tgt, fmt, fpath, sfac))
        target_results[tgt] = info
    roundtrip = {tgt: [] for tgt in targets}
    for tgt, fmt, fpath, sfac in verify_queue:
        roundtrip[tgt].append(_roundtrip_verify(fmt, fpath, source_metrics["dimensions"], sfac, is_roblox=(tgt == "roblox")))
    targets_ok = all(info.get("gltfpack_ok", True) for info in target_results.values())
    rt_ok = all(item["ok"] for items in roundtrip.values() for item in items)
    report = {
        "ok": targets_ok and rt_ok, "blender_version": bpy.app.version_string, "input": input_abs,
        "source": {**source_metrics, "materials": material_names}, "targets": target_results, "roundtrip": roundtrip,
    }
    with open(os.path.join(out_abs, "export_report.json"), "w", encoding="utf-8") as fh:
        json.dump(report, fh, indent=2)
    return report


def main():
    args = _parse_args(sys.argv)
    targets = [t.strip().lower() for t in args.targets.split(",") if t.strip()]
    unknown = [t for t in targets if t not in VALID_TARGETS]
    if unknown:
        raise SystemExit(f"Unsupported target(s): {unknown}. Valid: {VALID_TARGETS}")
    report = run(args.input, args.out_dir, targets, args.roblox_studs, args.roblox_max_res, args.gltfpack)
    sys.stdout.flush()
    print("\n@@JSON@@" + json.dumps(report), flush=True)
    if not report["ok"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
