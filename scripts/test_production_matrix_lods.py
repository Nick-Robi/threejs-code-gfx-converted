#!/usr/bin/env python3
from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import production_matrix_report as pr
from scripts import test_production_matrix as base

SLUG = "01-kitbash-turret"
SMALL = {"lodsRequired": False, "lodTriangleCount": 908}
UNSTATED = "lods: convert-summary.json does not state lodsRequired with its lodTriangleCount"
LOD_STEPS = ("verify-lod1", "verify-lod2", "audit-lod1", "audit-lod2")


class LodRequirementTests(base.TempCase):
    def row(self) -> dict:
        summary = json.loads((self.out_root / "production-summary.json").read_text(encoding="utf-8"))
        return summary["fixtures"][0]

    def lod_lines(self, lines: list[str]) -> list[str]:
        return [line for line in lines if any(f"{SLUG} {name} " in line for name in LOD_STEPS)]

    def test_required_lods_that_were_not_exported_fail_the_fixture(self) -> None:
        tools = base.FakeTools(lods=False)
        code, lines, _ = self.run_main("--only", "01", "--stage", "export,verify,audit,summary", tools=tools)
        self.assertEqual(code, 1)
        self.assertEqual(self.lod_lines(lines), [f"[{'missing-input':<13}] {SLUG} {name} exit=None" for name in LOD_STEPS])
        row = self.row()
        self.assertEqual(row["lods"], {"status": "required", "triangles": 84112})
        expected = ["lod1: file missing", "lod2: file missing", "lod1: parity report missing", "lod2: parity report missing"]
        self.assertEqual(row["problems"], expected + ["lod1: Blender audit missing", "lod2: Blender audit missing"])
        self.assertIn("    lods required (84112 triangles at export)", lines[-2].splitlines())
        self.assertEqual(self.run_main("--only", "01", "--stage", "verify", tools=tools)[0], 1)

    def test_lods_the_export_does_not_require_are_reported_with_their_triangle_count(self) -> None:
        tools = base.FakeTools(export=SMALL, lods=False)
        code, lines, _ = self.run_main("--only", "01", "--stage", "export,verify,audit,summary", tools=tools)
        self.assertEqual(code, 0, lines)
        self.assertEqual(self.lod_lines(lines), [f"[{'not-required':<13}] {SLUG} {name} exit=None" for name in LOD_STEPS])
        self.assertEqual(tools.names(), ["convert"] + ["verify-glb"] * 6 + [base.pm.AUDIT_SCRIPT] * 7)
        row = self.row()
        self.assertEqual((row["lods"], row["problems"]), ({"status": "not-required", "triangles": 908}, []))
        self.assertEqual((row["parity"]["lod1"], row["blender"]["lod2"], row["sizesMb"]["lod1"]), (None, None, None))
        self.assertIn("    lods not-required (908 triangles at export)", lines[-2].splitlines())
        totals = json.loads((self.out_root / "production-summary.json").read_text(encoding="utf-8"))["totals"]
        self.assertEqual(totals["lods"], {"required": 0, "not-required": 1, "unknown": 0})
        self.assertEqual(self.run_main("--only", "01", "--stage", "verify,audit", tools=tools)[0], 0)

    def test_an_export_that_does_not_state_the_lod_requirement_fails(self) -> None:
        unstated = [None, {}, {"lodTriangleCount": 908}, {"lodsRequired": False}, {"lodsRequired": "false", "lodTriangleCount": 908},
                    {"lodsRequired": 0, "lodTriangleCount": 908}, {"lodsRequired": False, "lodTriangleCount": True},
                    {"lodsRequired": False, "lodTriangleCount": -1}, {"lodsRequired": False, "lodTriangleCount": "908"}]
        for export in unstated:
            with self.subTest(export=export):
                (self.out_root / SLUG / pr.CONVERT_SUMMARY).unlink(missing_ok=True)
                base.write_asset(self.out_root, SLUG, export=export)
                self.assertEqual(pr.lod_requirement(self.out_root / SLUG)["status"], "unknown")
                code, lines, _ = self.run_main("--only", "01", "--stage", "summary")
                self.assertEqual((code, self.row()["problems"]), (1, [UNSTATED]))
                self.assertIn("    lods unknown", lines[-2])
        tools = base.FakeTools(export={}, lods=False)
        code, lines, _ = self.run_main("--only", "01", "--stage", "export,verify,audit,summary", "--force", tools=tools)
        self.assertEqual(code, 1)
        self.assertEqual(self.lod_lines(lines), [f"[{'missing-input':<13}] {SLUG} {name} exit=None" for name in LOD_STEPS])
        self.assertEqual(self.row()["problems"][:3], [UNSTATED, "lod1: file missing", "lod2: file missing"])
        self.assertEqual(self.run_main("--only", "01", "--stage", "verify", tools=tools)[0], 1)

    def test_a_lod_that_exists_is_gated_even_when_the_export_does_not_require_it(self) -> None:
        bad = base.report(base.view("top", worldNormalErrorP95Deg=12.0), gateProfile="lod2")
        asset = base.write_asset(self.out_root, SLUG, reports={"lod2": bad}, export=SMALL)
        (asset / pr.LODS["lod1"]).unlink()
        code, _, _ = self.run_main("--only", "01", "--stage", "summary")
        row = self.row()
        self.assertEqual((code, row["problems"]), (1, ["lod2: parity gate failed, 1 failed views"]))
        self.assertEqual((row["parity"]["lod1"], row["lods"]["status"]), (None, "not-required"))


if __name__ == "__main__":
    unittest.main()
