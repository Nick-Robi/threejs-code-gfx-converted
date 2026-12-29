import argparse
import json
import math
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)
import channel_packer as packer
from cross_format_materials import apply_sidedness, bind_pack_textures, material_summary, neutralize_materials, show_shading_normals
from gltf_postprocess import mesh_objects, reset_scene

VIEWS = ((35.0, 18.0), (125.0, 18.0), (215.0, 18.0), (305.0, 40.0))
THRESHOLDS = {
    "min_silhouette_iou": 0.985, "max_mean_delta_e": 2.5, "max_p95_delta_e": 10.0, "max_outlier_fraction": 0.005,
    "max_mean_normal_deg": 3.0, "max_p95_normal_deg": 12.0,
}
OUTLIER_DELTA_E = 12.0
SUN_DIRECTIONS = (((0.45, -0.55, 0.70), 2.4), ((-0.60, 0.50, 0.35), 1.2))
USD_EXTENSIONS = (".usd", ".usda", ".usdc", ".usdz")


def _parse_args(argv):
    ap = argparse.ArgumentParser(prog="cross_format_audit.py")
    ap.add_argument("--canonical", required=True)
    ap.add_argument("--candidate", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--renders-dir", default="")
    ap.add_argument("--res", type=int, default=512)
    ap.add_argument("--samples", type=int, default=16)
    for key, val in THRESHOLDS.items():
        ap.add_argument("--" + key.replace("_", "-"), type=float, default=val)
    return ap.parse_args(argv[argv.index("--") + 1 :] if "--" in argv else [])


def import_asset(path):
    ext = os.path.splitext(path)[1].lower()
    reset_scene()
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=path)
    elif ext == ".fbx":
        bpy.ops.import_scene.fbx(filepath=path)
    elif ext in USD_EXTENSIONS:
        bpy.ops.wm.usd_import(filepath=path)
    else:
        raise ValueError(f"Unsupported asset format: {ext}")
    meshes = mesh_objects()
    if not meshes:
        raise ValueError(f"No mesh objects imported from {path}")
    kind = "fbx" if ext == ".fbx" else ("usd" if ext in USD_EXTENSIONS else "gltf")
    binding = bind_pack_textures(path, meshes) if kind == "fbx" else "embedded"
    sidedness = apply_sidedness(path, kind, meshes)
    neutralize_materials(meshes)
    return meshes, {"format": kind, "texture_binding": binding, "sidedness_model": sidedness, "materials": material_summary(meshes)}


def world_bounds(meshes):
    bpy.context.view_layer.update()
    lo, hi = np.full(3, np.inf), np.full(3, -np.inf)
    for ob in meshes:
        count = len(ob.data.vertices)
        if count == 0:
            continue
        co = np.empty(count * 3, dtype=np.float32)
        ob.data.vertices.foreach_get("co", co)
        world = co.reshape(count, 3) @ np.array(ob.matrix_world.to_3x3()).T + np.array(ob.matrix_world.translation)
        lo, hi = np.minimum(lo, world.min(axis=0)), np.maximum(hi, world.max(axis=0))
    return lo, hi


def setup_scene(res, samples):
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x = scene.render.resolution_y = res
    scene.render.resolution_percentage = 100
    scene.render.film_transparent = True
    scene.render.image_settings.file_format, scene.render.image_settings.color_mode = "PNG", "RGBA"
    scene.render.image_settings.color_depth = "8"
    scene.view_settings.view_transform, scene.view_settings.look = "Standard", "None"
    scene.view_settings.exposure, scene.view_settings.gamma = 0.0, 1.0
    scene.display_settings.display_device = "sRGB"
    scene.eevee.taa_render_samples = samples
    for attr in ("use_raytracing", "use_gtao", "use_shadows"):
        if hasattr(scene.eevee, attr):
            setattr(scene.eevee, attr, False)
    world = bpy.data.worlds.new("T2A_AuditWorld")
    scene.world = world
    background = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    background.inputs["Color"].default_value, background.inputs["Strength"].default_value = (0.5, 0.5, 0.5, 1.0), 0.6
    for idx, (direction, energy) in enumerate(SUN_DIRECTIONS):
        light = bpy.data.lights.new(f"T2A_AuditSun{idx}", "SUN")
        light.energy, light.use_shadow = energy, False
        ob = bpy.data.objects.new(light.name, light)
        scene.collection.objects.link(ob)
        ob.rotation_euler = Vector(direction).normalized().to_track_quat("Z", "Y").to_euler()
    cam_data = bpy.data.cameras.new("T2A_AuditCamera")
    cam_data.type = "ORTHO"
    camera = bpy.data.objects.new("T2A_AuditCamera", cam_data)
    scene.collection.objects.link(camera)
    scene.camera = camera
    return scene, camera


