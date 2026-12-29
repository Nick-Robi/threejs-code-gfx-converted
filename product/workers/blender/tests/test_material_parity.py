import copy
import json
import struct
import sys
import tempfile
import unittest
from pathlib import Path

BLENDER_DIR = Path(__file__).resolve().parents[1]
for extra in (str(BLENDER_DIR), str(Path(__file__).resolve().parent)):
    if extra not in sys.path:
        sys.path.insert(0, extra)
import gltf_material_parity as parity
import gltf_texture_rebind as rebind
from test_blender_adapters import _run_blender

VIEW_RIM = {"model": "fresnel-additive", "color": [1.0, 0.5, 0.25], "power": 2.5, "strength": 0.75}
IRIDESCENCE = "KHR_materials_iridescence"
EXT_TEXTURE_TABLE = (
    ("M_Coat", "KHR_materials_clearcoat", "clearcoatTexture", "coat"), ("M_Coat", "KHR_materials_clearcoat", "clearcoatRoughnessTexture", "coat_rough"),
    ("M_Coat", "KHR_materials_clearcoat", "clearcoatNormalTexture", "coat_normal"), ("M_Coat", IRIDESCENCE, "iridescenceTexture", "oversize_film"),
    ("M_Coat", IRIDESCENCE, "iridescenceThicknessTexture", "oversize_film"), ("M_Coat", "KHR_materials_sheen", "sheenColorTexture", "sheen"),
    ("M_Coat", "KHR_materials_sheen", "sheenRoughnessTexture", "sheen_rough"), ("M_Coat", "KHR_materials_specular", "specularTexture", "spec"),
    ("M_Coat", "KHR_materials_specular", "specularColorTexture", "spec_color"), ("M_Coat", "KHR_materials_anisotropy", "anisotropyTexture", "aniso"),
    ("M_Glass", "KHR_materials_transmission", "transmissionTexture", "transmission"), ("M_Glass", "KHR_materials_volume", "thicknessTexture", "thickness"),
    ("M_Glass", IRIDESCENCE, "iridescenceTexture", "film"), ("M_Glass", IRIDESCENCE, "iridescenceThicknessTexture", "film"),
)
ROBLOX_CAP = 1024

