import json
import struct
import sys
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from scripts import colab_nedo_and_turnaround_sweep as sweep
from scripts import production_matrix as pm
from scripts import production_matrix_report as pr
from scripts import test_production_matrix as base
from scripts import test_colab_nedo_sweep as colab


class MatrixIntegrityTests(base.TempCase):
    def setUp(self):
        super().setUp()
        self.fx = pm.Fixture("01-synthetic", "01-synthetic.js", 2048)
        self.views = [base.view("ortho-" + s) for s in ("front", "back", "left", "right", "top", "bottom")]
        self.views += [base.view(f"persp-{a:03d}") for a in range(0, 360, 45)]
        self.report = base.report(*self.views, viewCount=14)
        self.asset = base.write_asset(self.out_root, self.fx.slug, dict.fromkeys(pr.GLBS, self.report))
        self.assertTrue(self.summary()["ok"])

    def summary(self):
        return pr.summarize([self.fx], self.out_root, 1024)

    def test_all_presets_required_despite_prior_reports(self):
        for target, path in pr.PRESETS.items():
            with self.subTest(target=target):
                file = self.asset / path
                file.unlink()
                self.assertIn(f"{target}: file missing", self.summary()["fixtures"][0]["problems"])
                base.write_glb(file)

    def test_failed_verify_and_audit_stamps_override_reports(self):
        for name in ("verify-web", "audit-ue5", "audit-canonical"):
            with self.subTest(name=name):
                stamp = self.out_root / "_logs" / self.fx.slug / (name + ".json")
                base.write_json(stamp, {"exitCode": 9, "command": ["tool", "--capture-res", "1024"]})
                self.assertIn(f"{name}: exit code 9", self.summary()["fixtures"][0]["problems"])
                stamp.unlink()

    def test_scheduled_missing_executable_survives_summary(self):
        path = self.tmp / self.fx.path
        path.touch()
        manifest = self.tmp / "manifest.json"
        base.write_json(manifest, {"captureRes": 1024, "fixtures": [{"path": str(path), "res": 2048}]})
        runner = Mock(side_effect=AssertionError("unexpected tool launch"))
        code = pm.main(["--manifest", str(manifest), "--exe", str(self.tmp / "missing"),
                        "--out-root", str(self.out_root), "--stage", "verify,summary"], runner, lambda line: None)
        self.assertEqual(code, 1)
        result = pr.read_json(self.out_root / "production-summary.json")
        self.assertFalse(result["ok"])
        self.assertIn("verify-web: missing-input", result["fixtures"][0]["problems"])

    def test_incomplete_and_malformed_camera_evidence(self):
        web = pr.parity_report(self.asset, "web")
        missing = {k: v for k, v in self.report.items() if k != "views"}
        for change in [missing, *[dict(self.report, views=rows) for rows in (
            [], self.views[:13], [base.view("ortho-front"), base.view("persp-000")],
            [self.views[0]] * 14, self.views[:-1] + [None], self.views[:-1] + [base.view("other")],
        )], dict(self.report, viewCount=13), dict(self.report, viewCount=14.0),
                dict(self.report, failedViews=[None]), dict(self.report, thresholds=[])]:
            with self.subTest(keys=list(change)):
                base.write_json(web, change)
                result = self.summary()
                self.assertFalse(result["ok"])
                self.assertTrue(any(p.startswith("web:") for p in result["fixtures"][0]["problems"]))
        base.write_json(web, base.report(*reversed(self.views)))
        self.assertTrue(self.summary()["ok"])


class GarmentIntegrityTests(unittest.TestCase):
    def garment(self, indices=(0, 1, 2), **fields):
        binary = struct.pack("<12f3Hxx", 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 10, 0, *indices)
        doc = {
            "nodes": [{"name": "skirt", "mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
            "buffers": [{"byteLength": len(binary)}],
            "bufferViews": [{"buffer": 0, "byteLength": 48}, {"buffer": 0, "byteOffset": 48, "byteLength": 6}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", **fields},
                          {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}],
        }
        body = json.dumps(doc).encode()
        body += b" " * (-len(body) % 4)
        header = struct.pack("<4sIIII", b"glTF", 2, 28 + len(body) + len(binary), len(body), 0x4E4F534A)
        path = Mock()
        path.read_bytes.return_value = header + body + struct.pack("<II", len(binary), 0x004E4942) + binary
        return sweep.extract_garment_from_glb(path)

    def test_only_referenced_particles_define_pin_band(self):
        verts, pins, edges, _, count, _ = self.garment(indices=(2, 1, 0))
        self.assertEqual((len(verts), pins, edges, count), (3, [2], [(0, 1), (0, 2), (1, 2)], 1))
        for opts in ({"sparse": {"count": 1}}, {"componentType": 5123, "normalized": True},
                     {"indices": (0, 1, 4)}, {"count": 5}, {"type": "SCALAR"}):
            with self.subTest(opts=opts), self.assertRaises(ValueError):
                self.garment(**opts)

    def test_absent_optional_flagship_is_a_skip(self):
        case = colab.ColabNedoSweepTests("test_pass_flagship_glbs_when_present")
        with patch.object(Path, "exists", return_value=False), self.assertRaises(unittest.SkipTest):
            case.test_pass_flagship_glbs_when_present()


if __name__ == "__main__":
    unittest.main()
