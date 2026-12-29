import json
import sys
import tempfile
import unittest
from pathlib import Path

BLENDER_DIR = Path(__file__).resolve().parents[1]
for extra in (str(BLENDER_DIR), str(Path(__file__).resolve().parent)):
    if extra not in sys.path:
        sys.path.insert(0, extra)
import gltf_material_parity as parity
from test_blender_adapters import _run_blender

GLASS_EXTENSIONS = {
    "KHR_materials_transmission": {"transmissionFactor": 0.6},
    "KHR_materials_volume": {"thicknessFactor": 0.2, "attenuationDistance": 0.5, "attenuationColor": [0.2, 0.8, 0.4]},
}

FIXTURE_BUILDER = """
import bpy, math, os, sys, numpy as np
out_dir = sys.argv[sys.argv.index('--') + 1]
def mk_img(name, rgba, cs):
    h, w = rgba.shape[:2]
    im = bpy.data.images.new(name, w, h, alpha=True, is_data=(cs != 'sRGB'))
    im.colorspace_settings.name = cs
    im.pixels.foreach_set(np.ascontiguousarray(rgba, dtype=np.float32).ravel()); im.pack(); return im
def albedo(n):
    yy, xx = np.mgrid[0:n, 0:n]
    band = ((xx // 16) + (yy // 16)) % 3
    rgb = np.stack([(band == 0) * 0.9 + 0.05, (band == 1) * 0.9 + 0.05, (band == 2) * 0.9 + 0.05], axis=-1)
    return np.concatenate([rgb, np.ones((n, n, 1))], axis=-1)
def bumps(n, flip_green):
    yy, xx = np.mgrid[0:n, 0:n]
    nx = 0.55 * np.sin(xx * math.pi / 16.0); ny = 0.55 * np.sin(yy * math.pi / 16.0)
    nz = np.sqrt(np.clip(1.0 - nx * nx - ny * ny, 0.0, 1.0))
    green = (-ny if flip_green else ny) * 0.5 + 0.5
    return np.stack([nx * 0.5 + 0.5, green, nz * 0.5 + 0.5, np.ones((n, n))], axis=-1)
def build(variant):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.5))
    body = bpy.context.active_object; body.name = 'Body'
    mat = bpy.data.materials.new('M_Body'); nt = mat.node_tree
    mat.use_backface_culling = True
    bsdf = next(n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED')
    bsdf.inputs['Roughness'].default_value = 0.6
    if variant != 'textures_unbound':
        tex = nt.nodes.new('ShaderNodeTexImage'); tex.image = mk_img('M_Body_BaseColor', albedo(128), 'sRGB')
        nt.links.new(tex.outputs['Color'], bsdf.inputs['Base Color'])
    ntex = nt.nodes.new('ShaderNodeTexImage'); ntex.image = mk_img('M_Body_Normal', bumps(128, variant == 'normal_map_flipped'), 'Non-Color')
    nmap = nt.nodes.new('ShaderNodeNormalMap'); nt.links.new(ntex.outputs['Color'], nmap.inputs['Color'])
    nt.links.new(nmap.outputs['Normal'], bsdf.inputs['Normal'])
    body.data.materials.append(mat)
    if variant == 'mesh_normals_flipped':
        bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.flip_normals(); bpy.ops.object.mode_set(mode='OBJECT')
    bpy.ops.mesh.primitive_plane_add(size=0.9, location=(1.1, 0.0, 0.5), rotation=(math.pi / 2.0, 0.0, 0.0))
    sail = bpy.context.active_object; sail.name = 'Sail'
    smat = bpy.data.materials.new('M_Sail'); smat.use_backface_culling = (variant == 'single_sided')
    next(n for n in smat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED').inputs['Base Color'].default_value = (0.9, 0.45, 0.05, 1.0)
    sail.data.materials.append(smat)
    if variant != 'mesh_removed':
        bpy.ops.mesh.primitive_uv_sphere_add(radius=0.3, location=(0.0, 0.0, 1.3))
        knob = bpy.context.active_object; knob.name = 'Knob'
        kmat = bpy.data.materials.new('M_Knob'); kmat.use_backface_culling = True
        next(n for n in kmat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED').inputs['Base Color'].default_value = (0.05, 0.2, 0.8, 1.0)
        knob.data.materials.append(kmat)
    if variant == 'usd':
        bpy.ops.wm.usd_export(filepath=os.path.join(out_dir, 'usd', 'canonical.usdc'), export_textures_mode='NEW')
    else:
        bpy.ops.export_scene.gltf(filepath=os.path.join(out_dir, variant + '.glb'), export_format='GLB')
for variant in ('canonical', 'usd', 'textures_unbound', 'normal_map_flipped', 'mesh_normals_flipped', 'mesh_removed', 'single_sided'):
    build(variant)
"""


class CrossFormatAuditTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(prefix="t2a_cross_format_")
        cls.work = Path(cls.tmp.name)
        builder = cls.work / "build_fixture.py"
        builder.write_text(FIXTURE_BUILDER, encoding="utf-8")
        proc = _run_blender(builder, [str(cls.work)])
        if proc.returncode != 0:
            raise RuntimeError(f"Fixture build failed:\n{proc.stdout[-3000:]}\n{proc.stderr[-3000:]}")
        doc = parity.read_glb_json(str(cls.work / "canonical.glb"))
        next(m for m in doc["materials"] if m["name"] == "M_Sail")["extensions"] = GLASS_EXTENSIONS
        doc["extensionsUsed"] = sorted(set(doc.get("extensionsUsed", [])) | set(GLASS_EXTENSIONS))
        parity.write_glb_json(str(cls.work / "canonical.glb"), doc)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def _audit(self, candidate):
        out = self.work / "reports" / (Path(candidate).stem + ".json")
        args = ["--canonical", str(self.work / "canonical.glb"), "--candidate", str(self.work / candidate), "--out", str(out)]
        proc = _run_blender(BLENDER_DIR / "cross_format_audit.py", args)
        self.assertTrue(out.is_file(), msg=f"no report for {candidate}:\n{proc.stdout[-3000:]}\n{proc.stderr[-3000:]}")
        return proc.returncode, json.loads(out.read_text(encoding="utf-8"))

    def test_identical_and_cross_format_candidates_pass(self):
        code, report = self._audit("canonical.glb")
        agg = report["aggregate"]
        self.assertEqual((code, report["passed"], report["failed_reasons"]), (0, True, []))
        self.assertEqual(len(report["views"]), 4)
        self.assertGreaterEqual(agg["min_silhouette_iou"], 0.9999)
        self.assertLessEqual(agg["max_mean_delta_e"], 0.05)
        self.assertLessEqual(agg["max_mean_normal_deg"], 0.1)
        code, report = self._audit("usd/canonical.usdc")
        self.assertEqual((code, report["failed_reasons"]), (0, []), msg=json.dumps(report["aggregate"]))
        self.assertEqual(report["candidate_scene"]["format"], "usd")

    def test_broken_candidates_fail_on_the_matching_metric(self):
        expected = {
            "textures_unbound": "dE", "normal_map_flipped": "shading-normal error", "mesh_normals_flipped": "shading-normal error",
            "mesh_removed": "silhouette IoU", "single_sided": "silhouette IoU",
        }
        for variant, marker in expected.items():
            with self.subTest(variant=variant):
                code, report = self._audit(variant + ".glb")
                self.assertEqual((code, report["passed"]), (1, False), msg=json.dumps(report["aggregate"]))
                self.assertTrue(any(marker in reason for reason in report["failed_reasons"]), msg=f"{variant}: {report['failed_reasons']}")


if __name__ == "__main__":
    unittest.main()