def render_views(meshes, bounds, res, samples, prefix):
    scene, camera = setup_scene(res, samples)
    lo, hi = bounds
    centre, radius = (lo + hi) * 0.5, float(np.linalg.norm(hi - lo)) * 0.5
    camera.data.ortho_scale = radius * 2.1
    camera.data.clip_start, camera.data.clip_end = radius * 0.05, radius * 8.0
    paths = {"color": [], "normal": []}
    for pass_name in ("color", "normal"):
        if pass_name == "normal":
            # WHY(invariant): The Raw view transform keeps emitted normals linear so `_normal_error_deg` decodes them as 2c-1.
            show_shading_normals(meshes)
            scene.view_settings.view_transform = "Raw"
        for idx, (azimuth, elevation) in enumerate(VIEWS):
            az, el = math.radians(azimuth), math.radians(elevation)
            offset = Vector((math.cos(el) * math.cos(az), math.cos(el) * math.sin(az), math.sin(el)))
            camera.location = Vector(centre.tolist()) + offset * radius * 4.0
            camera.rotation_euler = offset.to_track_quat("Z", "Y").to_euler()
            scene.render.filepath = f"{prefix}_{pass_name}{idx}.png"
            bpy.ops.render.render(write_still=True)
            paths[pass_name].append(scene.render.filepath)
    return paths


def _load_rgba(path):
    img = bpy.data.images.load(path)
    try:
        img.colorspace_settings.name = "Non-Color"
        return packer.read_image_rgba(img).copy()
    finally:
        bpy.data.images.remove(img)


def _srgb_to_lab(rgb):
    lin = packer._srgb_to_linear(rgb).astype(np.float64)
    xyz = lin @ np.array([[0.4124564, 0.2126729, 0.0193339], [0.3575761, 0.7151522, 0.1191920], [0.1804375, 0.0721750, 0.9503041]])
    scaled = xyz / np.array([0.95047, 1.0, 1.08883])
    f = np.where(scaled > 0.008856, np.cbrt(scaled), 7.787 * scaled + 16.0 / 116.0)
    return np.stack([116.0 * f[..., 1] - 16.0, 500.0 * (f[..., 0] - f[..., 1]), 200.0 * (f[..., 1] - f[..., 2])], axis=-1)


def _normal_error_deg(ref_path, cand_path):
    ref, cand = _load_rgba(ref_path), _load_rgba(cand_path)
    both = (ref[..., 3] > 0.99) & (cand[..., 3] > 0.99)
    if not both.any():
        return 0.0, 0.0
    a, b = ref[..., :3][both] * 2.0 - 1.0, cand[..., :3][both] * 2.0 - 1.0
    cosine = (a * b).sum(axis=1) / np.maximum(np.linalg.norm(a, axis=1) * np.linalg.norm(b, axis=1), 1e-6)
    angle = np.degrees(np.arccos(np.clip(cosine, -1.0, 1.0)))
    return float(angle.mean()), float(np.percentile(angle, 95))


