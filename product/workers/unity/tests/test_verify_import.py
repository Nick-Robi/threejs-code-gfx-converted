import importlib.util
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zlib

SPEC = importlib.util.spec_from_file_location("verify_import", Path(__file__).resolve().parents[1] / "verify_import.py")
check = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(check)


def one_pixel():
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))
    header = struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)
    pixels = zlib.compress(bytes((0, 160, 120, 100)))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", pixels) + chunk(b"IEND", b"")


class UnityImportTests(unittest.TestCase):
    def setUp(self):
        check.OUTPUT.mkdir(exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=check.OUTPUT)
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.fbx = self.work / "presets/unity/asset_unity.fbx"
        self.textures = self.fbx.parent / "textures"
        self.textures.mkdir(parents=True)
        self.fbx.write_bytes(b"Kaydara FBX Binary  \0\x1a\0" + bytes(64))
        self.maps = {"Paint": {}}
        for key, suffix in check.SLOTS.items():
            texture = self.textures / f"T_Paint_{suffix}.png"
            texture.write_bytes(one_pixel())
            self.maps["Paint"][key] = "textures\\" + texture.name
        self.item = {
            "ok": True, "file": str(self.fbx), "format": "fbx", "file_bytes": self.fbx.stat().st_size,
            "mesh_count": 1, "tris": 12, "max_dim_rel_error_pct": 0.0,
        }
        self.data = {
            "ok": True, "roundtrip": {"unity": [self.item]},
            "source": {"mesh_count": 1, "tris": 12, "materials": ["Paint"]},
            "targets": {"unity": {"fbx": str(self.fbx), "textures": self.maps}},
        }
        self.export = self.work / "presets/export_report.json"
        self.export.write_text(json.dumps(self.data), encoding="utf-8")
        self.result = {
            "status": "PASS", "kind": "prop", "version": check.VERSION, "isolated": True, "vertices": 24,
            "meshes": 1, "triangles": 12, "materials": ["Paint"], "bindings": 5,
        }
        self.out = self.work / "result"

    def simulate(self, command, **kwargs):
        self.assertEqual(command[0], str(check.UNITY))
        self.assertIn("-batchmode", command)
        self.assertIn("Three2AssetCheck.Run", command)
        self.assertGreater(kwargs["timeout"], 0)
        project = Path(command[command.index("-projectPath") + 1])
        (project / "unity-report.json").write_text(json.dumps(self.result), encoding="utf-8")
        return subprocess.CompletedProcess(command, 0)

    def test_shipped_callback_scopes_settings_and_updates_persistent_import(self):
        code = check.reviewed_source()
        self.assertNotIn("OnAssignMaterialModel", code)
        self.assertIn("OnPreprocessMaterialDescription", code)
        self.assertIn('Path.GetFileName(assetPath) == "asset_unity.fbx"', code)
        self.assertIn("if (!IsBundle) return;", code.split("void OnPreprocessModel()", 1)[1].split("var m =", 1)[0])
        self.assertIn("if (!IsBundle) return;", code.split("void OnPreprocessMaterialDescription", 1)[1].split("string stem", 1)[0])
        self.assertIn('"/asset_unity.fbx"', code.split("void OnPreprocessTexture()", 1)[1].split("var ti =", 1)[0])
        for token in ("_MainTex", "_BaseColorMap", "_BaseMap", "_NORMALMAP", "_METALLICGLOSSMAP", "_METALLICSPECGLOSSMAP"):
            self.assertIn(token, code)

    def test_sidecars_and_unlisted_files_do_not_enter_editor(self):
        for name in (check.SCRIPT + ".cs", "Three2AssetFbxMaterialPostprocessor.cs", "evil.dll", "extra.fbx.meta"):
            (self.fbx.parent / name).write_text("untrusted", encoding="utf-8")
        (self.textures / "unlisted.png").write_bytes(one_pixel())
        (self.textures / "Hidden.cs").write_text("untrusted", encoding="utf-8")
        before = {f: f.read_bytes() for f in self.fbx.parent.rglob("*") if f.is_file()}
        with patch.object(subprocess, "run", side_effect=self.simulate) as run:
            report = check.verify(self.fbx, "prop", self.out)
        run.assert_called_once()
        self.assertEqual(report["status"], "PASS", report)
        self.assertEqual(report["unityExit"], 0)
        self.assertEqual(json.loads((self.out / "report.json").read_text(encoding="utf-8")), report)
        assets = self.out / "project/Assets"
        scripts = sorted(f.name for f in assets.rglob("*.cs"))
        self.assertEqual(scripts, ["Three2AssetCheck.cs", check.SCRIPT + ".cs"])
        shipped = assets / "Editor" / (check.SCRIPT + ".cs")
        self.assertEqual(shipped.read_text(encoding="utf-8"), check.reviewed_source())
        self.assertFalse(list(assets.rglob("*.dll")) + list(assets.rglob("*.meta")) + list(assets.rglob("unlisted.png")))
        self.assertEqual(before, {f: f.read_bytes() for f in before})

    def reject_before_editor(self, path=None):
        with patch.object(subprocess, "run") as run:
            report = check.verify(self.fbx, "prop", path or self.out)
        run.assert_not_called()
        self.assertEqual(report["status"], "FAIL")
        self.assertIsNone(report["unityExit"])
        self.assertTrue(report["error"])

    def test_fail_without_matching_blender_evidence(self):
        self.export.unlink()
        self.reject_before_editor()
        for index, faulty in enumerate([
            {"ok": False}, {"ok": 1}, {"roundtrip": {"unity": []}},
            {"roundtrip": {"unity": [{**self.item, "ok": False}]}},
            {"roundtrip": {"unity": [{**self.item, "file_bytes": 0}]}},
            {"roundtrip": {"unity": [{**self.item, "file": "wrong.fbx"}]}},
            {"roundtrip": {"unity": [{**self.item, "tris": 11}]}},
            {"roundtrip": {"unity": [{**self.item, "max_dim_rel_error_pct": 2}]}},
            {"targets": {"unity": {"fbx": str(self.fbx), "textures": {}}}},
        ]):
            with self.subTest(faulty=faulty):
                self.export.write_text(json.dumps({**self.data, **faulty}), encoding="utf-8")
                self.reject_before_editor(self.work / str(index))

    def test_no_import_for_missing_or_invalid_fbx(self):
        self.fbx.unlink()
        self.reject_before_editor()
        self.fbx.write_bytes(bytes(self.item["file_bytes"]))
        self.reject_before_editor(self.work / "invalid")

    def test_missing_or_corrupt_map(self):
        path = self.textures / "T_Paint_MaskMap.png"
        path.unlink()
        self.reject_before_editor()
        path.write_bytes(one_pixel()[:-3])
        self.reject_before_editor(self.work / "truncated")
        path.write_bytes(one_pixel().replace(b"IDAT", b"IDBT"))
        self.reject_before_editor(self.work / "modified")

    def test_require_generated_map_names_and_slots(self):
        for index, value in enumerate(["../Outside.cs", "textures/T_Other_BaseMap.png", "textures/T_Paint_BaseMap.png.cs"]):
            self.maps["Paint"]["base_map"] = value
            self.export.write_text(json.dumps(self.data), encoding="utf-8")
            self.reject_before_editor(self.work / str(index))
        del self.maps["Paint"]["base_map"]
        self.export.write_text(json.dumps(self.data), encoding="utf-8")
        self.reject_before_editor()

    def test_existing_project_outside_output_and_stale_reports_rejected(self):
        self.out.mkdir()
        (self.out / "ProjectSettings").mkdir()
        existing = self.out / "report.json"
        existing.write_text("preserve", encoding="utf-8")
        for path in (self.out, self.out / "Assets/nested", check.OUTPUT.parent / "invalid-output"):
            self.reject_before_editor(path)
        self.assertFalse((self.out / "Assets").exists())
        self.assertEqual(existing.read_text(encoding="utf-8"), "preserve")

    def test_editor_must_exit_cleanly_and_produce_fresh_report(self):
        def nonzero(command, **kwargs):
            self.simulate(command, **kwargs)
            return subprocess.CompletedProcess(command, 13)
        with patch.object(subprocess, "run", side_effect=nonzero):
            result = check.verify(self.fbx, "prop", self.out)
            self.assertEqual(result["status"], "FAIL")
            self.assertEqual(result["unityExit"], 13)
        with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 0)):
            result = check.verify(self.fbx, "prop", self.work / "absent")
            self.assertEqual(result["status"], "FAIL")
            self.assertIn("no report", result["error"])

    def test_report_must_prove_geometry_bindings_and_unrelated_control(self):
        check.verify_results("prop", self.result, self.item, self.maps)
        for field, fault in (("isolated", False), ("status", "FAIL"), ("meshes", 0), ("vertices", 0),
                             ("triangles", 13), ("bindings", 4), ("materials", ["Other"]), ("kind", "character")):
            with self.subTest(field=field), self.assertRaises(ValueError):
                check.verify_results("prop", {**self.result, field: fault}, self.item, self.maps)

    def test_per_kind_proof_cannot_be_replayed_or_partial(self):
        proofs = {
            "character": {"humanoid": True, "weightedVertices": 24, "bentVertices": 6, "restored": True,
                          "maxBendMetres": 0.19, "maxRestErrorMetres": 0.000001},
            "vehicle": {"wheelsMoved": 4},
            "environment": {"floorHits": 3, "doors": 1},
        }
        for kind, proof in proofs.items():
            complete = {**self.result, "kind": kind, **proof}
            check.verify_results(kind, complete, self.item, self.maps)
            for field in proof:
                fault = 1.0 if field == "maxRestErrorMetres" else 0
                with self.subTest(kind=kind, field=field), self.assertRaises(ValueError):
                    check.verify_results(kind, {**complete, field: fault}, self.item, self.maps)
            with self.assertRaises(ValueError):
                check.verify_results(kind, self.result, self.item, self.maps)


if __name__ == "__main__":
    unittest.main()
