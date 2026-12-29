import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile

import bpy

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)
import channel_packer as packer
from clamped_materials import clamped_material_scope
from gltf_material_parity import enforce_material_parity
from usdz_textures import usdz_texture_scope
from gltf_postprocess import (
    ROBLOX_TRI_LIMIT,
    checked_export,
    checked_operator,
    export_objects,
    mesh_objects,
    reset_scene,
    restore_gltf_tangent_handedness,
    roundtrip_verify,
    scene_metrics,
)

VALID_TARGETS = ("ue5", "unity", "godot", "roblox", "usdz")
METERS_TO_STUDS = 1.0 / 0.28
USDZ_RES_STEPS = (1.0, 0.75, 0.5)
USDZ_MIN_RES = 64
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
    ap.add_argument("--usdz-max-res", type=int, default=2048)
    ap.add_argument("--usdz-max-bytes", type=int, default=35_000_000)
    ap.add_argument("--gltfpack", default="")
    return ap.parse_args(argv[argv.index("--") + 1 :] if "--" in argv else [])


def _select_only(objects):
    for obj in bpy.context.scene.objects:
        obj.select_set(obj in objects)
    if objects:
        bpy.context.view_layer.objects.active = objects[0]


_collect_materials = packer.scene_materials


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
    if not all(math.isfinite(v) for v in vals):
        raise ValueError("Nonfinite Roblox UV0 coordinate")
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
            checked_operator(bpy.ops.object.modifier_apply, modifier=mod.name)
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
    checked_export(bpy.ops.export_scene.fbx, filepath=fbx_path, apply_scale_options="FBX_SCALE_UNITS", **FBX_COMMON)
    checked_export(bpy.ops.wm.usd_export,
        filepath=usd_path, selected_objects_only=True, export_materials=True, generate_preview_surface=True,
        generate_materialx_network=True, export_textures_mode="NEW", relative_paths=True, export_animation=False,
    )
    tex_info = packer.pack_ue5_textures(materials, target_dir)
    return {
        "fbx": fbx_path, "usd": usd_path, "textures": tex_info["materials"], "emissive_intensity": tex_info.get("emissive_intensity", {}),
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
    checked_export(bpy.ops.export_scene.fbx, filepath=fbx_path, apply_scale_options="FBX_SCALE_ALL", bake_space_transform=bake_space, **FBX_COMMON)
    tex_info = packer.pack_unity_textures(materials, target_dir)
    return {
        "fbx": fbx_path, "textures": tex_info["materials"], "emissive_intensity": tex_info.get("emissive_intensity", {}),
        "postprocessor_script": tex_info["postprocessor_script"], "verify_files": [("fbx", fbx_path, 1.0)],
    }


def _export_godot(export_objs, target_dir, gltfpack_bin, source_glb):
    os.makedirs(target_dir, exist_ok=True)
    _select_only(export_objs)
    glb_path = os.path.join(target_dir, "asset_godot.glb")
    checked_export(bpy.ops.export_scene.gltf, filepath=glb_path, export_tangents=True, export_extras=True, **GLTF_COMMON)
    restore_gltf_tangent_handedness(glb_path)
    parity = enforce_material_parity(source_glb, glb_path)
    used_gltfpack, gp_ok, gp_rc, gp_err = False, True, None, ""
    if gltfpack_bin:
        with tempfile.TemporaryDirectory(dir=target_dir, prefix="t2a_godot_") as work:
            tmp_path = os.path.join(work, "asset_godot_opt.glb")
            proc = subprocess.run([gltfpack_bin, "-i", glb_path, "-o", tmp_path, "-noq", "-kn", "-km", "-ke"], capture_output=True, text=True, check=False)
            gp_rc, gp_err = proc.returncode, (proc.stderr or proc.stdout).strip()[:400]
            if proc.returncode == 0 and os.path.isfile(tmp_path) and os.path.getsize(tmp_path) > 0:
                os.replace(tmp_path, glb_path)
                used_gltfpack = True
                packed = enforce_material_parity(source_glb, glb_path)
                parity = {key: (packed[key] if key in ("ok", "unrestored") else parity[key] + packed[key]) for key in packed}
            else:
                gp_ok = False
    return {
        "glb": glb_path, "gltfpack_applied": used_gltfpack, "gltfpack_ok": gp_ok,
        "gltfpack_returncode": gp_rc, "gltfpack_stderr": gp_err, "material_parity": parity,
        "verify_files": [("glb", glb_path, 1.0)],
    }


def _export_roblox(meshes, materials, target_dir, use_studs, max_res, source_glb):
    os.makedirs(target_dir, exist_ok=True)
    scale_factor = METERS_TO_STUDS if use_studs else 1.0
    clones, copies, mesh_reports = [], [], []
    glb_path = os.path.join(target_dir, "asset_roblox.glb")
    with clamped_material_scope(materials, max_res) as mat_map:
        try:
            for ob in meshes:
                dup = ob.copy()
                clones.append(dup)
                copies.append(ob.data.copy())
                dup.data = copies[-1]
                for idx, m in enumerate(dup.data.materials):
                    if m in mat_map:
                        dup.data.materials[idx] = mat_map[m]
                dup.parent = None
                dup.matrix_world = ob.matrix_world.copy()
                bpy.context.collection.objects.link(dup)
                with bpy.context.temp_override(object=dup, active_object=dup, selected_objects=[dup]):
                    checked_operator(bpy.ops.object.transform_apply, location=False, rotation=True, scale=True)
                mesh_reports.append(_ensure_roblox_mesh(dup, scale_factor))
            _select_only(clones)
            # WHY(spec): Roblox normal maps require preserved MikkTSpace TANGENT attributes matching canonical glTF.
            checked_export(bpy.ops.export_scene.gltf, filepath=glb_path, export_tangents=True, export_extras=True, **GLTF_COMMON)
            restore_gltf_tangent_handedness(glb_path)
        finally:
            for dup in clones:
                bpy.data.objects.remove(dup, do_unlink=True)
            for me in copies:
                if me.users == 0:
                    bpy.data.meshes.remove(me)
    # WHY(compat): `pack_roblox_textures` emits the only maps Roblox shades; extension textures above the Roblox cap become named downgrades.
    parity = enforce_material_parity(source_glb, glb_path, max_texture_dim=max_res)
    tex_info = packer.pack_roblox_textures(materials, target_dir, max_res=max_res)
    return {
        "glb": glb_path, "studs_scaled": bool(use_studs), "scale_factor": round(scale_factor, 6), "meshes": mesh_reports,
        "textures": tex_info["materials"], "emissive_intensity": tex_info.get("emissive_intensity", {}), "material_parity": parity, "verify_files": [("glb", glb_path, scale_factor)],
    }


def _export_usdz(export_objs, meshes, materials, target_dir, max_res, max_bytes):
    os.makedirs(target_dir, exist_ok=True)
    usdz_path = os.path.join(target_dir, "asset.usdz")
    # WHY(platform): iOS AR Quick Look fails to open 100 MB+ USDZ archives; clamp to the 2K preset budget, then step down to fit.
    for step in USDZ_RES_STEPS:
        cap = max(USDZ_MIN_RES, int(max_res * step))
        with usdz_texture_scope(materials, meshes, cap) as textures:
            _select_only(export_objs)
            checked_export(bpy.ops.wm.usd_export,
                filepath=usdz_path, selected_objects_only=True, export_materials=True, generate_preview_surface=True,
                export_textures_mode="NEW", relative_paths=True, export_animation=False,
            )
        size = os.path.getsize(usdz_path) if os.path.isfile(usdz_path) else 0
        if size <= max_bytes:
            break
    return {
        "usdz": usdz_path, "texture_max_res": cap, "texture_res_requested": int(max_res), "max_bytes": int(max_bytes),
        "within_byte_budget": size <= max_bytes, "textures": textures, "file_bytes": size, "verify_files": [("usd", usdz_path, 1.0)],
    }


def run(input_path, out_dir, targets, roblox_studs=False, roblox_max_res=1024, gltfpack_path="", usdz_max_res=2048, usdz_max_bytes=35_000_000):
    targets = list(targets)
    if not targets or any(t not in VALID_TARGETS for t in targets):
        raise ValueError(f"Expected at least one supported target from {VALID_TARGETS}")
    input_abs, out_abs = os.path.abspath(input_path), os.path.abspath(out_dir)
    if not os.path.isfile(input_abs):
        raise FileNotFoundError(f"Input GLB not found: {input_abs}")
    os.makedirs(out_abs, exist_ok=True)
    reset_scene()
    checked_operator(bpy.ops.import_scene.gltf, filepath=input_abs, import_pack_images=True)
    meshes = mesh_objects()
    export_objs = export_objects()
    if not meshes:
        raise ValueError("Imported GLB contains zero mesh objects")
    source_metrics = scene_metrics(meshes)
    if source_metrics["tris"] <= 0:
        raise ValueError("Imported GLB contains zero triangles")
    materials, gltfpack_bin = _collect_materials(meshes), _find_gltfpack(gltfpack_path)
    if any(target in ("unity", "ue5", "roblox") for target in targets):
        packer.named_materials(materials)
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
            info = _export_godot(export_objs, tdir, gltfpack_bin, input_abs)
        elif tgt == "roblox":
            info = _export_roblox(meshes, materials, tdir, roblox_studs, roblox_max_res, input_abs)
        elif tgt == "usdz":
            info = _export_usdz(export_objs, meshes, materials, tdir, usdz_max_res, usdz_max_bytes)
        else:
            raise ValueError(f"Unsupported target: {tgt}")
        for fmt, fpath, sfac in info.pop("verify_files"):
            verify_queue.append((tgt, fmt, fpath, sfac))
        target_results[tgt] = info
    roundtrip = {tgt: [] for tgt in targets}
    for tgt, fmt, fpath, sfac in verify_queue:
        roundtrip[tgt].append(roundtrip_verify(fmt, fpath, source_metrics["dimensions"], sfac, is_roblox=(tgt == "roblox")))
    targets_ok = all(
        info.get("gltfpack_ok", True) and info.get("material_parity", {}).get("ok", True) for info in target_results.values()
    )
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
    if not targets:
        raise SystemExit("Specify at least one export target")
    if unknown:
        raise SystemExit(f"Unsupported target(s): {unknown}. Valid: {VALID_TARGETS}")
    report = run(args.input, args.out_dir, targets, args.roblox_studs, args.roblox_max_res, args.gltfpack, args.usdz_max_res, args.usdz_max_bytes)
    sys.stdout.flush()
    print("\n@@JSON@@" + json.dumps(report), flush=True)
    if not report["ok"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
