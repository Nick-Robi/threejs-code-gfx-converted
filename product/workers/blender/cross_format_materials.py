import os

import bpy

import channel_packer as packer

NEUTRAL_INPUTS = {
    "Transmission Weight": 0.0, "Coat Weight": 0.0, "Sheen Weight": 0.0, "Subsurface Weight": 0.0,
    "Thin Film Thickness": 0.0, "Anisotropic": 0.0, "IOR": 1.5, "Specular IOR Level": 0.5,
}
PACK_SLOTS = {
    "ue5": {"base": "BaseColor", "normal": "Normal_DX", "mask": "ORM", "emissive": "Emissive"},
    "unity": {"base": "BaseMap", "normal": "Normal_GL", "mask": "MetallicSmoothness", "emissive": "Emissive"},
}


def scene_materials(meshes):
    seen, mats = set(), []
    for ob in meshes:
        for slot in ob.material_slots:
            if slot.material is not None and slot.material.name not in seen:
                seen.add(slot.material.name)
                mats.append(slot.material)
    return mats


def _principled(mat):
    return next((n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None) if mat.node_tree else None


def neutralize_materials(meshes):
    # WHY(compat): FBX and UsdPreviewSurface cannot carry `KHR_materials_transmission`, clearcoat, sheen or iridescence lobes.
    for mat in scene_materials(meshes):
        bsdf = _principled(mat)
        if bsdf is None:
            continue
        for out in [n for n in mat.node_tree.nodes if n.type == "OUTPUT_MATERIAL"]:
            for link in list(out.inputs["Volume"].links):
                mat.node_tree.links.remove(link)
        opacity = 1.0
        for name, value in NEUTRAL_INPUTS.items():
            sock = bsdf.inputs.get(name)
            if sock is None:
                continue
            if name == "Transmission Weight" and not sock.is_linked:
                opacity = 1.0 - float(sock.default_value)
            for link in list(sock.links):
                mat.node_tree.links.remove(link)
            sock.default_value = value
        alpha = bsdf.inputs.get("Alpha")
        if alpha is not None and not alpha.is_linked and (opacity < 1.0 or float(alpha.default_value) < 1.0):
            alpha.default_value = 1.0
            mat.surface_render_method = "DITHERED"


def _image_node(nt, path, colorspace):
    node = nt.nodes.new("ShaderNodeTexImage")
    node.image = bpy.data.images.load(path)
    node.image.colorspace_settings.name = colorspace
    return node


def _bind_pack_material(mat, stem, slots, flavour):
    nt = mat.node_tree
    nt.nodes.clear()
    bsdf, out = nt.nodes.new("ShaderNodeBsdfPrincipled"), nt.nodes.new("ShaderNodeOutputMaterial")
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    path = lambda key: f"{stem}_{slots[key]}.png"
    nt.links.new(_image_node(nt, path("base"), "sRGB").outputs["Color"], bsdf.inputs["Base Color"])
    if os.path.isfile(path("normal")):
        tex, nmap = _image_node(nt, path("normal"), "Non-Color"), nt.nodes.new("ShaderNodeNormalMap")
        source = tex.outputs["Color"]
        if flavour == "ue5":
            sep, inv, comb = nt.nodes.new("ShaderNodeSeparateColor"), nt.nodes.new("ShaderNodeMath"), nt.nodes.new("ShaderNodeCombineColor")
            inv.operation, inv.inputs[0].default_value = "SUBTRACT", 1.0
            nt.links.new(source, sep.inputs["Color"])
            nt.links.new(sep.outputs["Green"], inv.inputs[1])
            nt.links.new(sep.outputs["Red"], comb.inputs["Red"])
            nt.links.new(inv.outputs["Value"], comb.inputs["Green"])
            nt.links.new(sep.outputs["Blue"], comb.inputs["Blue"])
            source = comb.outputs["Color"]
        nt.links.new(source, nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    if os.path.isfile(path("mask")):
        tex, sep = _image_node(nt, path("mask"), "Non-Color"), nt.nodes.new("ShaderNodeSeparateColor")
        nt.links.new(tex.outputs["Color"], sep.inputs["Color"])
        if flavour == "ue5":
            nt.links.new(sep.outputs["Green"], bsdf.inputs["Roughness"])
            nt.links.new(sep.outputs["Blue"], bsdf.inputs["Metallic"])
        else:
            rough = nt.nodes.new("ShaderNodeMath")
            rough.operation, rough.inputs[0].default_value = "SUBTRACT", 1.0
            nt.links.new(tex.outputs["Alpha"], rough.inputs[1])
            nt.links.new(rough.outputs["Value"], bsdf.inputs["Roughness"])
            nt.links.new(sep.outputs["Red"], bsdf.inputs["Metallic"])
    if os.path.isfile(path("emissive")):
        nt.links.new(_image_node(nt, path("emissive"), "sRGB").outputs["Color"], bsdf.inputs["Emission Color"])
        bsdf.inputs["Emission Strength"].default_value = 1.0


def bind_pack_textures(asset_path, meshes):
    tex_dir = os.path.join(os.path.dirname(asset_path), "textures")
    names = os.listdir(tex_dir) if os.path.isdir(tex_dir) else []
    flavour = "ue5" if any(n.endswith("_Normal_DX.png") for n in names) else ("unity" if any(n.endswith("_BaseMap.png") for n in names) else None)
    if flavour is None:
        return "embedded"
    # WHY(compat): Engine packs bind texture maps by material name through `ue5_interchange_import.py` and the Unity postprocessor.
    for mat in scene_materials(meshes):
        stem = os.path.join(tex_dir, f"T_{packer.sanitize_name(mat.name)}")
        if os.path.isfile(f"{stem}_{PACK_SLOTS[flavour]['base']}.png"):
            _bind_pack_material(mat, stem, PACK_SLOTS[flavour], flavour)
    return f"{flavour}_pack"


def _usd_double_sided(asset_path):
    from pxr import Usd, UsdGeom
    stage = Usd.Stage.Open(asset_path)
    return {prim.GetName(): bool(UsdGeom.Mesh(prim).GetDoubleSidedAttr().Get()) for prim in stage.Traverse() if prim.IsA(UsdGeom.Mesh)}


def apply_sidedness(asset_path, kind, meshes):
    if kind == "gltf":
        return "gltf_doubleSided"
    if kind == "fbx":
        # WHY(compat): `FBX_COMMON` exports carry no double-sided flag, and Unity and Unreal Engine cull back faces by default.
        for mat in scene_materials(meshes):
            mat.use_backface_culling = True
        return "engine_default_cull"
    flags = _usd_double_sided(asset_path)
    for ob in meshes:
        double_sided = flags.get(ob.data.name, flags.get(ob.name, False))
        for slot in ob.material_slots:
            if slot.material is not None:
                slot.material.use_backface_culling = not double_sided
    return "usd_mesh_doubleSided"


def material_summary(meshes):
    rows = []
    for mat in scene_materials(meshes):
        bsdf = _principled(mat)
        images = [n.image for n in mat.node_tree.nodes if n.type == "TEX_IMAGE" and n.image is not None] if mat.node_tree else []
        rows.append({
            "name": mat.name, "backface_culling": bool(mat.use_backface_culling), "principled": bsdf is not None,
            "linked_inputs": sorted(i.name for i in bsdf.inputs if i.is_linked) if bsdf else [],
            "images": len(images), "unresolved_images": sorted(i.name for i in images if min(i.size) <= 0),
        })
    return rows


def show_shading_normals(meshes):
    for mat in scene_materials(meshes):
        nt = mat.node_tree
        bsdf = _principled(mat)
        normal_in = bsdf.inputs.get("Normal") if bsdf else None
        linked = normal_in is not None and normal_in.is_linked
        source = normal_in.links[0].from_socket if linked else nt.nodes.new("ShaderNodeNewGeometry").outputs["Normal"]
        encode, emit = nt.nodes.new("ShaderNodeVectorMath"), nt.nodes.new("ShaderNodeEmission")
        encode.operation = "MULTIPLY_ADD"
        encode.inputs[1].default_value, encode.inputs[2].default_value = (0.5, 0.5, 0.5), (0.5, 0.5, 0.5)
        nt.links.new(source, encode.inputs[0])
        nt.links.new(encode.outputs["Vector"], emit.inputs["Color"])
        for out in [n for n in nt.nodes if n.type == "OUTPUT_MATERIAL"]:
            nt.links.new(emit.outputs["Emission"], out.inputs["Surface"])
        mat.surface_render_method = "DITHERED"
