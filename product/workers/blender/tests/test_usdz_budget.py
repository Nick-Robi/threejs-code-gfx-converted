import json
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

BLENDER_DIR = Path(__file__).resolve().parents[1]
if str(Path(__file__).resolve().parent) not in sys.path:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_blender_adapters import _read_png, _run_blender

FIXTURE_BUILDER = """
import bpy, json, os, sys, numpy as np
out_dir = sys.argv[sys.argv.index('--') + 1]
sys.path.insert(0, sys.argv[sys.argv.index('--') + 2])
import usdz_textures
def mk_img(name, w, h, rgba, cs):
    im = bpy.data.images.new(name, w, h, alpha=True, is_data=(cs != 'sRGB'))
    im.colorspace_settings.name = cs
    im.pixels.foreach_set(np.ascontiguousarray(rgba, dtype=np.float32).ravel()); im.pack(); return im
def checker(w, h):
    yy, xx = np.mgrid[0:h, 0:w]
    v = (((xx // 2) + (yy // 2)) % 2).astype(np.float32)
    return np.stack([v, v, v, np.ones_like(v)], axis=-1)
def flat(w, h, rgba):
    return np.tile(np.array(rgba, dtype=np.float32), (h, w, 1))
def mk_mat(name, w, h, bc, with_maps):
    mat = bpy.data.materials.new(name); nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED')
    n_bc = nt.nodes.new('ShaderNodeTexImage'); n_bc.image = mk_img(name + '_BaseColor', w, h, bc, 'sRGB')
    nt.links.new(n_bc.outputs['Color'], bsdf.inputs['Base Color'])
    if with_maps:
        n_nm = nt.nodes.new('ShaderNodeTexImage'); n_nm.image = mk_img(name + '_Normal', w, h, flat(w, h, (128 / 255, 128 / 255, 1.0, 1.0)), 'Non-Color')
        nmap = nt.nodes.new('ShaderNodeNormalMap'); nt.links.new(n_nm.outputs['Color'], nmap.inputs['Color'])
        nt.links.new(nmap.outputs['Normal'], bsdf.inputs['Normal'])
        n_orm = nt.nodes.new('ShaderNodeTexImage'); n_orm.image = mk_img(name + '_Orm', w, h, checker(w, h), 'Non-Color')
        sep = nt.nodes.new('ShaderNodeSeparateColor'); nt.links.new(n_orm.outputs['Color'], sep.inputs['Color'])
        nt.links.new(sep.outputs['Green'], bsdf.inputs['Roughness']); nt.links.new(sep.outputs['Blue'], bsdf.inputs['Metallic'])
    return mat
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.5))
big = bpy.context.active_object; big.name = 'BigPart'; big.data.materials.append(mk_mat('M_Big', 1024, 512, checker(1024, 512), True))
bpy.ops.mesh.primitive_cube_add(size=0.5, location=(1.5, 0.0, 0.25))
small = bpy.context.active_object; small.name = 'SmallPart'; small.data.materials.append(mk_mat('M_Small', 64, 64, flat(64, 64, (0.2, 0.6, 0.4, 1.0)), False))
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'canonical.glb'), export_format='GLB')
yy, xx, cc = np.mgrid[0:23, 0:37, 0:4]
pattern = ((xx * 7 + yy * 13 + cc * 29) % 256).astype(np.uint8)
for channels in (1, 3, 4):
    with open(os.path.join(out_dir, f'encoded_{channels}.png'), 'wb') as fh: fh.write(usdz_textures.encode_png(pattern[:, :, :channels]))
cases = [('base_color', 0.5, 10), ('orm', 0.5, 10), ('base_color', 0.05, 10), ('emissive', 0.05, 10), ('normal', 0.01, 10), ('orm', 0.01, 10), ('orm', 0.01, 3), ('extra', 0.5, 2)]
with open(os.path.join(out_dir, 'target_dims.json'), 'w', encoding='utf-8') as fh:
    json.dump([usdz_textures.target_dim(role, share, count, 2048) for role, share, count in cases], fh)
"""
USDZ_PROBE = """
import bpy, json, sys
usdz, out = sys.argv[sys.argv.index('--') + 1], sys.argv[sys.argv.index('--') + 2]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.usd_import(filepath=usdz)
mats = sorted({s.material.name for o in bpy.context.scene.objects if o.type == 'MESH' for s in o.material_slots if s.material})
with open(out, 'w', encoding='utf-8') as fh: json.dump({'materials': mats}, fh)
"""


class UsdzTextureBudgetTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(prefix="t2a_usdz_budget_")
        cls.work = Path(cls.tmp.name)
        builder = cls.work / "build_fixture.py"
        builder.write_text(FIXTURE_BUILDER, encoding="utf-8")
        proc = _run_blender(builder, [str(cls.work), str(BLENDER_DIR)])
        if proc.returncode != 0:
            raise RuntimeError(f"Fixture build failed:\n{proc.stdout[-3000:]}\n{proc.stderr[-3000:]}")
        cls.out_dir = cls.work / "out"
        cls.proc = _run_blender(BLENDER_DIR / "convert_engines.py", ["--input", str(cls.work / "canonical.glb"), "--out-dir", str(cls.out_dir), "--targets", "usdz", "--usdz-max-res", "256"])
        cls.tex_dir = cls.work / "unzipped"
        if cls.proc.returncode == 0:
            with zipfile.ZipFile(cls.out_dir / "usdz/asset.usdz") as zf:
                cls.names = zf.namelist()
                zf.extractall(cls.tex_dir)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_png_encoder_roundtrips_and_role_tiers_match_engine_budget(self):
        for channels in (1, 3, 4):
            w, h, _, px = _read_png(self.work / f"encoded_{channels}.png")
            self.assertEqual((w, h), (37, 23))
            for y, x in ((0, 0), (1, 5), (22, 36), (11, 17)):
                got = px[y * w + x]
                want = [(x * 7 + y * 13 + c * 29) % 256 for c in range(channels)]
                self.assertEqual(list(got[:channels]) if channels > 1 else [got[0]], want, msg=f"channels={channels} at {(x, y)}")
        self.assertEqual(json.loads((self.work / "target_dims.json").read_text(encoding="utf-8")), [2048, 1024, 1024, 512, 1024, 512, 1024, 1024])

    def test_usdz_textures_are_budgeted_with_role_correct_filtering(self):
        self.assertEqual(self.proc.returncode, 0, msg=f"convert_engines failed:\n{self.proc.stdout[-3000:]}\n{self.proc.stderr[-3000:]}")
        report = json.loads((self.out_dir / "export_report.json").read_text(encoding="utf-8"))
        info = report["targets"]["usdz"]
        self.assertTrue(report["ok"] and info["texture_max_res"] == 256 and info["within_byte_budget"])
        records = {t["name"]: t for t in info["textures"]}
        expected = {
            "M_Big_BaseColor": ("base_color", [256, 128], True), "M_Big_Normal": ("normal", [256, 128], True),
            "M_Big_Orm": ("orm", [128, 64], True), "M_Small_BaseColor": ("base_color", [64, 64], False),
        }
        self.assertEqual({k: (v["role"], v["exported"], v["reencoded"]) for k, v in records.items()}, expected)
        self.assertEqual(sorted(n for n in self.names if n.startswith("textures/")), sorted(f"textures/{k}.png" for k in expected))
        self.assertEqual(info["file_bytes"], (self.out_dir / "usdz/asset.usdz").stat().st_size)
        w, h, ctype, px = _read_png(self.tex_dir / "textures/M_Big_BaseColor.png")
        self.assertEqual((w, h, ctype), (256, 128, 2))
        self.assertTrue(all(abs(c - 188) <= 1 for p in px[::97] for c in p[:3]), msg=f"sRGB checker must average in linear light to 188, got {px[0]}")
        w, h, _, px = _read_png(self.tex_dir / "textures/M_Big_Orm.png")
        self.assertEqual((w, h), (128, 64))
        self.assertTrue(all(abs(c - 128) <= 1 for p in px[::53] for c in p[:3]), msg=f"data checker must box-average to 128, got {px[0]}")
        w, h, _, px = _read_png(self.tex_dir / "textures/M_Big_Normal.png")
        self.assertEqual((w, h), (256, 128))
        self.assertTrue(all(abs(p[0] - 128) <= 1 and abs(p[1] - 128) <= 1 and p[2] >= 254 for p in px[::89]), msg=f"flat normal must stay flat, got {px[0]}")
        self.assertEqual(_read_png(self.tex_dir / "textures/M_Small_BaseColor.png")[:2], (64, 64))
        probe, probe_out = self.work / "probe_usdz.py", self.work / "probe.json"
        probe.write_text(USDZ_PROBE, encoding="utf-8")
        proc = _run_blender(probe, [str(self.out_dir / "usdz/asset.usdz"), str(probe_out)])
        self.assertEqual(proc.returncode, 0, msg=proc.stdout[-2000:] + proc.stderr[-2000:])
        self.assertEqual(json.loads(probe_out.read_text(encoding="utf-8"))["materials"], ["M_Big", "M_Small"])

    def test_usdz_texture_cap_steps_down_while_archive_exceeds_byte_ceiling(self):
        out_dir = self.work / "out_tight"
        args = ["--input", str(self.work / "canonical.glb"), "--out-dir", str(out_dir), "--targets", "usdz", "--usdz-max-res", "256", "--usdz-max-bytes", "1"]
        proc = _run_blender(BLENDER_DIR / "convert_engines.py", args)
        self.assertEqual(proc.returncode, 0, msg=f"convert_engines failed:\n{proc.stdout[-3000:]}\n{proc.stderr[-3000:]}")
        info = json.loads((out_dir / "export_report.json").read_text(encoding="utf-8"))["targets"]["usdz"]
        self.assertEqual((info["texture_res_requested"], info["texture_max_res"], info["max_bytes"], info["within_byte_budget"]), (256, 128, 1, False))
        self.assertEqual({t["name"]: t["exported"] for t in info["textures"]}["M_Big_BaseColor"], [128, 64])
        with zipfile.ZipFile(out_dir / "usdz/asset.usdz") as zf:
            self.assertEqual(sorted(n for n in zf.namelist() if n.startswith("textures/")), sorted(n for n in self.names if n.startswith("textures/")))
        self.assertEqual(info["file_bytes"], (out_dir / "usdz/asset.usdz").stat().st_size)


if __name__ == "__main__":
    unittest.main()
