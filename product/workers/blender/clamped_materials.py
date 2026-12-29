import contextlib

import bpy

import channel_packer as packer


def _image_pairs(mat_map):
    pairs, seen = [], set()
    for src, clone in mat_map.items():
        for node in clone.node_tree.nodes:
            if node.type != "TEX_IMAGE" or node.image is None:
                continue
            src_node = src.node_tree.nodes.get(node.name)
            src_img = src_node.image if src_node is not None and src_node.type == "TEX_IMAGE" else None
            if src_img is None or src_img == node.image or src_img.name in seen or node.image.name in seen:
                continue
            seen.update((src_img.name, node.image.name))
            pairs.append((src_img, node.image))
    return pairs


def _swap_names(pairs):
    swapped = []
    for idx, (orig, clone) in enumerate(pairs):
        name = orig.name
        orig.name = f"__t2a_shadowed_{idx}__"
        clone.name = name
        swapped.append((orig, clone, name))
    return swapped


def _restore_names(swapped):
    for idx, (orig, clone, name) in enumerate(swapped):
        clone.name = f"__t2a_clone_{idx}__"
        orig.name = name


@contextlib.contextmanager
def material_override_scope(mat_map, tmp_images, name_pairs, rebind_objects=()):
    # WHY(invariant): Clones export under the source names; Blender would otherwise write `Material.copy` duplicates as `name.001`.
    swapped = _swap_names(name_pairs)
    rebound = []
    try:
        for ob in rebind_objects:
            for idx, slot in enumerate(ob.material_slots):
                if slot.material in mat_map:
                    rebound.append((ob, idx, slot.material))
                    slot.material = mat_map[slot.material]
        yield mat_map
    finally:
        for ob, idx, original in rebound:
            ob.material_slots[idx].material = original
        _restore_names(swapped)
        for mat in mat_map.values():
            if mat and mat.users == 0:
                bpy.data.materials.remove(mat)
        for img in tmp_images:
            if img and img.users == 0:
                bpy.data.images.remove(img)


def clamped_material_scope(materials, max_res, rebind_objects=()):
    mat_map, _, tmp_imgs = packer.clone_materials_clamped(materials, max_res)
    return material_override_scope(mat_map, tmp_imgs, list(mat_map.items()) + _image_pairs(mat_map), rebind_objects)
