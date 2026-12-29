import argparse
import json
import math
import os
import sys

import bpy
import numpy as np

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)
from gltf_postprocess import checked_export, checked_operator, mesh_objects


def _parse_cli(argv):
    tail = argv[argv.index("--") + 1 :] if "--" in argv else []
    ap = argparse.ArgumentParser(prog="quad_clay_bake.py")
    ap.add_argument("--input", required=True)
    ap.add_argument("--out-dir", required=True)
    ap.add_argument("--target-faces", type=int, default=800)
    ap.add_argument("--res", type=int, default=512)
    ap.add_argument("--samples", type=int, default=16)
    ap.add_argument("--margin-px", type=int, default=16)
    ap.add_argument("--extrusion", type=float, default=0.0)
    ap.add_argument("--device", default="AUTO", choices=("AUTO", "GPU", "CPU"))
    return ap.parse_args(tail)


def _import_asset(path):
    ext = os.path.splitext(path)[1].lower()
    if ext in (".glb", ".gltf"): checked_operator(bpy.ops.import_scene.gltf, filepath=path, import_pack_images=True)
    elif ext == ".fbx": checked_operator(bpy.ops.import_scene.fbx, filepath=path)
    elif ext in (".usd", ".usda", ".usdc", ".usdz"): checked_operator(bpy.ops.wm.usd_import, filepath=path)
    elif ext == ".obj": checked_operator(bpy.ops.wm.obj_import, filepath=path)
    else: raise ValueError(f"Unsupported input format for quad bake: {ext}")


def _configure_cycles_device(scene, mode):
    scene.cycles.device = "CPU"
    if mode == "CPU":
        return "CPU"
    try:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        for backend in ("OPTIX", "CUDA"):
            try:
                prefs.compute_device_type = backend
            except TypeError:
                continue
            prefs.refresh_devices()
            if any(d.type == backend for d in prefs.devices):
                for dev in prefs.devices:
                    dev.use = dev.type == backend
                scene.cycles.device = "GPU"
                return backend
    except Exception:
        return "CPU"
    return "CPU"


def _build_joined_high(meshes):
    copies = []
    for ob in meshes:
        dup = ob.copy()
        dup.data = ob.data.copy()
        dup.parent = None
        dup.matrix_world = ob.matrix_world.copy()
        bpy.context.collection.objects.link(dup)
        with bpy.context.temp_override(object=dup, active_object=dup, selected_objects=[dup]):
            checked_operator(bpy.ops.object.transform_apply, location=False, rotation=True, scale=True)
        copies.append(dup)
    if len(copies) > 1:
        for ob in bpy.context.scene.objects:
            ob.select_set(ob in copies)
        bpy.context.view_layer.objects.active = copies[0]
        with bpy.context.temp_override(object=copies[0], active_object=copies[0], selected_objects=copies, selected_editable_objects=copies):
            checked_operator(bpy.ops.object.join)
    high = copies[0]
    high.name = "HighClay"
    return high


def _remesh_to_quads(high, target_faces):
    low = high.copy()
    low.data = high.data.copy()
    low.name = "LowQuad"
    bpy.context.collection.objects.link(low)
    low.data.materials.clear()
    diag = max(low.dimensions.length, 1e-3)
    low.data.remesh_voxel_size = max(diag / 140.0, min(diag / 24.0, diag / max(28.0, math.sqrt(max(target_faces, 64)) * 2.2)))
    ctx = dict(object=low, active_object=low, selected_objects=[low], selected_editable_objects=[low])
    faces = max(32, int(target_faces))
    with bpy.context.temp_override(**ctx):
        checked_operator(bpy.ops.object.voxel_remesh)
        try:
            res = bpy.ops.object.quadriflow_remesh(mode="FACES", target_faces=faces, use_preserve_sharp=True, use_preserve_boundary=True, smooth_normals=True, seed=0)
        except RuntimeError:
            res = set()
        if res != {"FINISHED"}:
            res = bpy.ops.object.quadriflow_remesh(mode="FACES", target_faces=faces, use_preserve_sharp=False, use_preserve_boundary=False, smooth_normals=True, seed=0)
            if res != {"FINISHED"}:
                raise RuntimeError("Quadriflow remesh did not finish cleanly")
    polys = low.data.polygons
    if len(polys) > 0:
        polys.foreach_set("use_smooth", [True] * len(polys))
    low.data.update()
    return low


