#!/usr/bin/env python3
from __future__ import annotations

import json
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import production_matrix as pm
from scripts import production_matrix_report as pr

TURRET = "product/fixtures/01-kitbash-turret.tsx"
WYRM = "product/fixtures/11-abyssal-elder-wyrm-bust.js"
LIMITS = {
    "flipMeanMax": 0.05, "silhouetteIoUMin": 0.99, "albedoDeltaE00MeanMax": 1.5, "albedoDeltaE00P95Max": 3.0,
    "ssimMin": 0.96, "worldNormalErrorMeanDegMax": 2.0, "worldNormalErrorP95DegMax": 5.0,
}
LODS_REQUIRED = {"lodsRequired": True, "lodTriangleCount": 84112}
CLEAN_VIEW = {
    "flipMean": 0.005, "silhouetteIoU": 1.0, "albedoDeltaE00Mean": 0.6, "albedoDeltaE00P95": 1.2,
    "ssim": 0.995, "worldNormalErrorMeanDeg": 0.9, "worldNormalErrorP95Deg": 2.8,
}


def view(name: str, **overrides: float) -> dict:
    return {"view": name, **CLEAN_VIEW, **overrides}


def report(*views: dict, passed: bool | None = None, **extra: object) -> dict:
    rows = list(views) or [view(camera) for camera in sorted(pr.CAMERAS)]
    ok = all(not pr.failed_views({"thresholds": LIMITS, "views": [v]}) for v in rows) if passed is None else passed
    return {"passed": ok, "thresholds": LIMITS, "views": rows, **extra}


def write_json(path: Path, doc: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(doc), encoding="utf-8")


def write_glb(path: Path, triangles: int = 12, nodes: int = 2) -> None:
    doc = {
        "accessors": [{"count": triangles * 3}, {"count": 99}],
        "meshes": [{"primitives": [{"indices": 0, "attributes": {"POSITION": 1}}]}],
        "nodes": [{"mesh": 0} for _ in range(nodes)] + [{"name": "empty"}],
    }
    body = json.dumps(doc).encode("utf-8")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(struct.pack("<IIIII", 0x46546C67, 2, 20 + len(body), len(body), 0x4E4F534A) + body)


def write_asset(out_root: Path, slug: str, reports: dict | None = None, audits: dict | None = None,
                export: dict | None = LODS_REQUIRED) -> Path:
    asset = out_root / slug
    if export is not None:
        write_json(asset / pr.CONVERT_SUMMARY, export)
    for rel in pr.GLBS.values():
        write_glb(asset / rel)
    (asset / pr.USDZ).parent.mkdir(parents=True, exist_ok=True)
    (asset / pr.USDZ).write_bytes(b"usdz")
    for target in pr.GLBS:
        write_json(pr.parity_report(asset, target), (reports or {}).get(target, report()))
        clean = {"pass": True, "errors": [], "warnings": []}
        write_json(pr.audit_report(out_root, slug, target), (audits or {}).get(target, clean))
    return asset


class FakeTools:
    def __init__(self, verify_reports: dict | None = None, export: dict | None = LODS_REQUIRED, lods: bool = True) -> None:
        self.calls: list[tuple[str, ...]] = []
        self.verify_reports = verify_reports or {}
        self.export, self.lods = export, lods

    def __call__(self, command: tuple[str, ...], log: Path) -> int:
        self.calls.append(command)
        log.write_text("fake", encoding="utf-8")
        out = Path(command[command.index("--out") + 1])
        if "convert" in command:
            for rel in (r for r in pr.GLBS.values() if self.lods or r not in pr.LODS.values()):
                write_glb(out / rel)
            write_json(out / "manifest.json", {})
            write_json(out / pr.CONVERT_SUMMARY, self.export or {})
            write_json(out / "parity-report.json", report())
            (out / "qa-work/ref").mkdir(parents=True)
            for rel in pr.CROSSFORMAT.values():
                (out / rel).parent.mkdir(parents=True, exist_ok=True)
                (out / rel).write_bytes(b"candidate")
        elif "verify-glb" in command:
            target = command[command.index("--target") + 1]
            doc = self.verify_reports.get(target, report())
            write_json(out / "parity-report.json", doc)
            return 0 if doc["passed"] else 1
        else:
            write_json(out, {"pass": True, "errors": [], "warnings": ["soft"]})
        return 0

    def names(self) -> list[str]:
        known = ("convert", "verify-glb", pm.AUDIT_SCRIPT, pm.CROSSFORMAT_SCRIPT)
        return [next(word for word in command if word in known) for command in self.calls]