def compare_view(ref_path, cand_path, ref_normal, cand_normal, thresholds):
    ref, cand = _load_rgba(ref_path), _load_rgba(cand_path)
    mean_deg, p95_deg = _normal_error_deg(ref_normal, cand_normal)
    ref_mask, cand_mask = ref[..., 3] > 0.5, cand[..., 3] > 0.5
    union = ref_mask | cand_mask
    iou = float((ref_mask & cand_mask).sum()) / float(max(1, union.sum()))
    backdrop = np.array([0.5, 0.5, 0.5], dtype=np.float32)
    ref_rgb = ref[..., :3] * ref[..., 3:4] + backdrop * (1.0 - ref[..., 3:4])
    cand_rgb = cand[..., :3] * cand[..., 3:4] + backdrop * (1.0 - cand[..., 3:4])
    delta = np.linalg.norm(_srgb_to_lab(ref_rgb) - _srgb_to_lab(cand_rgb), axis=-1)[union]
    mean_de, p95_de = (float(delta.mean()), float(np.percentile(delta, 95))) if delta.size else (0.0, 0.0)
    outliers = float((delta > OUTLIER_DELTA_E).mean()) if delta.size else 0.0
    reasons = []
    if not ref_mask.any():
        reasons.append("reference silhouette is empty")
    if iou < thresholds["min_silhouette_iou"]:
        reasons.append(f"silhouette IoU {iou:.4f} < {thresholds['min_silhouette_iou']}")
    if mean_de > thresholds["max_mean_delta_e"]:
        reasons.append(f"mean dE {mean_de:.3f} > {thresholds['max_mean_delta_e']}")
    if p95_de > thresholds["max_p95_delta_e"]:
        reasons.append(f"p95 dE {p95_de:.3f} > {thresholds['max_p95_delta_e']}")
    if outliers > thresholds["max_outlier_fraction"]:
        reasons.append(f"{outliers:.4f} of pixels exceed dE {OUTLIER_DELTA_E} (limit {thresholds['max_outlier_fraction']})")
    if mean_deg > thresholds["max_mean_normal_deg"]:
        reasons.append(f"mean shading-normal error {mean_deg:.2f} deg > {thresholds['max_mean_normal_deg']}")
    if p95_deg > thresholds["max_p95_normal_deg"]:
        reasons.append(f"p95 shading-normal error {p95_deg:.2f} deg > {thresholds['max_p95_normal_deg']}")
    return {
        "silhouette_iou": round(iou, 5), "mean_delta_e": round(mean_de, 4), "p95_delta_e": round(p95_de, 4),
        "mean_normal_deg": round(mean_deg, 3), "p95_normal_deg": round(p95_deg, 3),
        "outlier_fraction": round(outliers, 5), "reference": ref_path, "candidate": cand_path, "passed": not reasons, "failed_reasons": reasons,
    }


def run(canonical, candidate, renders_dir, res, samples, thresholds):
    os.makedirs(renders_dir, exist_ok=True)
    ref_meshes, ref_info = import_asset(canonical)
    bounds = world_bounds(ref_meshes)
    ref_paths = render_views(ref_meshes, bounds, res, samples, os.path.join(renders_dir, "ref"))
    cand_meshes, cand_info = import_asset(candidate)
    cand_paths = render_views(cand_meshes, bounds, res, samples, os.path.join(renders_dir, "cand"))
    views = []
    for idx in range(len(VIEWS)):
        view = compare_view(ref_paths["color"][idx], cand_paths["color"][idx], ref_paths["normal"][idx], cand_paths["normal"][idx], thresholds)
        view.update({"index": idx, "azimuth_deg": VIEWS[idx][0], "elevation_deg": VIEWS[idx][1]})
        views.append(view)
    return {
        "passed": all(v["passed"] for v in views), "blender_version": bpy.app.version_string, "engine": "BLENDER_EEVEE",
        "resolution": res, "samples": samples, "thresholds": thresholds, "canonical": canonical, "candidate": candidate,
        "canonical_scene": ref_info, "candidate_scene": cand_info, "views": views,
        "aggregate": {
            "min_silhouette_iou": min(v["silhouette_iou"] for v in views),
            "max_mean_delta_e": max(v["mean_delta_e"] for v in views), "max_p95_delta_e": max(v["p95_delta_e"] for v in views),
            "max_outlier_fraction": max(v["outlier_fraction"] for v in views),
            "max_mean_normal_deg": max(v["mean_normal_deg"] for v in views), "max_p95_normal_deg": max(v["p95_normal_deg"] for v in views),
        },
        "failed_reasons": [f"view {v['index']}: {r}" for v in views for r in v["failed_reasons"]],
    }


def main():
    args = _parse_args(sys.argv)
    out_path = os.path.abspath(args.out)
    renders_dir = os.path.abspath(args.renders_dir) if args.renders_dir else os.path.splitext(out_path)[0] + "_renders"
    thresholds = {key: getattr(args, key) for key in THRESHOLDS}
    report = run(os.path.abspath(args.canonical), os.path.abspath(args.candidate), renders_dir, args.res, args.samples, thresholds)
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(report, fh, indent=2)
    sys.stdout.flush()
    print("\n@@JSON@@" + json.dumps({k: report[k] for k in ("passed", "aggregate", "failed_reasons")}), flush=True)
    if not report["passed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