def _unwrap_low(low, res, margin_px):
    for ob in bpy.context.scene.objects:
        ob.select_set(ob == low)
    bpy.context.view_layer.objects.active = low
    if not low.data.uv_layers:
        low.data.uv_layers.new(name="UVMap")
    bpy.ops.object.mode_set(mode="EDIT")
    try:
        bpy.ops.mesh.select_all(action="SELECT")
        island_margin = max(0.008, min(0.08, float(margin_px) / float(max(res, 64))))
        if bpy.ops.uv.smart_project(angle_limit=1.1519, island_margin=island_margin, scale_to_bounds=True) != {"FINISHED"}:
            raise RuntimeError("Smart UV project failed on remeshed quad clay")
    finally:
        bpy.ops.object.mode_set(mode="OBJECT")


def _emit_override(mats, bsdf_input_name):
    undo = []
    for mat in mats:
        nt = mat.node_tree if mat and mat.node_tree else None
        if not nt:
            continue
        out = next((n for n in nt.nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None) or next((n for n in nt.nodes if n.type == "OUTPUT_MATERIAL"), None)
        bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
        if not out or not bsdf or bsdf_input_name not in bsdf.inputs:
            continue
        prev = out.inputs["Surface"].links[0].from_socket if out.inputs["Surface"].is_linked else None
        em = nt.nodes.new("ShaderNodeEmission")
        em.inputs["Strength"].default_value = 1.0
        src = bsdf.inputs[bsdf_input_name]
        if src.is_linked:
            nt.links.new(src.links[0].from_socket, em.inputs["Color"])
        else:
            val = src.default_value
            em.inputs["Color"].default_value = tuple(val) if hasattr(val, "__len__") else (val, val, val, 1.0)
        nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
        undo.append((nt, em, out, prev))
    return undo


def _restore_override(undo):
    for nt, node, out, prev in reversed(undo):
        nt.nodes.remove(node)
        if prev is not None:
            nt.links.new(prev, out.inputs["Surface"])


def _bake_single_map(high, low, low_mat, map_key, img, high_mats):
    nt = low_mat.node_tree
    tex_node = nt.nodes.new("ShaderNodeTexImage")
    tex_node.image = img
    for n in nt.nodes:
        n.select = False
    tex_node.select = True
    nt.nodes.active = tex_node
    for ob in bpy.context.scene.objects:
        ob.select_set(ob in (high, low))
    bpy.context.view_layer.objects.active = low
    undo = []
    try:
        if map_key in ("normal", "ao", "roughness"):
            res = bpy.ops.object.bake(type=map_key.upper())
        elif map_key == "diffuse":
            undo = _emit_override(high_mats, "Base Color")
            res = bpy.ops.object.bake(type="EMIT") if undo else bpy.ops.object.bake(type="DIFFUSE", pass_filter={"COLOR"})
        elif map_key == "metallic":
            undo = _emit_override(high_mats, "Metallic")
            res = bpy.ops.object.bake(type="EMIT")
        else:
            raise ValueError(f"Unsupported bake map: {map_key}")
        if res != {"FINISHED"}:
            raise RuntimeError(f"Cycles bake failed for map: {map_key}")
    finally:
        _restore_override(undo)
        nt.nodes.remove(tex_node)


def _wire_baked_material(low_mat, diffuse_img, normal_img, orm_img):
    nt = low_mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    tex_bc = nt.nodes.new("ShaderNodeTexImage")
    tex_bc.image = diffuse_img
    nt.links.new(tex_bc.outputs["Color"], bsdf.inputs["Base Color"])
    tex_n, nmap = nt.nodes.new("ShaderNodeTexImage"), nt.nodes.new("ShaderNodeNormalMap")
    tex_n.image = normal_img
    nt.links.new(tex_n.outputs["Color"], nmap.inputs["Color"])
    nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    tex_orm, sep = nt.nodes.new("ShaderNodeTexImage"), nt.nodes.new("ShaderNodeSeparateColor")
    tex_orm.image = orm_img
    nt.links.new(tex_orm.outputs["Color"], sep.inputs["Color"])
    nt.links.new(sep.outputs["Green"], bsdf.inputs["Roughness"])
    nt.links.new(sep.outputs["Blue"], bsdf.inputs["Metallic"])
    ng = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
    ng.interface.new_socket("Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
    grp = nt.nodes.new("ShaderNodeGroup")
    grp.node_tree = ng
    nt.links.new(sep.outputs["Red"], grp.inputs["Occlusion"])


def run(input_path, out_dir, target_faces=800, res=512, samples=16, margin_px=16, extrusion=0.0, device="AUTO"):
    in_abs, out_abs = os.path.abspath(input_path), os.path.abspath(out_dir)
    if not os.path.isfile(in_abs):
        raise FileNotFoundError(f"Input asset not found: {in_abs}")
    os.makedirs(out_abs, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    _import_asset(in_abs)
    src_meshes = mesh_objects()
    if not src_meshes:
        raise ValueError("No mesh objects found for quad clay bake")
    high = _build_joined_high(src_meshes)
    for orig in src_meshes:
        orig.hide_render = orig.hide_viewport = True
    low = _remesh_to_quads(high, target_faces)
    _unwrap_low(low, res, margin_px)
    low_mat = bpy.data.materials.new("M_QuadClay")
    low.data.materials.append(low_mat)
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    backend = _configure_cycles_device(sc, device)
    sc.cycles.samples, sc.cycles.use_denoising = max(1, int(samples)), False
    bpy.context.view_layer.update()
    ext = float(extrusion) if extrusion and extrusion > 0.0 else max(max(low.dimensions.length, 1e-3) * 0.03, 0.005)
    bake = sc.render.bake
    bake.use_selected_to_active, bake.cage_extrusion, bake.max_ray_distance = True, ext, ext * 2.5
    bake.margin, bake.margin_type = int(margin_px), "EXTEND"
    bake.normal_space, bake.normal_r, bake.normal_g, bake.normal_b = "TANGENT", "POS_X", "POS_Y", "POS_Z"
    bake.target, bake.use_clear = "IMAGE_TEXTURES", True
    high_mats = [s.material for s in high.material_slots if s.material is not None]
    specs = (
        ("normal", "T_QuadClay_Normal.png", "Non-Color", (0.5, 0.5, 1.0, 1.0)),
        ("diffuse", "T_QuadClay_Diffuse.png", "sRGB", (0.0, 0.0, 0.0, 1.0)),
        ("roughness", "T_QuadClay_Roughness.png", "Non-Color", (0.5, 0.5, 0.5, 1.0)),
        ("ao", "T_QuadClay_AO.png", "Non-Color", (1.0, 1.0, 1.0, 1.0)),
        ("metallic", "T_QuadClay_Metallic.png", "Non-Color", (0.0, 0.0, 0.0, 1.0)),
    )
    baked_imgs, map_paths = {}, {}
    for key, fname, cs, bg in specs:
        img = bpy.data.images.new(f"T_QuadClay_{key}", res, res, alpha=False, is_data=(cs != "sRGB"))
        img.colorspace_settings.name, img.generated_color = cs, bg
        _bake_single_map(high, low, low_mat, key, img, high_mats)
        fpath = os.path.join(out_abs, fname)
        img.filepath_raw, img.file_format = fpath, "PNG"
        img.save()
        baked_imgs[key], map_paths[key] = img, fpath
    chans = []
    for k in ("ao", "roughness", "metallic"):
        buf = np.empty(res * res * 4, dtype=np.float32)
        baked_imgs[k].pixels.foreach_get(buf)
        chans.append(buf.reshape((-1, 4))[:, 0])
    orm_img = bpy.data.images.new("T_QuadClay_ORM", res, res, alpha=False, is_data=True)
    orm_img.colorspace_settings.name = "Non-Color"
    orm_img.pixels.foreach_set(np.stack(chans + [np.ones(res * res, dtype=np.float32)], axis=-1).ravel())
    orm_path = os.path.join(out_abs, "T_QuadClay_ORM.png")
    orm_img.filepath_raw, orm_img.file_format = orm_path, "PNG"
    orm_img.save()
    map_paths["orm"] = orm_path
    _wire_baked_material(low_mat, baked_imgs["diffuse"], baked_imgs["normal"], orm_img)
    for ob in bpy.context.scene.objects:
        ob.select_set(ob == low)
    bpy.context.view_layer.objects.active = low
    glb_path = os.path.join(out_abs, "quad_clay.glb")
    checked_export(bpy.ops.export_scene.gltf, filepath=glb_path, use_selection=True, export_format="GLB", export_yup=True, export_apply=True)
    polys = low.data.polygons
    high.data.calc_loop_triangles()
    low.data.calc_loop_triangles()
    report = {
        "ok": os.path.isfile(glb_path) and os.path.getsize(glb_path) > 0 and len(polys) > 0, "device": backend,
        "high_faces": len(high.data.polygons), "high_tris": len(high.data.loop_triangles),
        "quad_faces": len(polys), "quad_tris": len(low.data.loop_triangles),
        "quad_ratio": round(sum(1 for p in polys if len(p.vertices) == 4) / max(len(polys), 1), 4),
        "extrusion": round(ext, 5), "res": int(res), "samples": int(samples), "maps": map_paths, "output_glb": glb_path,
    }
    with open(os.path.join(out_abs, "quad_clay_report.json"), "w", encoding="utf-8") as fh:
        json.dump(report, fh, indent=2)
    return report


def main():
    args = _parse_cli(sys.argv)
    report = run(args.input, args.out_dir, args.target_faces, args.res, args.samples, args.margin_px, args.extrusion, args.device)
    print("@@JSON@@" + json.dumps(report))
    if not report["ok"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