SAMPLER = {"magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071}
CANONICAL_PATCH = {
    "M_Glass": {
        "doubleSided": True, "alphaMode": "BLEND",
        "extensions": {
            "KHR_materials_transmission": {"transmissionFactor": 0.46}, "KHR_materials_ior": {"ior": 1.44},
            "KHR_materials_volume": {"thicknessFactor": 0.08, "attenuationDistance": 0.22, "attenuationColor": [0.1, 0.4, 0.5]},
            IRIDESCENCE: {"iridescenceFactor": 1.0, "iridescenceIor": 1.53, "iridescenceThicknessMinimum": 180.0, "iridescenceThicknessMaximum": 520.0},
        },
    },
    "M_Coat": {
        "emissiveFactor": [1.0, 0.5, 0.25],
        "extensions": {
            "KHR_materials_ior": {"ior": 1.56}, "KHR_materials_emissive_strength": {"emissiveStrength": 2.5},
            "KHR_materials_clearcoat": {"clearcoatFactor": 1.0, "clearcoatRoughnessFactor": 0.03},
            "KHR_materials_iridescence": {
                "iridescenceFactor": 1.0, "iridescenceIor": 1.42,
                "iridescenceThicknessMinimum": 160.0, "iridescenceThicknessMaximum": 520.0,
            },
            "KHR_materials_sheen": {"sheenColorFactor": [0.3, 0.2, 0.1], "sheenRoughnessFactor": 0.4},
            "KHR_materials_specular": {"specularFactor": 0.8, "specularColorFactor": [0.9, 0.8, 0.7]},
            "KHR_materials_anisotropy": {"anisotropyStrength": 0.5, "anisotropyRotation": 0.3},
        },
    },
    "M_Leaf": {"doubleSided": True, "alphaMode": "MASK", "alphaCutoff": 0.35, "extras": {"three2assetViewRim": VIEW_RIM, "three2assetSyntheticAo": True}},
    "M_Flat": {"extensions": {"KHR_materials_unlit": {}}},
}
FIXTURE_BUILDER = """
import bpy, os, sys, numpy as np
out_dir = sys.argv[sys.argv.index('--') + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)
for idx, (name, size) in enumerate((('M_Glass', 1536), ('M_Coat', 1536), ('M_Leaf', 64), ('M_Flat', 64))):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(idx * 1.5, 0.0, 0.5))
    ob = bpy.context.active_object; ob.name = 'Part_' + name
    mat = bpy.data.materials.new(name); nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED')
    im = bpy.data.images.new(name + '_BC', size, size, alpha=True)
    im.pixels.foreach_set(np.tile(np.array([0.2 + 0.2 * idx, 0.5, 0.7, 1.0], dtype=np.float32), (size * size, 1)).ravel())
    im.pack()
    node = nt.nodes.new('ShaderNodeTexImage'); node.image = im
    nt.links.new(node.outputs['Color'], bsdf.inputs['Base Color'])
    ob.data.materials.append(mat)
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'canonical.glb'), export_format='GLB')
"""


def _write_glb(path, doc):
    body = json.dumps(doc).encode("utf-8")
    body += b" " * ((4 - len(body) % 4) % 4)
    Path(path).write_bytes(struct.pack("<III", parity.GLB_MAGIC, 2, 20 + len(body) + 8) + struct.pack("<I4s", len(body), b"JSON") + body + struct.pack("<I4s", 0, b"BIN\x00"))


def _doc(materials):
    return {
        "asset": {"version": "2.0"}, "samplers": [dict(SAMPLER)], "textures": [{"sampler": 0, "source": 0}], "images": [{}],
        "meshes": [{"primitives": [{"attributes": {}, "material": i} for i in range(len(materials))]}], "materials": materials,
    }


def _loss_keys(losses):
    return sorted((item["material"], item["property"]) for item in losses)


class MaterialParityUnitTest(unittest.TestCase):
    def setUp(self):
        self.source = _doc([
            {
                "name": "fin", "doubleSided": True, "alphaMode": "MASK", "alphaCutoff": 0.3, "emissiveFactor": [1.0, 1.0, 1.0],
                "pbrMetallicRoughness": {"baseColorTexture": {"index": 0, "texCoord": 0}, "roughnessFactor": 1.0, "metallicFactor": 0.0},
                "normalTexture": {"index": 0, "scale": 1.0, "texCoord": 0},
                "extensions": {
                    "KHR_materials_ior": {"ior": 1.44}, "KHR_materials_transmission": {"transmissionFactor": 0.46},
                    "KHR_materials_volume": {"thicknessFactor": 0.08, "attenuationColor": [1.0, 1.0, 1.0]},
                    "KHR_materials_clearcoat": {"clearcoatFactor": 0.9, "clearcoatRoughnessFactor": 0.03},
                    "KHR_materials_iridescence": {"iridescenceFactor": 0.5, "iridescenceIor": 1.38, "iridescenceThicknessMinimum": 160.0, "iridescenceThicknessMaximum": 520.0},
                    "KHR_materials_emissive_strength": {"emissiveStrength": 2.1}, "KHR_materials_sheen": {"sheenColorFactor": [0.2, 0.1, 0.0], "sheenRoughnessFactor": 0.4},
                    "KHR_materials_specular": {"specularFactor": 0.6}, "KHR_materials_anisotropy": {"anisotropyStrength": 0.7, "anisotropyRotation": 0.3},
                },
            },
            {"name": "flat", "extensions": {"KHR_materials_unlit": {}}, "pbrMetallicRoughness": {"roughnessFactor": 1.0}},
        ])

    def test_defaults_and_float32_noise_are_not_losses(self):
        cand = copy.deepcopy(self.source)
        fin = cand["materials"][0]
        fin["extensions"]["KHR_materials_ior"]["ior"] = 1.440000057220459
        del fin["extensions"]["KHR_materials_volume"]["attenuationColor"]
        del fin["pbrMetallicRoughness"]["roughnessFactor"]
        del fin["normalTexture"]["scale"]
        del fin["normalTexture"]["texCoord"]
        fin["extensions"]["KHR_materials_dispersion"] = {"dispersion": 0.0}
        self.assertEqual(parity.diff_materials(self.source, cand), [])

    def test_every_roundtrip_loss_class_is_reported_then_restored(self):
        cand = copy.deepcopy(self.source)
        fin, flat = cand["materials"]
        fin["name"], fin["doubleSided"] = "fin.001", False
        del fin["alphaMode"], fin["alphaCutoff"], fin["emissiveFactor"]
        for ext in ("KHR_materials_ior", "KHR_materials_emissive_strength", "KHR_materials_sheen", "KHR_materials_specular", "KHR_materials_anisotropy", "KHR_materials_transmission", "KHR_materials_volume"):
            del fin["extensions"][ext]
        del fin["extensions"]["KHR_materials_clearcoat"]["clearcoatRoughnessFactor"]
        del fin["extensions"]["KHR_materials_iridescence"]["iridescenceThicknessMinimum"], fin["extensions"]["KHR_materials_iridescence"]["iridescenceThicknessMaximum"]
        fin["pbrMetallicRoughness"]["metallicFactor"] = 1.0
        del flat["extensions"]
        flat["pbrMetallicRoughness"]["roughnessFactor"] = 0.9
        expected = sorted([("fin", p) for p in (
            "name", "doubleSided", "alphaMode", "alphaCutoff", "emissiveFactor", "pbrMetallicRoughness/metallicFactor",
            "extensions/KHR_materials_ior/ior", "extensions/KHR_materials_emissive_strength/emissiveStrength",
            "extensions/KHR_materials_sheen/sheenColorFactor", "extensions/KHR_materials_sheen/sheenRoughnessFactor",
            "extensions/KHR_materials_specular/specularFactor", "extensions/KHR_materials_anisotropy/anisotropyStrength",
            "extensions/KHR_materials_anisotropy/anisotropyRotation", "extensions/KHR_materials_transmission/transmissionFactor",
            "extensions/KHR_materials_volume/thicknessFactor", "extensions/KHR_materials_clearcoat/clearcoatRoughnessFactor",
            "extensions/KHR_materials_iridescence/iridescenceThicknessMinimum", "extensions/KHR_materials_iridescence/iridescenceThicknessMaximum",
        )] + [("flat", "extensions/KHR_materials_unlit"), ("flat", "pbrMetallicRoughness/roughnessFactor")])
        self.assertEqual(_loss_keys(parity.diff_materials(self.source, cand)), expected)
        restored = parity.restore_material_properties(self.source, cand)
        self.assertEqual(_loss_keys([{"material": r["material"], "property": r["property"]} for r in restored]), expected)
        self.assertEqual(parity.diff_materials(self.source, cand), [])
        self.assertTrue(cand["materials"][0]["doubleSided"])
        self.assertTrue({"KHR_materials_volume", "KHR_materials_unlit"} <= set(cand["extensionsUsed"]))

    def test_unbound_texture_and_missing_material_fail_enforcement(self):
        with tempfile.TemporaryDirectory(prefix="t2a_parity_") as tmp:
            src_path, cand_path = Path(tmp) / "src.glb", Path(tmp) / "cand.glb"
            cand = copy.deepcopy(self.source)
            del cand["materials"][0]["normalTexture"]
            cand["materials"][0]["doubleSided"] = False
            cand["materials"].pop(1)
            cand["meshes"][0]["primitives"].pop(1)
            _write_glb(src_path, self.source)
            _write_glb(cand_path, cand)
            result = parity.enforce_material_parity(str(src_path), str(cand_path))
            self.assertFalse(result["ok"])
            self.assertEqual(_loss_keys(result["unrestored"]), [("fin", "normalTexture/#bound"), ("flat", "#material")])
            self.assertEqual(_loss_keys([{"material": r["material"], "property": r["property"]} for r in result["restored"]]), [("fin", "doubleSided")])
            self.assertTrue(parity.read_glb_json(str(cand_path))["materials"][0]["doubleSided"])
            raw = Path(cand_path).read_bytes()
            self.assertEqual(struct.unpack_from("<I", raw, 8)[0], len(raw))


class MaterialParityBlenderRoundtripTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(prefix="t2a_parity_blender_")
        cls.work = Path(cls.tmp.name)
        builder = cls.work / "build_fixture.py"
        builder.write_text(FIXTURE_BUILDER, encoding="utf-8")
        proc = _run_blender(builder, [str(cls.work)])
        if proc.returncode != 0:
            raise RuntimeError(f"Fixture build failed:\n{proc.stdout}\n{proc.stderr}")
        cls.canonical = cls.work / "canonical.glb"
        doc = parity.read_glb_json(str(cls.canonical))
        for mat in doc["materials"]:
            for key, val in CANONICAL_PATCH[mat["name"]].items():
                mat[key] = copy.deepcopy(val)
        doc["extensionsUsed"] = sorted({ext for patch in CANONICAL_PATCH.values() for ext in patch.get("extensions", {})})
        images = {img["name"]: idx for idx, img in enumerate(doc["images"])}
        by_name = {m["name"]: m for m in doc["materials"]}
        shared = {}
        for mat_name, ext, slot, key in EXT_TEXTURE_TABLE:
            if key not in shared:
                doc["textures"].append({"name": f"T_{key}", "sampler": doc["textures"][0]["sampler"], "source": images["M_Coat_BC" if key.startswith("oversize") else "M_Leaf_BC"]})
                shared[key] = len(doc["textures"]) - 1
            by_name[mat_name]["extensions"][ext][slot] = {"index": shared[key]}
        parity.write_glb_json(str(cls.canonical), doc)
        cls.out_dir = cls.work / "out"
        cls.proc = _run_blender(BLENDER_DIR / "convert_engines.py", ["--input", str(cls.canonical), "--out-dir", str(cls.out_dir), "--targets", "roblox,godot"])

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_blender_glb_targets_keep_every_canonical_material_property(self):
        self.assertEqual(self.proc.returncode, 0, msg=f"convert_engines failed:\n{self.proc.stdout[-3000:]}\n{self.proc.stderr[-3000:]}")
        report = json.loads((self.out_dir / "export_report.json").read_text(encoding="utf-8"))
        source = parity.read_glb_json(str(self.canonical))
        self.assertEqual(len(source["materials"]), 4)
        for target, rel in (("roblox", "roblox/asset_roblox.glb"), ("godot", "godot/asset_godot.glb")):
            cand = parity.read_glb_json(str(self.out_dir / rel))
            info = report["targets"][target]["material_parity"]
            omitted = sorted((d["material"], d["property"] + "/#bound") for d in info["downgrades"])
            self.assertEqual(_loss_keys(parity.diff_materials(source, cand)), omitted, msg=target)
            self.assertTrue(info["ok"] and info["unrestored"] == [], msg=f"{target}: {info}")
            restored = {(r["material"], r["property"]) for r in info["restored"]}
            self.assertIn(("M_Glass", "doubleSided"), restored, msg=target)
            self.assertNotIn("name", {prop for _, prop in restored}, msg=f"{target} exported renamed material clones: {info['restored']}")
            by_name = {m["name"]: m for m in cand["materials"]}
            self.assertTrue(by_name["M_Glass"]["doubleSided"] and by_name["M_Leaf"]["doubleSided"], msg=target)
            self.assertEqual(by_name["M_Leaf"].get("alphaMode"), "MASK", msg=target)
            self.assertEqual(by_name["M_Leaf"].get("extras"), {"three2assetViewRim": VIEW_RIM, "three2assetSyntheticAo": True}, msg=target)
            self.assertNotIn("extras", {prop for _, prop in restored}, msg=f"{target} export dropped material extras: {info['restored']}")

    def test_extension_texture_slots_are_rebound_or_named_downgrades(self):
        self.assertEqual(self.proc.returncode, 0, msg=f"convert_engines failed:\n{self.proc.stdout[-3000:]}\n{self.proc.stderr[-3000:]}")
        report = json.loads((self.out_dir / "export_report.json").read_text(encoding="utf-8"))
        src_doc, src_blob = rebind.read_glb(str(self.canonical))
        src_mats = {m["name"]: m for m in src_doc["materials"]}
        oversize = [f"extensions/{ext}/{slot}" for _, ext, slot, key in EXT_TEXTURE_TABLE if key.startswith("oversize")]
        for target, rel, cap in (("roblox", "roblox/asset_roblox.glb", ROBLOX_CAP), ("godot", "godot/asset_godot.glb", None)):
            doc, blob = rebind.read_glb(str(self.out_dir / rel))
            info = report["targets"][target]["material_parity"]
            mats = {m["name"]: m for m in doc["materials"]}
            rebound = {(r["material"], r["property"]) for r in info["rebound_textures"]}
            expected_downgrades = [{"material": "M_Coat", "property": prop, "max_dim": 1536, "downgrade": "extension_texture_omitted", "cap": cap} for prop in oversize] if cap else []
            self.assertEqual(info["downgrades"], expected_downgrades, msg=target)
            self.assertTrue(info["ok"], msg=f"{target}: {info['unrestored']}")
            lost_by_blender = {(mat_name, f"extensions/{ext}/{slot}") for mat_name, ext, slot, _ in EXT_TEXTURE_TABLE if ext == IRIDESCENCE and (mat_name == "M_Glass" or not cap)}
            self.assertTrue(lost_by_blender <= rebound, msg=f"{target}: {sorted(rebound)}")
            for mat_name, ext, slot, _ in EXT_TEXTURE_TABLE:
                with self.subTest(target=target, slot=slot):
                    prop = f"extensions/{ext}/{slot}"
                    bound = mats[mat_name].get("extensions", {}).get(ext, {}).get(slot)
                    if cap and mat_name == "M_Coat" and prop in oversize:
                        self.assertIsNone(bound)
                        continue
                    self.assertIsInstance(bound, dict, msg=f"{prop} lost in {target}")
                    if (mat_name, prop) in rebound:
                        src_image = src_doc["textures"][src_mats[mat_name]["extensions"][ext][slot]["index"]]["source"]
                        got = rebind.image_payload(doc, blob, doc["textures"][bound["index"]]["source"])
                        self.assertEqual(got, rebind.image_payload(src_doc, src_blob, src_image))
            if cap:
                sizes = [rebind.image_size(rebind.image_payload(doc, blob, idx)) for idx in range(len(doc["images"]))]
                self.assertTrue(all(max(size) <= cap for size in sizes), msg=f"Roblox GLB embeds a texture above {cap} px: {sizes}")
                self.assertEqual(sorted(report["targets"][target]["textures"]), sorted(src_mats))


if __name__ == "__main__":
    unittest.main()
