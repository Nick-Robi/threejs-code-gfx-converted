import contextlib
import os
import struct
import tempfile
import zlib

import bpy
import numpy as np

import channel_packer as packer
from clamped_materials import material_override_scope

ROLE_DIVISOR = {"base_color": 1, "normal": 1, "orm": 2, "emissive": 2, "extra": 2}
SMALL_SHARE, MEDIUM_SHARE, TIERED_MATERIAL_COUNT = 0.03, 0.12, 4
PNG_COLOR_TYPE = {1: 0, 3: 2, 4: 6}


def _png_chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def encode_png(u8):
    h, w, c = u8.shape
    raw = u8.astype(np.int16)
    left, up, up_left = np.zeros_like(raw), np.zeros_like(raw), np.zeros_like(raw)
    left[:, 1:], up[1:], up_left[1:, 1:] = raw[:, :-1], raw[:-1], raw[:-1, :-1]
    pred = left + up - up_left
    da, db, dc = np.abs(pred - left), np.abs(pred - up), np.abs(pred - up_left)
    paeth = np.where((da <= db) & (da <= dc), left, np.where(db <= dc, up, up_left))
    filtered = np.stack([
        (cand & 0xFF).astype(np.uint8).reshape(h, w * c)
        for cand in (raw, raw - left, raw - up, raw - ((left + up) >> 1), raw - paeth)
    ])
    cost = np.minimum(filtered, 256 - filtered.astype(np.int16)).sum(axis=2)
    best = cost.argmin(axis=0)
    rows = np.empty((h, w * c + 1), dtype=np.uint8)
    rows[:, 0], rows[:, 1:] = best, filtered[best, np.arange(h)]
    head = struct.pack(">IIBBBBB", w, h, 8, PNG_COLOR_TYPE[c], 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + _png_chunk(b"IHDR", head) + _png_chunk(b"IDAT", zlib.compress(rows.tobytes(), 6)) + _png_chunk(b"IEND", b"")


def image_role(node, depth=4):
    sockets, frontier = set(), [node]
    for _ in range(depth):
        following = []
        for current in frontier:
            for out in current.outputs:
                for link in out.links:
                    if link.to_node.type == "NORMAL_MAP":
                        return "normal"
                    if link.to_node.type in ("BSDF_PRINCIPLED", "GROUP"):
                        sockets.add(link.to_socket.name)
                    else:
                        following.append(link.to_node)
        frontier = following
    if "Normal" in sockets:
        return "normal"
    if sockets & {"Base Color", "Alpha"}:
        return "base_color"
    if "Emission Color" in sockets:
        return "emissive"
    return "orm" if sockets & {"Roughness", "Metallic", "Occlusion"} else "extra"


def material_area_shares(meshes):
    areas, total = {}, 0.0
    for ob in meshes:
        count = len(ob.data.polygons)
        if count == 0:
            continue
        area, index = np.empty(count, dtype=np.float32), np.empty(count, dtype=np.int32)
        ob.data.polygons.foreach_get("area", area)
        ob.data.polygons.foreach_get("material_index", index)
        scale = abs(ob.matrix_world.determinant()) ** (2.0 / 3.0)
        for slot_idx, slot in enumerate(ob.material_slots):
            if slot.material is not None:
                areas[slot.material.name] = areas.get(slot.material.name, 0.0) + float(area[index == slot_idx].sum()) * scale
        total += float(area.sum()) * scale
    return {name: (val / total if total > 0.0 else 1.0) for name, val in areas.items()}


def target_dim(role, share, material_count, max_res):
    cap = max(1, max_res // ROLE_DIVISOR[role])
    if material_count < TIERED_MATERIAL_COUNT:
        return cap
    min_dim = max(1, max_res // 2)
    floor = min_dim if role in ("base_color", "normal") else max(min_dim // 2, 256)
    if share < SMALL_SHARE:
        return min(cap, max(cap // 4, floor))
    if share < MEDIUM_SHARE:
        return min(cap, max(cap // 2, floor))
    return cap


def _plan(materials, meshes, max_res):
    shares, plan = material_area_shares(meshes), {}
    for mat in materials:
        for node in mat.node_tree.nodes if mat.node_tree else ():
            if node.type != "TEX_IMAGE" or node.image is None or min(node.image.size) <= 0:
                continue
            role = image_role(node)
            dim = target_dim(role, shares.get(mat.name, 1.0), len(materials), max_res)
            entry = plan.setdefault(node.image.name, {"image": node.image, "role": role, "target": dim})
            entry["target"] = max(entry["target"], dim)
    return plan


def _stage(entry, work_dir):
    img, role, target = entry["image"], entry["role"], entry["target"]
    width, height = int(img.size[0]), int(img.size[1])
    is_normal = role == "normal"
    data = packer._packed_png8_bytes(img, (height, width)) if max(width, height) <= target else None
    reencoded = data is None
    if reencoded:
        # WHY(spec): glTF sRGB colour averages in linear light, normals in unit-vector space, ORM data as a plain box filter.
        arr = packer.clamp_resolution(packer.read_image_rgba(img), target, is_normal=is_normal, is_srgb=(not is_normal and img.colorspace_settings.name == "sRGB"))
        u8 = np.clip(np.rint(arr[::-1] * 255.0), 0, 255).astype(np.uint8)
        data = encode_png(u8[:, :, :3] if int(u8[:, :, 3].min()) == 255 else u8)
    path = os.path.join(work_dir, f"{img.name}.png")
    with open(path, "wb") as fh:
        fh.write(data)
    staged = bpy.data.images.load(path)
    staged.colorspace_settings.name, staged.alpha_mode = img.colorspace_settings.name, img.alpha_mode
    record = {
        "name": img.name, "role": role, "source": [width, height], "exported": [int(staged.size[0]), int(staged.size[1])],
        "bytes": len(data), "reencoded": reencoded,
    }
    return staged, record


@contextlib.contextmanager
def usdz_texture_scope(materials, meshes, max_res):
    with tempfile.TemporaryDirectory(prefix="t2a_usdz_tex_") as work_dir:
        staged, records = {}, []
        for name, entry in sorted(_plan(materials, meshes, max_res).items()):
            staged[name], record = _stage(entry, work_dir)
            records.append(record)
        mat_map = {}
        for mat in materials:
            if not mat.node_tree or not any(n.type == "TEX_IMAGE" and n.image and n.image.name in staged for n in mat.node_tree.nodes):
                continue
            clone = mat.copy()
            for node in clone.node_tree.nodes:
                if node.type == "TEX_IMAGE" and node.image is not None and node.image.name in staged:
                    node.image = staged[node.image.name]
            mat_map[mat] = clone
        with material_override_scope(mat_map, list(staged.values()), list(mat_map.items()), meshes):
            yield records
