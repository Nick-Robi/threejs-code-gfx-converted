import contextlib
import copy
import importlib
import io
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace as Obj
from unittest.mock import MagicMock, Mock, patch

import numpy as np


WORKERS = Path(__file__).resolve().parents[1] / "product/workers/blender"


def socket(value, node=None, name="Color"):
    links = [Obj(from_node=node, from_socket=Obj(name=name))] if node else []
    return Obj(default_value=value, is_linked=bool(links), links=links)


def material(**inputs):
    return Obj(name="Test", node_tree=Obj(nodes=[Obj(type="BSDF_PRINCIPLED", inputs=inputs)]))


def doc():
    return {
        "materials": [{"name": "Cloth", "normalTexture": {"index": 0}}, {"name": "Trim"}],
        "meshes": [{"name": "Coat", "primitives": [
            {"attributes": {"POSITION": 0}, "material": 0},
            {"attributes": {"POSITION": 1}, "material": 1},
        ]}],
        "textures": [{"source": 0}], "images": [{"uri": "normal.png"}],
    }


class WorkerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.enterClassContext(patch.object(sys, "path", [str(WORKERS), *sys.path]))
        stubs = {"bpy": Mock(), "bmesh": Mock(), "mathutils": Mock(),
                 "mathutils.bvhtree": Mock(), "mathutils.kdtree": Mock()}
        cls.enterClassContext(patch.dict(sys.modules, stubs))
        for key, name in [("audit", "asset_audit"), ("packer", "channel_packer"),
                          ("parity", "gltf_material_parity"), ("convert", "convert_engines"),
                          ("post", "gltf_postprocess"), ("quad", "quad_clay_bake"), ("usdz", "usdz_textures")]:
            setattr(cls, key, importlib.import_module(name))

    def setUp(self):
        self.tmp = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_collectors_preserve_identity_order_and_case(self):
        cross = importlib.import_module("cross_format_materials")
        one, two = Obj(name="Red"), Obj(name="red")
        meshes = [Obj(material_slots=[Obj(material=m) for m in mats]) for mats in ([None, one], [two, Obj(name="Red")])]
        for collect in (cross.scene_materials, self.convert._collect_materials):
            result = collect(meshes)
            self.assertEqual(len(result), 2)
            self.assertIs(result[0], one)
            self.assertIs(result[1], two)
            self.assertEqual(collect([]), [])

    def test_invalid_indices_and_effective_uv_set(self):
        src = doc()
        self.assertEqual(self.parity.diff_materials(src, copy.deepcopy(src)), [])
        for key, value in [("index", 99), ("index", -1), ("index", False), ("source", 9),
                           ("source", -1), ("sampler", -1), ("sampler", 1), ("texCoord", 1)]:
            with self.subTest(key=key, value=value):
                cand = copy.deepcopy(src)
                info = cand["materials"][0]["normalTexture"]
                if key == "texCoord":
                    info["extensions"] = {"KHR_texture_transform": {key: value}}
                elif key == "index":
                    info[key] = value
                else:
                    cand["textures"][0][key] = value
                self.assertTrue(self.parity.diff_materials(src, cand))
        cand = copy.deepcopy(src)
        cand["textures"][0] = {"extensions": {"KHR_texture_basisu": {"source": 0}}}
        self.assertEqual(self.parity.diff_materials(src, cand), [])
        cand["materials"][0]["normalTexture"].update(texCoord=1, extensions={"KHR_texture_transform": {"texCoord": 0}})
        self.assertEqual(self.parity.diff_materials(src, cand), [])

    def test_material_identity_and_primitive_assignments(self):
        src = doc()
        src["accessors"] = [{"min": [i, 0, 0], "max": [i + 1, 1, 1]} for i in (1, 3)]
        cand = copy.deepcopy(src)
        cand["materials"][0]["name"] = "Cloth.001"
        self.parity.restore_material_properties(src, cand)
        prims = cand["meshes"][0]["primitives"]
        prims.reverse()
        cand["accessors"].reverse()
        for i, prim in enumerate(prims):
            prim["attributes"]["POSITION"] = i
        self.assertEqual(self.parity.diff_materials(src, cand), [])
        prims[0]["material"], prims[1]["material"] = 0, 1
        self.assertTrue(self.parity.diff_materials(src, cand))
        for mat in src["materials"]:
            mat.clear()
        self.assertTrue(self.parity.diff_materials(src, copy.deepcopy(src)))
        ambiguous = doc()
        ambiguous["materials"].append({"name": "Cloth"})
        self.assertTrue(self.parity.diff_materials(doc(), ambiguous))

    def test_empty_work_is_not_success(self):
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertNotEqual(self.parity.main(["--production-root", str(self.tmp)]), 0)
            with patch.object(self.parity, "read_glb_json", return_value=doc()), patch.object(
                    self.parity, "_candidate_glbs", return_value=["test.glb"]), patch.object(
                    self.parity.os, "listdir", return_value=["item"]), patch.object(self.parity.os.path, "isfile", return_value=True):
                self.assertEqual(self.parity.main(["--production-root", str(self.tmp)]), 0)
        with patch.object(self.convert, "run", return_value={"ok": True}) as run, patch.object(sys, "argv", [
            "cmd", "--", "--input", "dummy", "--out-dir", str(self.tmp), "--targets", " , "
        ]), self.assertRaises(SystemExit):
            self.convert.main()
        run.assert_not_called()
        with self.assertRaisesRegex(ValueError, "target"):
            self.convert.run("absent", str(self.tmp), [])

    def test_windows_path_collisions_stop_before_packing(self):
        for pack in (self.packer.pack_ue5_textures, self.packer.pack_unity_textures, self.packer.pack_roblox_textures):
            with self.subTest(pack=pack.__name__), patch.object(self.packer, "_save_rel", return_value="x") as save:
                with self.assertRaisesRegex(ValueError, "collision"):
                    pack([Obj(name="paint", node_tree=None), Obj(name="Paint", node_tree=None)], str(self.tmp))
                save.assert_not_called()
        seen = set()
        self.assertEqual([self.packer._unique_name(n, seen) for n in ("Red", "Red", "Blue")], ["Red", "Red_2", "Blue"])

    def test_unlinked_normal_uses_encoded_neutral(self):
        for lazy in (False, True):
            ch = self.packer.extract_material_channels(material(Normal=socket((0, 0, 0))), lazy=lazy)
            image = ch["normal_gl"]() if lazy else ch["normal_gl"]
            np.testing.assert_allclose(image[0, 0], [0.5, 0.5, 1, 1])

    def test_linear_emission_strength(self):
        for strength in (0.5, 1, 2, 8):
            mat = material(**{"Emission Color": socket((0.2, 0.1, 0, 1)), "Emission Strength": socket(strength)})
            em = self.packer.extract_material_channels(mat)["emissive"]
            np.testing.assert_allclose(em[0, 0], [0.2 * strength, 0.1 * strength, 0, 1])
        self.assertIsNone(self.packer.extract_material_channels(material(**{"Emission Strength": socket(0)}))["emissive"])
        values = {}
        with patch.object(self.packer, "_save_rel", side_effect=lambda arr, folder, name, *a, **kw: values.setdefault(name, arr)), patch.object(
                self.packer, "_write_unity_postprocessor"):
            report = self.packer.pack_unity_textures([mat], str(self.tmp))
        peak = report["emissive_intensity"]["Test"]
        np.testing.assert_allclose(values["T_Test_Emissive.png"][0, 0, :3] * peak, [1.6, 0.8, 0])

    def test_channel_and_factors_survive_tracing(self):
        tex = Obj(type="TEX_IMAGE", image=Obj(name="packed", size=(1, 1)))
        source = socket(0, tex)
        sep = Obj(type="SEPARATE_COLOR", inputs=[source])
        green = socket(0, sep, "Green")
        mul = Obj(type="MATH", operation="MULTIPLY", inputs=[green, socket(0.5)])
        scale = Obj(type="MATH", operation="MULTIPLY", inputs=[socket(0, mul), socket(0.5)])
        arr = np.array([[[0.25, 0.5, 0.75, 0.8]]], dtype=np.float32)
        with patch.object(self.packer, "read_image_rgba", return_value=arr):
            get = lambda sock: self.packer._extract_rgba(sock, (1, 1), (0, 0, 0, 1))[0, 0]
            np.testing.assert_allclose(get(source), arr[0, 0])
            np.testing.assert_allclose(get(green), [0.5, 0.5, 0.5, 1])
            np.testing.assert_allclose(get(socket(0, scale)), [0.125, 0.125, 0.125, 1])
            mix = Obj(type="MIX", blend_type="MULTIPLY", inputs={"A": socket(0, scale), "B": socket((1, 0.5, 0, 1))})
            np.testing.assert_allclose(get(socket(0, mix)), [0.125, 0.0625, 0, 1])
            mul.inputs[1] = source
            with self.assertRaises(ValueError):
                get(socket(0, mul))
            with self.assertRaises(ValueError):
                get(socket(0, Obj(type="INVERT", inputs=[source])))

    def test_current_operator_and_nonempty_file_required(self):
        path = self.tmp / "asset_unity.fbx"
        path.write_bytes(b"old")
        def export(status, data=None):
            if data is not None:
                path.write_bytes(data)
            return {status}
        with patch.object(self.convert, "_select_only"), patch.object(self.convert.packer, "pack_unity_textures",
                return_value={"materials": {}, "postprocessor_script": ""}):
            for status, data in [("CANCELLED", None), ("FINISHED", None), ("FINISHED", b"")]:
                with self.subTest(status=status, data=data), patch.object(self.convert.bpy.ops.export_scene, "fbx",
                        side_effect=lambda **kw: export(status, data)), self.assertRaises(RuntimeError):
                    self.convert._export_unity([], [], str(self.tmp))
            with patch.object(self.convert.bpy.ops.export_scene, "fbx", side_effect=lambda **kw: export("FINISHED", b"current")):
                self.assertTrue(self.convert._export_unity([], [], str(self.tmp))["verify_files"])

    def test_godot_does_not_publish_a_stale_optimizer_file(self):
        old = self.tmp / "asset_godot_opt.glb"
        old.write_bytes(b"prior")
        def export(**kwargs):
            Path(kwargs["filepath"]).write_bytes(b"current")
            return {"FINISHED"}
        def optimizer(cmd, **kwargs):
            if write_output:
                Path(cmd[cmd.index("-o") + 1]).write_bytes(b"optimized")
            return Obj(returncode=0, stderr="", stdout="")
        with patch.object(self.convert, "_select_only"), patch.object(self.convert, "restore_gltf_tangent_handedness"), patch.object(
                self.convert, "enforce_material_parity", return_value={"ok": True}), patch.object(
                self.convert.bpy.ops.export_scene, "gltf", side_effect=export), patch.object(self.convert.subprocess, "run", side_effect=optimizer):
            for write_output in (False, True):
                report = self.convert._export_godot([], str(self.tmp), "fake", "source")
                self.assertEqual(report["gltfpack_ok"], write_output)
                self.assertEqual(Path(report["glb"]).read_bytes(), b"optimized" if write_output else b"current")
                self.assertEqual(old.read_bytes(), b"prior")

    def test_partial_roblox_clone_cleanup(self):
        copied = Obj(materials=[], users=0)
        obj = Mock()
        obj.data.copy.return_value = copied
        dup = obj.copy.return_value
        bpy = Mock()
        bpy.context.temp_override.return_value = contextlib.nullcontext()
        bpy.ops.object.transform_apply.side_effect = RuntimeError("transform")
        with patch.object(self.convert, "bpy", bpy), patch.object(self.convert, "clamped_material_scope",
                return_value=contextlib.nullcontext({})), self.assertRaisesRegex(RuntimeError, "transform"):
            self.convert._export_roblox([obj], [], str(self.tmp), False, 1024, "input")
        bpy.data.objects.remove.assert_called_once_with(dup, do_unlink=True)
        bpy.data.meshes.remove.assert_called_once_with(copied)

    def test_quad_source_filters_helper_objects(self):
        mesh = Obj(type="MESH", users_collection=[])
        helper = Obj(type="MESH", users_collection=[Obj(name="glTF_not_exported")])
        source = self.tmp / "input.glb"
        source.touch()
        with patch.object(self.quad.bpy.context.scene, "objects", [mesh, helper]), patch.object(
                self.quad, "_import_asset"), patch.object(self.quad, "_build_joined_high", side_effect=RuntimeError("stop")) as join:
            with self.assertRaisesRegex(RuntimeError, "stop"):
                self.quad.run(str(source), str(self.tmp))
            join.assert_called_once_with([mesh])

    def test_area_is_measured_in_the_triangle_plane(self):
        class Vector(np.ndarray):
            def cross(self, other):
                return Obj(length=float(np.linalg.norm(np.cross(self, other))))

        def obj(name, z):
            polys = MagicMock()
            polys.__len__.return_value = 1
            polys.foreach_get.side_effect = lambda key, dst: dst.fill(1 if key == "area" else 0)
            data = Obj(polygons=polys, vertices=[Obj(co=np.array(p).view(Vector)) for p in ((0, 0, 0), (2, 0, 0), (0, 1, 0))],
                       calc_loop_triangles=Mock(), loop_triangles=[Obj(vertices=(0, 1, 2), material_index=0)])
            matrix = Mock()
            matrix.determinant.return_value = z
            matrix.to_3x3.return_value = np.diag([1, 1, z])
            return Obj(data=data, matrix_world=matrix, material_slots=[Obj(material=Obj(name=name))])
        meshes = [obj("A", 100)] + [obj("B", 1) for _ in range(9)]
        shares = self.usdz.material_area_shares(meshes)
        self.assertAlmostEqual(shares["A"], 0.1)
        self.assertEqual(self.usdz.target_dim("normal", shares["A"], 10, 1024), 512)
        self.assertEqual(self.usdz.target_dim("normal", shares["B"], 10, 1024), 1024)

    def test_uv_checks_all_faces_and_small_outliers(self):
        class Layers(list):
            active = "uv"

        def face(coords):
            loops = []
            for x, y in coords:
                point = Obj(x=x, y=y)
                point.copy = lambda p=point: p
                loops.append({"uv": Obj(uv=point)})
            return Obj(index=0, loops=loops, calc_area=lambda: 1)

        ok = face([(0, 0), (0, 0.003), (0.003, 0)])
        bad = face([(0, 0), (0, 0), (0, 0)])
        outlier = face([(0, 0), (0, 0.003), (1.002, 0)])
        mesh = Obj(loops=Obj(layers=Obj(uv=Layers([1]))), faces=[ok, bad, outlier] + [ok] * 59997)
        metrics = self.audit._uv_audit(mesh)
        self.assertEqual(metrics["uv_zero_area_faces"], 1)
        self.assertGreater(metrics["uv_oob_pct"], 0)
        self.assertTrue(metrics["uv_overlap_estimated"])
        mesh.faces = [face([(0, 0), (0, 1), (float("nan"), 0)])]
        self.assertGreater(self.audit._uv_audit(mesh)["uv_nonfinite_faces"], 0)

    def test_detached_component_and_support_chain(self):
        objects = [Obj(name=str(i)) for i in range(3)]
        vertices = [np.array([i, 0., 0.]) for i in range(3) for _ in range(3)]
        triangles = [(i, i + 1, i + 2) for i in range(0, 9, 3)]
        meta = [(i, i, Obj(length=0.)) for i in range(3)]
        for connected in (True, False):
            graph = [{1}, {0, 2}, {1}] if connected else [set(), {2}, {1}]
            bvh = Mock()
            bvh.find_nearest_range.side_effect = lambda p, tol: [(None, None, j, 0) for j in graph[int(p[0])]]
            bvh.overlap.return_value = []
            bvh.ray_cast.return_value = (None, None, None, None)
            islands = {i: {"size": 3 - i, "verts": tri, "tris": [], "center": vertices[3*i], "ob": str(i)}
                       for i, tri in enumerate(triangles)}
            with patch.object(self.audit.BVHTree, "FromPolygons", return_value=bvh):
                floating = self.audit._bvh_checks(objects, vertices, triangles, meta, islands, .001, .002)[2]
            self.assertEqual({row["object"] for row in floating}, set() if connected else {"1", "2"})

    def test_welded_vertex_count_and_profile_severity(self):
        class Elements(list):
            def ensure_lookup_table(self):
                pass

            def index_update(self):
                pass

        class Point(np.ndarray):
            x = y = z = length = 0.0

        for profile in ("game", "print"):
            bm = Mock()
            bm.verts = Elements([Obj(index=i, co=np.zeros(3).view(Point), link_edges=[]) for i in range(3)])
            bm.faces = Elements()
            bm.edges = []
            bm.copy.return_value.faces = []
            def weld(mesh, **kwargs):
                mesh.verts[:] = mesh.verts[:1]
            bmesh, bpy = Mock(), Mock()
            self.enterContext(patch.object(self.audit, "Vector", lambda xyz: np.array(xyz).view(Point)))
            bmesh.new.return_value = bm
            bmesh.ops.remove_doubles.side_effect = weld
            bpy.context.scene.objects = [Obj(name="Mesh", type="MESH", users_collection=[], material_slots=[],
                                             matrix_world=Obj(determinant=lambda: 1.), scale=(1, 1, 1))]
            with patch.object(self.audit, "bmesh", bmesh), patch.object(self.audit, "bpy", bpy), patch.object(
                    self.audit, "_audit_materials", return_value=[]), patch.object(
                    self.audit, "_uv_audit", return_value={"uv_maps": 0}), patch.object(
                    self.audit, "_bvh_checks", return_value=([], [], [], [])):
                result = self.audit.run(profile=profile)
            self.assertEqual(result["objects"]["Mesh"]["duplicate_verts"], 2)
            messages = result["warnings" if profile == "game" else "errors"]
            self.assertTrue(any("duplicate" in m for m in messages))

    def test_roblox_missing_and_nonfinite_uvs(self):
        def vector(xyz):
            class V:
                def __init__(self):
                    self.x, self.y, self.z = xyz
                def __sub__(self, other):
                    return self
            return V()
        path = self.tmp / "synthetic.glb"
        path.write_bytes(b"synthetic")
        mesh = Obj(loop_triangles=[1], calc_loop_triangles=Mock(), loops=[1, 2, 3], vertices=[Obj(co=np.ones(3))])
        ob = Mock()
        ob.evaluated_get.return_value.to_mesh.return_value = mesh
        ob.matrix_world = MagicMock()
        ob.matrix_world.__matmul__.return_value = vector([1, 1, 1])
        ob.scale = vector([1, 1, 1])
        with patch.object(self.post, "mesh_objects", return_value=[ob]), patch.object(self.post, "Vector", vector), patch.object(
                self.post.bpy.context.scene, "objects", []), patch.object(self.post.bpy.ops.import_scene, "gltf", return_value={"FINISHED"}):
            for x in (0.2, None, float("nan"), 1.1):
                mesh.uv_layers = [] if x is None else [Obj(data=[Obj(uv=Obj(x=x, y=0))] * 3)]
                with self.subTest(x=x):
                    result = self.post.roundtrip_verify("glb", str(path), [1, 1, 1], 1, is_roblox=True)
                    self.assertEqual(result["ok"], x == 0.2)
                    if x is None:
                        self.assertTrue(self.post.roundtrip_verify("glb", str(path), [1, 1, 1], 1)["ok"])


if __name__ == "__main__":
    unittest.main()