class TempCase(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.out_root = self.tmp / "out-root"
        self.out_root.mkdir()

    def config(self, **overrides: object) -> pm.Config:
        exe = self.tmp / "three2asset.exe"
        if not exe.exists():
            exe.write_bytes(b"exe")
        base = {"repo_root": REPO_ROOT, "out_root": self.out_root, "exe": str(exe), "blender": "blender", "capture_res": 1024}
        return pm.Config(**{**base, **overrides})

    def run_main(self, *argv: str, tools: FakeTools | None = None) -> tuple[int, list[str], FakeTools]:
        tools = tools or FakeTools()
        lines: list[str] = []
        exe = self.config().exe
        code = pm.main(["--out-root", str(self.out_root), "--exe", exe, *argv], runner=tools, echo=lines.append)
        return code, lines, tools


class ManifestAndSelectionTests(unittest.TestCase):
    def test_tracked_manifest_lists_the_fixtures_with_their_bake_resolution(self) -> None:
        doc = json.loads((REPO_ROOT / pm.MANIFEST).read_text(encoding="utf-8"))
        fixtures = pm.parse_manifest(doc, REPO_ROOT)
        by_id = {f.id: f.res for f in fixtures}
        self.assertGreaterEqual(len(fixtures), 18)
        for number in range(1, 19):
            expected = 2048 if number <= 8 else 8192 if number == 16 else 4096
            self.assertEqual(by_id[f"{number:02d}"], expected, number)
        self.assertEqual(fixtures[10].slug, "11-abyssal-elder-wyrm-bust")
        self.assertEqual(pm.manifest_capture_res(doc), 1024)
        for bad in ({}, {"captureRes": 300}, {"captureRes": "1024"}, {"captureRes": True}, {"captureRes": 4096}):
            with self.assertRaisesRegex(pm.MatrixError, "captureRes"):
                pm.manifest_capture_res(bad)

    def test_invalid_manifests_are_rejected_with_the_offending_entry(self) -> None:
        good = {"path": TURRET, "res": 2048}
        cases = [
            ({}, "non-empty"), ({"fixtures": []}, "non-empty"), ({"fixtures": ["x"]}, "'path'"),
            ({"fixtures": [{"path": TURRET, "res": 3000}]}, "'res'"),
            ({"fixtures": [{"path": TURRET, "res": True}]}, "'res'"),
            ({"fixtures": [{"path": TURRET}]}, "'res'"),
            ({"fixtures": [{"path": "product/fixtures/turret.tsx", "res": 2048}]}, "two-digit"),
            ({"fixtures": [good, {"path": "product/fixtures/01-other.js", "res": 2048}]}, "duplicate"),
            ({"fixtures": [{"path": "product/fixtures/99-not-there.js", "res": 2048}]}, "does not exist"),
        ]
        for doc, message in cases:
            with self.assertRaisesRegex(pm.MatrixError, message):
                pm.parse_manifest(doc, REPO_ROOT)
        self.assertEqual(pm.parse_manifest({"fixtures": [good]})[0], pm.Fixture("01-kitbash-turret", TURRET, 2048))

    def test_only_and_stage_select_by_id_or_slug_in_manifest_order(self) -> None:
        fixtures = [pm.Fixture(f"{n:02d}-x{n}", f"f/{n:02d}-x{n}.js", 2048) for n in (1, 4, 11)]
        self.assertEqual(pm.select_fixtures(fixtures, None), fixtures)
        self.assertEqual([f.id for f in pm.select_fixtures(fixtures, "11, 1")], ["01", "11"])
        self.assertEqual([f.id for f in pm.select_fixtures(fixtures, "04-x4")], ["04"])
        with self.assertRaisesRegex(pm.MatrixError, "unknown fixtures: 07, nope"):
            pm.select_fixtures(fixtures, "7,01,nope")
        self.assertEqual(pm.select_stages(None), list(pm.STAGES))
        self.assertEqual(pm.select_stages("summary, export"), ["export", "summary"])
        with self.assertRaisesRegex(pm.MatrixError, "lint"):
            pm.select_stages("verify,lint")


class PlanTests(TempCase):
    def test_export_verify_and_audit_commands_match_the_production_recipe(self) -> None:
        fixtures = [pm.Fixture("01-kitbash-turret", TURRET, 2048), pm.Fixture("11-abyssal-elder-wyrm-bust", WYRM, 4096)]
        steps = pm.plan_steps(fixtures, ["export", "verify", "audit"], self.config())
        self.assertEqual(len(steps), 2 * (1 + 8 + 9))
        export, heavy = (s for s in steps if s.stage == "export")
        text = " ".join(export.command)
        self.assertIn(f"convert {TURRET} --out {(self.out_root / '01-kitbash-turret').as_posix()} --res 2048 --ssaa 2", text)
        self.assertTrue(text.endswith(f"--capture-res 1024 --strict --lods --targets {pm.CONVERT_TARGETS}"), text)
        self.assertIn(self.out_root / "01-kitbash-turret" / pr.CONVERT_SUMMARY, export.outputs)
        self.assertEqual((export.heavy, heavy.heavy, export.gpu), (False, True, True))
        verify = {s.name: s.command for s in steps if s.stage == "verify" and s.slug.startswith("11")}
        self.assertEqual(sorted(verify), sorted(f"verify-{t}" for t in (*pr.PRESETS, "lod1", "lod2")))
        for name, command in verify.items():
            self.assertEqual(command[-5:], ("--capture-res", "1024", "--target", name.removeprefix("verify-"), "--strict"))
            self.assertIn("qa-work/ref", command[command.index("--ref-dir") + 1])
        self.assertTrue(verify["verify-lod2"][2].endswith("presets/lods/asset_lod2.glb"))
        audits = {s.name: s.command for s in steps if s.stage == "audit" and s.slug.startswith("01")}
        self.assertEqual(sorted(audits), sorted(f"audit-{k}" for k in pr.GLBS))
        for name, command in audits.items():
            overlap = "1.0" if "lod" in name else "0.01"
            self.assertEqual(command[command.index("--max-uv-overlap") + 1], overlap, name)
            self.assertIn("--strict", command)
            self.assertEqual(command[command.index("--profile") + 1], "game")

    def test_ao_resolution_override_wrapper_and_crossformat_hook(self) -> None:
        fixture = [pm.Fixture("01-kitbash-turret", TURRET, 2048)]
        plain = pm.plan_steps(fixture, ["export"], self.config())[0]
        self.assertNotIn("--no-ao", plain.command)
        no_ao = pm.plan_steps(fixture, ["export"], self.config(ao=False, res=4096))[0]
        self.assertEqual(no_ao.command[-1], "--no-ao")
        self.assertEqual(no_ao.command[no_ao.command.index("--res") + 1], "4096")
        finer = pm.plan_steps(fixture, ["export", "verify"], self.config(capture_res=2048))
        self.assertEqual({s.command[s.command.index("--capture-res") + 1] for s in finer}, {"2048"})
        self.assertEqual(len(finer), 9)
        cfg = self.config(gpu_wrapper=("bash", "lock.sh"))
        self.assertEqual(pm.wrapped_command(no_ao, cfg)[:4], ("bash", "lock.sh", "--heavy", "--"))
        self.assertEqual(pm.wrapped_command(plain, cfg)[:3], ("bash", "lock.sh", "--"))
        audit = pm.plan_steps(fixture, ["audit"], cfg)[0]
        self.assertEqual(pm.wrapped_command(audit, cfg), audit.command)
        repo = self.tmp / "repo"
        (repo / "product/workers/blender").mkdir(parents=True)
        self.assertEqual(pm.plan_steps(fixture, ["crossformat"], self.config(repo_root=repo)), [])
        (repo / pm.CROSSFORMAT_SCRIPT).write_text("", encoding="utf-8")
        hook = pm.plan_steps(fixture, ["crossformat"], self.config(repo_root=repo))
        self.assertEqual([s.name for s in hook], [f"crossformat-{kind}" for kind in pr.CROSSFORMAT])
        asset = self.out_root / "01-kitbash-turret"
        expected = pm.crossformat_command(cfg, asset / pr.CANONICAL, asset / pr.USDZ, self.out_root / "_crossformat/01-kitbash-turret__usdz.json")
        self.assertEqual((hook[-1].command, hook[-1].gpu), (expected, True))
        self.assertEqual(expected[expected.index("--candidate") + 1], (asset / pr.USDZ).as_posix())
        self.assertIn(pm.CROSSFORMAT_SCRIPT, expected)


class RunAndStalenessTests(TempCase):
    def test_fresh_outputs_are_skipped_until_an_input_command_or_force_changes(self) -> None:
        code, _, tools = self.run_main("--only", "01", "--stage", "export,verify,audit")
        self.assertEqual(code, 0)
        self.assertEqual(tools.names(), ["convert"] + ["verify-glb"] * 8 + [pm.AUDIT_SCRIPT] * 9)
        logs = self.out_root / "_logs/01-kitbash-turret"
        self.assertEqual(len(list(logs.glob("*.log"))), 18)
        self.assertEqual(json.loads((logs / "verify-lod1.json").read_text())["exitCode"], 0)

        code, lines, again = self.run_main("--only", "01", "--stage", "export,verify,audit")
        self.assertEqual((code, again.calls), (0, []))
        self.assertTrue(all(line.startswith("[fresh") for line in lines), lines)

        glb = self.out_root / "01-kitbash-turret" / pr.PRESETS["web"]
        future = glb.stat().st_mtime + 60
        os.utime(glb, (future, future))
        _, _, touched = self.run_main("--only", "01", "--stage", "verify,audit")
        self.assertEqual(touched.names(), ["verify-glb", pm.AUDIT_SCRIPT])
        self.assertIn("asset_web.glb", " ".join(touched.calls[0]))

        _, _, changed = self.run_main("--only", "01", "--stage", "export", "--no-ao")
        self.assertEqual(changed.names(), ["convert"])
        _, _, forced = self.run_main("--only", "01", "--stage", "audit", "--force")
        self.assertEqual(len(forced.calls), 9)

    def test_missing_inputs_and_failed_steps_make_the_run_fail(self) -> None:
        code, lines, tools = self.run_main("--only", "01", "--stage", "verify")
        self.assertEqual((code, tools.calls), (1, []))
        self.assertTrue(all(line.startswith("[missing-input") for line in lines), lines)
        bad = report(view("persp-135", silhouetteIoU=0.9808))
        code, lines, _ = self.run_main("--only", "01", "--stage", "export,verify", tools=FakeTools({"roblox": bad}))
        self.assertEqual(code, 1)
        self.assertEqual([line for line in lines if "exit=1" in line], [f"[{'ran':<13}] 01-kitbash-turret verify-roblox exit=1"])
        code, _, resumed = self.run_main("--only", "01", "--stage", "export,verify")
        self.assertEqual((code, resumed.calls), (1, []))
        self.assertEqual(self.run_main("--only", "77")[0], 2)
        self.assertEqual(self.run_main("--stage", "bogus")[0], 2)

    def test_reexport_only_deletes_inside_the_out_root(self) -> None:
        keep = self.tmp / "keep.txt"
        keep.write_text("keep", encoding="utf-8")
        stale = self.out_root / "01-kitbash-turret/presets/old/stale.glb"
        write_glb(stale)
        self.run_main("--only", "01", "--stage", "export")
        self.assertFalse(stale.exists())
        self.assertTrue(keep.exists())
        for outside in (keep, self.out_root, self.tmp, self.out_root / ".." / "keep.txt"):
            with self.assertRaisesRegex(pm.MatrixError, "refusing to delete"):
                pm.remove_inside(outside, self.out_root)
        self.assertTrue(keep.exists() and self.out_root.is_dir())
        cfg = self.config()
        escape = pm.Step("export", "x", "export", ("convert",), (Path(cfg.exe),), (keep,), clean=keep)
        with self.assertRaises(pm.MatrixError):
            pm.run_steps([escape], cfg, FakeTools(), force=True, echo=lambda _line: None)
        self.assertEqual(keep.read_text(encoding="utf-8"), "keep")


class SummaryTests(TempCase):
    def test_every_metric_is_counted_per_view_at_its_limit(self) -> None:
        self.assertEqual(pr.failed_views(report()), [])
        edge = report(view("a", flipMean=0.05), view("b", silhouetteIoU=0.99), view("c", ssim=0.96))
        self.assertEqual(pr.failed_views(edge), [{"view": "a", "checks": ["flip-mean"]}])
        fin = [view(f"v{i}", silhouetteIoU=0.978) for i in range(5)] + [view(f"ok{i}") for i in range(7)]
        fin += [view("right", worldNormalErrorMeanDeg=2.89, worldNormalErrorP95Deg=5.4), view("tail", albedoDeltaE00P95=3.97)]
        doc = report(*fin, passed=True)
        self.assertGreaterEqual(sum(v["silhouetteIoU"] for v in fin) / len(fin), 0.99)
        failed = pr.failed_views(doc)
        self.assertEqual(len(failed), 7)
        self.assertEqual(failed[5], {"view": "right", "checks": ["world-normal-error-mean", "world-normal-error-p95"]})
        broken = report(view("nan", ssim=float("nan")), {"view": "gap"}, view("ok"))
        self.assertEqual([v["view"] for v in pr.failed_views(broken)], ["nan", "gap"])
        self.assertEqual(len(pr.failed_views(report(view("a"), thresholds={}))), 1)
        listed = report(view("a"), failedViews=[{"view": "a", "failures": [{"check": "normal-green-channel"}]}])
        self.assertEqual(pr.failed_views(listed), [{"view": "a", "checks": ["normal-green-channel"]}])

    def test_glb_stats_count_triangles_and_draw_calls(self) -> None:
        glb = self.tmp / "a.glb"
        write_glb(glb, triangles=84112, nodes=3)
        self.assertEqual(pr.glb_stats(glb), {"triangles": 84112, "drawCalls": 3})
        glb.write_bytes(b"not a glb")
        self.assertIsNone(pr.glb_stats(glb))
        self.assertIsNone(pr.glb_stats(self.tmp / "missing.glb"))

    def test_clean_matrix_passes_and_writes_one_summary_file(self) -> None:
        write_asset(self.out_root, "01-kitbash-turret")
        code, lines, tools = self.run_main("--only", "01", "--stage", "summary")
        self.assertEqual((code, tools.calls), (0, []))
        summary = json.loads((self.out_root / "production-summary.json").read_text(encoding="utf-8"))
        self.assertTrue(summary["ok"])
        row = summary["fixtures"][0]
        self.assertEqual((row["triangles"], row["drawCalls"], row["problems"]), (12, 2, []))
        self.assertEqual(sorted(row["sizesMb"]), ["canonical", "lod1", "lod2", "usdz", "web"])
        self.assertEqual(sorted(row["parity"]), sorted(pr.GLBS))
        self.assertEqual(row["blender"]["roblox"], {"pass": True, "errors": 0, "warnings": 0})
        self.assertIn("OK: 1 fixtures, 0 problems", lines[-2])

    def test_any_failed_view_report_audit_or_export_fails_the_matrix(self) -> None:
        hidden = report(view("persp-135", silhouetteIoU=0.9808), view("ok"), passed=True)
        reports = {"roblox": hidden, "lod2": report(view("top", worldNormalErrorP95Deg=12.0), gateProfile="lod2")}
        audits = {"web": {"pass": False, "errors": ["uv overlap"], "warnings": ["w1", "w2"]}}
        asset = write_asset(self.out_root, "11-abyssal-elder-wyrm-bust", reports, audits)
        pr.parity_report(asset, "lod1").unlink()
        pr.audit_report(self.out_root, asset.name, "godot").unlink()
        (asset / pr.USDZ).unlink()
        write_json(self.out_root / "_logs" / asset.name / "export.json", {"command": ["convert", "--capture-res", "1024"], "exitCode": 3})
        write_json(self.out_root / "_logs" / asset.name / "verify-ue5.json", {"command": ["verify-glb", "--capture-res", "512"], "exitCode": 0})
        write_json(self.out_root / "_logs" / asset.name / "verify-web.json", {"command": ["verify-glb", "--target", "web"], "exitCode": 0})
        write_json(self.out_root / "_logs" / asset.name / "crossformat-usdz.json", {"command": [], "exitCode": 1})
        write_json(self.out_root / "_logs" / asset.name / "crossformat-ue5-fbx.json", {"command": [], "exitCode": 0})
        target = self.tmp / "elsewhere/summary.json"
        code, lines, _ = self.run_main("--only", "11", "--stage", "summary", "--summary-json", str(target))
        self.assertEqual(code, 1)
        summary = json.loads(target.read_text(encoding="utf-8"))
        row = summary["fixtures"][0]
        self.assertEqual(
            row["problems"],
            [
                "usdz: file missing",
                "roblox: parity gate failed, 1 failed views",
                "lod1: parity report missing",
                "lod2: parity gate failed, 1 failed views",
                "web: Blender audit failed, 1 errors",
                "godot: Blender audit missing",
                "export: exit code 3",
                "crossformat-usdz: exit code 1",
                "verify-web: captured at None, the matrix requires 1024",
                "verify-ue5: captured at 512, the matrix requires 1024",
            ],
        )
        self.assertEqual(summary["totals"]["failedViews"], {"canonical": 0, "presets": 1, "lods": 1})
        self.assertEqual(summary["totals"]["failedViewChecks"], {"silhouette-iou": 1, "world-normal-error-p95": 1})
        self.assertEqual(row["parity"]["roblox"]["failedViews"], [{"view": "persp-135", "checks": ["silhouette-iou"]}])
        self.assertEqual(row["blender"]["web"], {"pass": False, "errors": 1, "warnings": 2})
        self.assertIn("FAIL: 1 fixtures, 10 problems", lines[-2])
        self.assertEqual(summary["captureRes"], 1024)
        self.assertFalse(pr.summarize([], self.out_root)["ok"])

    def test_one_command_runs_every_stage_and_reports_through_the_wrapper(self) -> None:
        code, lines, tools = self.run_main("--only", "1", "--gpu-wrapper", "bash lock.sh", "--res", "1024")
        self.assertEqual(code, 0, lines)
        hook = [pm.CROSSFORMAT_SCRIPT] * 4 if (REPO_ROOT / pm.CROSSFORMAT_SCRIPT).is_file() else []
        self.assertEqual(tools.names(), ["convert"] + ["verify-glb"] * 8 + [pm.AUDIT_SCRIPT] * 9 + hook)
        self.assertEqual(tools.calls[0][:3], ("bash", "lock.sh", "--"))
        self.assertEqual(tools.calls[0][tools.calls[0].index("--res") + 1], "1024")
        self.assertNotIn("lock.sh", tools.calls[9])
        self.assertTrue((self.out_root / "production-summary.json").is_file())


if __name__ == "__main__":
    unittest.main()
