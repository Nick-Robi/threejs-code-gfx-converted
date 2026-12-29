import ast
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile
import zlib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[4]
BLENDER_DIR = Path(__file__).resolve().parents[1]
DEFAULT_BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")


def _find_blender():
    env_bin = os.environ.get("BLENDER_EXE", "").strip()
    if env_bin and Path(env_bin).is_file():
        return env_bin
    if DEFAULT_BLENDER.is_file():
        return str(DEFAULT_BLENDER)
    found = shutil.which("blender")
    if found:
        return found
    raise RuntimeError("Blender 5.2 binary not found")


def _run_blender(script_path, extra_args=()):
    cmd = [_find_blender(), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(script_path), "--", *extra_args]
    return subprocess.run(cmd, capture_output=True, text=True, timeout=180, check=False)


def _paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    return a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)


def _read_png(path):
    raw = Path(path).read_bytes()
    if raw[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"Not a PNG file: {path}")
    pos, w, h, bit_depth, color_type, idat = 8, 0, 0, 0, 0, bytearray()
    while pos < len(raw):
        length, ctype = struct.unpack(">I4s", raw[pos : pos + 8])
        chunk = raw[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            w, h, bit_depth, color_type = struct.unpack(">IIBB", chunk[:10])
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break
    if bit_depth != 8:
        raise ValueError(f"Expected 8-bit PNG, got {bit_depth}-bit in {path}")
    bpp = {0: 1, 2: 3, 4: 2, 6: 4}[color_type]
    stride, data = w * bpp, zlib.decompress(bytes(idat))
    prev, idx, pixels = bytearray(stride), 0, []
    for _ in range(h):
        flt, row = data[idx], bytearray(data[idx + 1 : idx + 1 + stride])
        idx += 1 + stride
        if flt == 1:
            for i in range(bpp, stride): row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif flt == 2:
            for i in range(stride): row[i] = (row[i] + prev[i]) & 0xFF
        elif flt == 3:
            for i in range(stride): row[i] = (row[i] + (((row[i - bpp] if i >= bpp else 0) + prev[i]) >> 1)) & 0xFF
        elif flt == 4:
            for i in range(stride):
                left, up_left = (row[i - bpp], prev[i - bpp]) if i >= bpp else (0, 0)
                row[i] = (row[i] + _paeth(left, prev[i], up_left)) & 0xFF
        for x in range(0, stride, bpp):
            if color_type == 6: pixels.append((row[x], row[x + 1], row[x + 2], row[x + 3]))
            elif color_type == 2: pixels.append((row[x], row[x + 1], row[x + 2], 255))
            elif color_type == 0: pixels.append((row[x], row[x], row[x], 255))
            else: pixels.append((row[x], row[x], row[x], row[x + 1]))
        prev = row
    return w, h, color_type, pixels


FIXTURE_BUILDER = """
import bpy, bmesh, os, sys, numpy as np
out_dir = sys.argv[sys.argv.index('--') + 1]
def mk_img(name, size, rgba_u8, cs):
    im = bpy.data.images.new(name, size, size, alpha=True, is_data=(cs != 'sRGB'))
    im.colorspace_settings.name = cs
    im.pixels.foreach_set(np.tile(np.array([c / 255.0 for c in rgba_u8], dtype=np.float32), (size * size, 1)).ravel())
    im.pack(); return im
def mk_mat(name, size, bc, norm, orm, emissive=None):
    mat = bpy.data.materials.new(name); nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED')
    n_bc = nt.nodes.new('ShaderNodeTexImage'); n_bc.image = mk_img(name + '_BC', size, bc, 'sRGB')
    nt.links.new(n_bc.outputs['Color'], bsdf.inputs['Base Color'])
    n_nm = nt.nodes.new('ShaderNodeTexImage'); n_nm.image = mk_img(name + '_N', size, norm, 'Non-Color')
    nmap = nt.nodes.new('ShaderNodeNormalMap'); nt.links.new(n_nm.outputs['Color'], nmap.inputs['Color'])
    nt.links.new(nmap.outputs['Normal'], bsdf.inputs['Normal'])
    n_orm = nt.nodes.new('ShaderNodeTexImage'); n_orm.image = mk_img(name + '_ORM', size, orm, 'Non-Color')
    sep = nt.nodes.new('ShaderNodeSeparateColor'); nt.links.new(n_orm.outputs['Color'], sep.inputs['Color'])
    nt.links.new(sep.outputs['Green'], bsdf.inputs['Roughness']); nt.links.new(sep.outputs['Blue'], bsdf.inputs['Metallic'])
    ng = bpy.data.node_groups.new('glTF Material Output', 'ShaderNodeTree')
    ng.interface.new_socket('Occlusion', in_out='INPUT', socket_type='NodeSocketFloat')
    grp = nt.nodes.new('ShaderNodeGroup'); grp.node_tree = ng; nt.links.new(sep.outputs['Red'], grp.inputs['Occlusion'])
    if emissive is not None:
        n_em = nt.nodes.new('ShaderNodeTexImage'); n_em.image = mk_img(name + '_EM', size, emissive, 'sRGB')
        nt.links.new(n_em.outputs['Color'], bsdf.inputs['Emission Color']); bsdf.inputs['Emission Strength'].default_value = 1.0
    return mat
def unwrap(ob):
    for o in bpy.context.scene.objects: o.select_set(o == ob)
    bpy.context.view_layer.objects.active = ob; bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.smart_project(angle_limit=1.1519, island_margin=0.03, scale_to_bounds=True)
    bpy.ops.object.mode_set(mode='OBJECT')
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.3))
base = bpy.context.active_object; base.name = 'BasePedestal'; base.scale = (1.6, 1.0, 0.6)
bpy.ops.object.transform_apply(location=False, rotation=True, scale=True); unwrap(base)
base.data.materials.append(mk_mat('M_PaintedMetal', 128, (200, 60, 40, 255), (140, 204, 242, 255), (180, 102, 210, 255), (255, 128, 32, 255)))
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 1.18))
col = bpy.context.active_object; col.name = 'UpperColumn'; col.scale = (0.8, 0.6, 1.24)
bpy.ops.object.transform_apply(location=False, rotation=True, scale=True); unwrap(col)
col.data.materials.append(mk_mat('M_Ceramic', 1536, (50, 140, 220, 255), (110, 64, 240, 255), (230, 190, 25, 255)))
skel = bpy.data.objects.new('T2A_SkeletonRoot', None); bpy.context.collection.objects.link(skel); skel.location = (0.0, 0.0, 0.6)
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'canonical.glb'), export_format='GLB')
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=6, radius=0.5, location=(0.0, 0.0, 0.5))
dense = bpy.context.active_object; dense.name = 'DenseOrb'; unwrap(dense)
dense.data.materials.append(mk_mat('M_Orb', 64, (120, 180, 90, 255), (128, 128, 255, 255), (255, 120, 40, 255)))
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'dense.glb'), export_format='GLB')
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.5))
bad = bpy.context.active_object; bad.name = 'InvertedBox'
bm = bmesh.new(); bm.from_mesh(bad.data); bmesh.ops.reverse_faces(bm, faces=bm.faces[:]); bm.to_mesh(bad.data); bm.free()
bad.data.materials.append(bpy.data.materials.new('M_Bad'))
bpy.ops.mesh.primitive_cube_add(size=0.3, location=(0.0, 0.0, 3.0))
flt = bpy.context.active_object; flt.name = 'FloatingBit'; flt.data.materials.append(bad.data.materials[0])
for lp in flt.data.uv_layers[0].data: lp.uv = (lp.uv.x * 3.0, lp.uv.y * 3.0)
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'defective.glb'), export_format='GLB')
bpy.ops.wm.read_factory_settings(use_empty=True)
emp = bpy.data.objects.new('ParentMirror', None); bpy.context.collection.objects.link(emp); emp.scale = (-1.0, 1.0, 1.0)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.5))
ch = bpy.context.active_object; ch.name = 'MirroredChild'; ch.parent = emp; unwrap(ch); ch.data.materials.append(bpy.data.materials.new('M_Mir'))
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'mirrored_parent.glb'), export_format='GLB')
bpy.ops.wm.read_factory_settings(use_empty=True)
arm_data = bpy.data.armatures.new('RigArm'); arm_obj = bpy.data.objects.new('RigArm', arm_data)
bpy.context.collection.objects.link(arm_obj); bpy.context.view_layer.objects.active = arm_obj
bpy.ops.object.mode_set(mode='EDIT')
b0 = arm_data.edit_bones.new('RootBone'); b0.head = (0.0, 0.0, 0.0); b0.tail = (0.0, 0.0, 0.5)
b1 = arm_data.edit_bones.new('TipBone'); b1.head = (0.0, 0.0, 0.5); b1.tail = (0.0, 0.0, 1.0); b1.parent = b0
bpy.ops.object.mode_set(mode='OBJECT')
bpy.ops.mesh.primitive_cylinder_add(vertices=12, radius=0.18, depth=1.0, location=(0.0, 0.0, 0.5))
limb = bpy.context.active_object; limb.name = 'SkinnedLimb'; unwrap(limb)
limb.data.materials.append(mk_mat('M_Skin', 64, (80, 170, 120, 255), (128, 128, 255, 255), (255, 120, 30, 255)))
vg0, vg1 = limb.vertex_groups.new(name='RootBone'), limb.vertex_groups.new(name='TipBone')
for v in limb.data.vertices:
    w = max(0.0, min(1.0, v.co.z + 0.5))
    vg0.add([v.index], 1.0 - w, 'REPLACE'); vg1.add([v.index], w, 'REPLACE')
limb.parent = arm_obj
mod = limb.modifiers.new(name='Armature', type='ARMATURE'); mod.object = arm_obj
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'skinned.glb'), export_format='GLB', export_skins=True)
"""


class BlenderAdaptersIntegrationTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(prefix="t2a_blender_test_")
        cls.work = Path(cls.tmp.name)
        builder = cls.work / "build_fixtures.py"
        builder.write_text(FIXTURE_BUILDER, encoding="utf-8")
        proc = _run_blender(builder, [str(cls.work)])
        if proc.returncode != 0:
            raise RuntimeError(f"Fixture build failed:\n{proc.stdout}\n{proc.stderr}")
        cls.canonical_glb, cls.dense_glb = cls.work / "canonical.glb", cls.work / "dense.glb"
        cls.defective_glb, cls.mirrored_glb = cls.work / "defective.glb", cls.work / "mirrored_parent.glb"
        cls.skinned_glb = cls.work / "skinned.glb"

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def _assert_rgb(self, px, expected, tol=1):
        self.assertTrue(all(abs(px[i] - expected[i]) <= tol for i in range(3)), msg=f"got {px[:3]} expected {expected}")

    def test_convert_engines_all_targets_and_pixel_parity(self):
        out_dir = self.work / "out_all"
        proc = _run_blender(BLENDER_DIR / "convert_engines.py", ["--input", str(self.canonical_glb), "--out-dir", str(out_dir), "--targets", "ue5,unity,godot,roblox,usdz"])
        self.assertEqual(proc.returncode, 0, msg=f"convert_engines failed:\n{proc.stdout}\n{proc.stderr}")
        report = json.loads((out_dir / "export_report.json").read_text(encoding="utf-8"))
        self.assertTrue(report["ok"] and report["source"]["mesh_count"] == 2)
        for rel in (
            "ue5/asset_ue5.fbx", "ue5/asset_ue5.usd", "ue5/ue5_interchange_import.py",
            "unity/asset_unity.fbx", "unity/Three2AssetFbxMaterialPostprocessor.cs",
            "godot/asset_godot.glb", "roblox/asset_roblox.glb", "usdz/asset.usdz",
        ):
            p = out_dir / rel
            self.assertTrue(p.is_file() and p.stat().st_size > 0, msg=f"Missing/empty output: {rel}")
        with zipfile.ZipFile(out_dir / "usdz/asset.usdz") as zf:
            names = zf.namelist()
            self.assertTrue(any(n.endswith((".usd", ".usdc", ".usda")) for n in names) and any("textures/" in n for n in names))
        for tgt, items in report["roundtrip"].items():
            self.assertTrue(len(items) >= 1)
            for rec in items:
                self.assertTrue(rec["ok"] and rec["tris"] > 0 and rec["max_dim_rel_error_pct"] <= 1.0, msg=f"{tgt}: {rec}")
                if tgt in ("ue5", "unity", "godot"):
                    self.assertGreaterEqual(rec["skeleton_node_count"], 1, msg=f"{tgt} dropped skeleton empties: {rec}")
        ue5_m, unity_m, rblx_m = report["targets"]["ue5"]["textures"], report["targets"]["unity"]["textures"], report["targets"]["roblox"]["textures"]
        self._assert_rgb(_read_png(out_dir / "ue5" / ue5_m["M_PaintedMetal"]["base_color"])[3][0], (200, 60, 40))
        self._assert_rgb(_read_png(out_dir / "unity" / unity_m["M_PaintedMetal"]["base_map"])[3][0], (200, 60, 40))
        self._assert_rgb(_read_png(out_dir / "roblox" / rblx_m["M_PaintedMetal"]["color_map"])[3][0], (200, 60, 40))
        self.assertLessEqual(abs((255 - _read_png(out_dir / "ue5" / ue5_m["M_PaintedMetal"]["normal_dx"])[3][0][1]) - 204), 1)
        self.assertLessEqual(abs((255 - _read_png(out_dir / "ue5" / ue5_m["M_Ceramic"]["normal_dx"])[3][0][1]) - 64), 1)
        self._assert_rgb(_read_png(out_dir / "ue5" / ue5_m["M_PaintedMetal"]["orm"])[3][0], (180, 102, 210))
        px_urp = _read_png(out_dir / "unity" / unity_m["M_PaintedMetal"]["urp_metallic_smoothness"])[3][0]
        self.assertTrue(abs(px_urp[0] - 210) <= 1 and abs(px_urp[3] - (255 - 102)) <= 1)
        px_hdrp = _read_png(out_dir / "unity" / unity_m["M_PaintedMetal"]["hdrp_mask_map"])[3][0]
        self.assertTrue(abs(px_hdrp[0] - 210) <= 1 and abs(px_hdrp[1] - 180) <= 1 and abs(px_hdrp[3] - (255 - 102)) <= 1)
        self.assertLessEqual(abs(_read_png(out_dir / "unity" / unity_m["M_PaintedMetal"]["normal_gl"])[3][0][1] - 204), 1)
        for mat_key, m_entry in rblx_m.items():
            for slot in ("color_map", "normal_map", "roughness_map", "metalness_map"):
                w, h, _, _ = _read_png(out_dir / "roblox" / m_entry[slot])
                self.assertLessEqual(max(w, h), 1024, msg=f"Roblox {mat_key}.{slot} exceeds 1024")
        self.assertEqual(_read_png(out_dir / "roblox" / rblx_m["M_Ceramic"]["color_map"])[:2], (1024, 1024))
        self.assertLessEqual(abs(_read_png(out_dir / "roblox" / rblx_m["M_PaintedMetal"]["normal_map"])[3][0][1] - 204), 1)
        self.assertLessEqual(abs(_read_png(out_dir / "roblox" / rblx_m["M_PaintedMetal"]["roughness_map"])[3][0][0] - 102), 1)
        self.assertLessEqual(abs(_read_png(out_dir / "roblox" / rblx_m["M_PaintedMetal"]["metalness_map"])[3][0][0] - 210), 1)
        self.assertIn("emissive_mask", rblx_m["M_PaintedMetal"])
        ue5_py = (out_dir / "ue5/ue5_interchange_import.py").read_text(encoding="utf-8")
        ast.parse(ue5_py)
        self.assertTrue("TC_MASKS" in ue5_py and "flip_green_channel" in ue5_py)
        cs = (out_dir / "unity/Three2AssetFbxMaterialPostprocessor.cs").read_text(encoding="utf-8")
        self.assertTrue(all(tok in cs for tok in ("Regex.Replace", "_NORMALMAP", "_METALLICSPECGLOSSMAP", "_MASKMAP", "_EMISSION", "_Smoothness")))

    def test_roblox_studs_and_decimation_fallback(self):
        out_dir = self.work / "out_rblx_dense"
        proc = _run_blender(BLENDER_DIR / "convert_engines.py", ["--input", str(self.dense_glb), "--out-dir", str(out_dir), "--targets", "roblox", "--roblox-studs"])
        self.assertEqual(proc.returncode, 0, msg=f"Roblox decimate failed:\n{proc.stdout}\n{proc.stderr}")
        report = json.loads((out_dir / "export_report.json").read_text(encoding="utf-8"))
        self.assertTrue(report["ok"] and report["targets"]["roblox"]["meshes"][0]["decimated"])
        rt = report["roundtrip"]["roblox"][0]
        self.assertTrue(rt["ok"] and rt["max_mesh_tris"] <= 20000 and rt["max_dim_rel_error_pct"] <= 1.0)

    def test_asset_audit_and_grading_rubric_bridge(self):
        clean_json, bad_json, mir_json = self.work / "audit_clean.json", self.work / "audit_bad.json", self.work / "audit_mir.json"
        proc_ok = _run_blender(BLENDER_DIR / "asset_audit.py", ["--input", str(self.canonical_glb), "--out", str(clean_json), "--profile", "prop", "--strict"])
        self.assertEqual(proc_ok.returncode, 0, msg=proc_ok.stdout + proc_ok.stderr)
        clean = json.loads(clean_json.read_text(encoding="utf-8"))
        self.assertTrue(clean["ok"] and clean["pass"] and clean["hard_cap_defects"] == [] and clean["max_market_score_cap"] == 10.0)
        rubric_ok = subprocess.run([sys.executable, str(REPO_ROOT / "scripts/grading_rubric.py"), "audit-qa-json", str(clean_json), "--domain", "realistic_3d_humanoid"], capture_output=True, text=True, check=False)
        self.assertEqual(rubric_ok.returncode, 0, msg=rubric_ok.stdout + rubric_ok.stderr)
        self.assertEqual(json.loads(rubric_ok.stdout)["verdict"], "PASS")
        proc_bad = _run_blender(BLENDER_DIR / "asset_audit.py", ["--input", str(self.defective_glb), "--out", str(bad_json), "--profile", "prop"])
        self.assertEqual(proc_bad.returncode, 0, msg=proc_bad.stdout + proc_bad.stderr)
        bad = json.loads(bad_json.read_text(encoding="utf-8"))
        self.assertFalse(bad["pass"])
        for flag in ("inverted_or_broken_normals", "floating_or_detached_parts", "uv_stretch_or_overlap"):
            self.assertIn(flag, bad["hard_cap_defects"])
        rubric_bad = subprocess.run([sys.executable, str(REPO_ROOT / "scripts/grading_rubric.py"), "audit-qa-json", str(bad_json), "--domain", "realistic_3d_humanoid"], capture_output=True, text=True, check=False)
        self.assertEqual(rubric_bad.returncode, 1)
        rb_data = json.loads(rubric_bad.stdout)
        self.assertTrue(rb_data["verdict"] == "FAIL" and rb_data["action"] == "DISCARD" and rb_data["max_allowed_score"] == 2.9)
        proc_mir = _run_blender(BLENDER_DIR / "asset_audit.py", ["--input", str(self.mirrored_glb), "--out", str(mir_json), "--profile", "prop"])
        self.assertEqual(proc_mir.returncode, 0, msg=proc_mir.stdout + proc_mir.stderr)
        mir = json.loads(mir_json.read_text(encoding="utf-8"))
        self.assertTrue((not mir["pass"]) and "inverted_or_broken_normals" in mir["hard_cap_defects"] and mir["max_market_score_cap"] == 2.9)

    def test_quad_clay_bake_pipeline(self):
        quad_dir = self.work / "quad_out"
        proc = _run_blender(BLENDER_DIR / "quad_clay_bake.py", ["--input", str(self.canonical_glb), "--out-dir", str(quad_dir), "--target-faces", "300", "--res", "256", "--samples", "8", "--margin-px", "8", "--device", "AUTO"])
        self.assertEqual(proc.returncode, 0, msg=f"quad_clay_bake failed:\n{proc.stdout}\n{proc.stderr}")
        rep = json.loads((quad_dir / "quad_clay_report.json").read_text(encoding="utf-8"))
        self.assertTrue(rep["ok"] and rep["quad_faces"] > 0 and rep["quad_ratio"] >= 0.7)
        self.assertTrue(Path(rep["output_glb"]).is_file() and Path(rep["output_glb"]).stat().st_size > 0)
        for key in ("normal", "diffuse", "roughness", "ao", "orm"):
            w, h, _, px = _read_png(rep["maps"][key])
            self.assertEqual((w, h), (256, 256))
            if key == "normal": self.assertGreater(sum(p[2] for p in px) / len(px), 180.0)
            if key == "diffuse": self.assertTrue(any(p[0] > 30 or p[1] > 30 or p[2] > 30 for p in px))

    def test_skinned_glb_ignores_gltf_helper_icosphere(self):
        audit_json = self.work / "audit_skinned.json"
        proc_a = _run_blender(BLENDER_DIR / "asset_audit.py", ["--input", str(self.skinned_glb), "--out", str(audit_json), "--profile", "game", "--strict"])
        self.assertEqual(proc_a.returncode, 0, msg=proc_a.stdout + proc_a.stderr)
        audit = json.loads(audit_json.read_text(encoding="utf-8"))
        self.assertTrue(audit["ok"] and audit["pass"] and audit["hard_cap_defects"] == [] and audit["summary"]["mesh_count"] == 1)
        out_dir = self.work / "out_skinned"
        proc_e = _run_blender(BLENDER_DIR / "convert_engines.py", ["--input", str(self.skinned_glb), "--out-dir", str(out_dir), "--targets", "ue5,unity,godot"])
        self.assertEqual(proc_e.returncode, 0, msg=proc_e.stdout + proc_e.stderr)
        report = json.loads((out_dir / "export_report.json").read_text(encoding="utf-8"))
        self.assertTrue(report["ok"] and report["source"]["mesh_count"] == 1)
        for tgt, items in report["roundtrip"].items():
            for rec in items:
                self.assertTrue(rec["ok"] and rec["max_dim_rel_error_pct"] <= 1.0 and rec["skeleton_node_count"] >= 1, msg=f"{tgt}: {rec}")

        quad_dir = self.work / "quad_skinned"
        proc_q = _run_blender(BLENDER_DIR / "quad_clay_bake.py", [
            "--input", str(self.skinned_glb), "--out-dir", str(quad_dir),
            "--target-faces", "128", "--res", "64", "--samples", "1", "--device", "CPU",
        ])
        self.assertEqual(proc_q.returncode, 0, msg=proc_q.stdout + proc_q.stderr)
        quad = json.loads((quad_dir / "quad_clay_report.json").read_text(encoding="utf-8"))
        self.assertTrue(quad["ok"])
        self.assertEqual(quad["high_tris"], report["source"]["tris"])

    def test_uv_audit_ignores_shared_quad_edge_on_grid_line(self):
        probe_script = self.work / "probe_uv_grid.py"
        probe_script.write_text(
            """
import bpy, json, os, sys
sys.path.insert(0, sys.argv[sys.argv.index('--') + 1])
out_dir = sys.argv[sys.argv.index('--') + 2]
import asset_audit
bpy.ops.wm.read_factory_settings(use_empty=True)
me = bpy.data.meshes.new('GridQuad')
me.from_pydata([(0,0,0), (1,0,0), (1,1,0), (0,1,0)], [], [(0,1,2), (0,2,3)])
ob = bpy.data.objects.new('GridQuad', me)
bpy.context.collection.objects.link(ob)
ob.data.materials.append(bpy.data.materials.new('M_Grid'))
uv = me.uv_layers.new(name='UVMap')
# WHY(invariant): Diagonal lies directly on u=v=(k+0.5)/128 grid-cell centers to test strict interior containment.
coords = [(0.5/128.0, 0.5/128.0), (127.5/128.0, 0.5/128.0), (127.5/128.0, 127.5/128.0),
          (0.5/128.0, 0.5/128.0), (127.5/128.0, 127.5/128.0), (0.5/128.0, 127.5/128.0)]
for i, c in enumerate(coords): uv.data[i].uv = c
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'grid_quad.glb'), export_format='GLB')
res_clean = asset_audit.run(input_path=os.path.join(out_dir, 'grid_quad.glb'), profile='game')
bpy.ops.wm.read_factory_settings(use_empty=True)
me2 = bpy.data.meshes.new('OverlapQuad')
me2.from_pydata([(0,0,0), (1,0,0), (1,1,0), (0,1,0)], [], [(0,1,2), (0,2,3)])
ob2 = bpy.data.objects.new('OverlapQuad', me2)
bpy.context.collection.objects.link(ob2)
ob2.data.materials.append(bpy.data.materials.new('M_Ov'))
uv2 = me2.uv_layers.new(name='UVMap')
for i, c in enumerate([(0.1,0.1), (0.9,0.1), (0.9,0.9), (0.1,0.1), (0.9,0.1), (0.9,0.9)]): uv2.data[i].uv = c
bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, 'overlap_quad.glb'), export_format='GLB')
res_ov = asset_audit.run(input_path=os.path.join(out_dir, 'overlap_quad.glb'), profile='game')
with open(os.path.join(out_dir, 'uv_probe.json'), 'w', encoding='utf-8') as f:
    json.dump({'clean': res_clean['objects']['GridQuad']['uv_overlap_pct'], 'overlap': res_ov['objects']['OverlapQuad']['uv_overlap_pct']}, f)
""",
            encoding="utf-8",
        )
        proc = _run_blender(probe_script, [str(BLENDER_DIR), str(self.work)])
        self.assertEqual(proc.returncode, 0, msg=proc.stdout + proc.stderr)
        data = json.loads((self.work / "uv_probe.json").read_text(encoding="utf-8"))
        self.assertEqual(data["clean"], 0.0, msg=f"shared quad diagonal falsely flagged UV overlap: {data}")
        self.assertGreater(data["overlap"], 40.0, msg=f"real overlapping UVs missed: {data}")


if __name__ == "__main__":
    unittest.main()
