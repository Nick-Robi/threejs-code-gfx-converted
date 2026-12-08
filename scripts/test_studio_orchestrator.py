#!/usr/bin/env python3
from __future__ import annotations

import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import studio_orchestrator as so


def _base_handoff(**overrides: object) -> dict:
    payload: dict = {
        "handoff_id": "ho-sandbox-001",
        "from_role": "sandbox_runtime_engineer",
        "to_role": "qa_lead",
        "commit_sha": "abcdef1",
        "artifacts": ["product/packages/compilers/src/sandbox/intercept.ts"],
        "checks_run": [{"command": "npm test -- sandbox", "exit_code": 0}],
        "verdict": "PASS",
        "grading_report": {
            "schema_version": "1.0.0",
            "grading_id": "grade-sandbox-001",
            "domain": "engineering_code",
            "artifact_paths": ["product/packages/compilers/src/sandbox/intercept.ts"],
            "author_role": "sandbox_runtime_engineer",
            "reviewer_role": "qa_lead",
            "author_model": "gemini-4-neon",
            "reviewer_model": "claude-opus-5-5",
            "commit_sha": "abcdef1",
            "raw_score": 9.5,
            "evidence": [
                {"type": "unit_test", "ref": "npm test -- sandbox -> 12 passed", "verified": True},
                {"type": "code_review", "ref": "intercept.ts verified against R3F v8/v9", "verified": True},
            ],
            "defect_flags": [],
            "defects": [],
            "gaps_to_10": ["Add WebGPU WebGPURenderer init stress case under Chromium"],
            "rationale": "Zero-boilerplate Three/R3F interception passes all sandbox tests without leaks.",
        },
    }
    payload.update(overrides)
    return payload


class StudioOrchestratorTests(unittest.TestCase):
    def test_globs_overlap_disjoint_and_overlapping(self) -> None:
        self.assertFalse(
            so.globs_overlap("product/packages/compilers/src/sandbox/**", "product/packages/compilers/src/geometry/**")
        )
        self.assertFalse(so.globs_overlap("product/workers/python/skeleton_extract.py", "product/workers/blender/**"))
        self.assertTrue(so.globs_overlap("product/evidence/**/*.grade.json", "product/evidence/tasks/*.grade.json"))
        self.assertTrue(so.globs_overlap("studio/done_contract.json", "studio/**"))
        self.assertTrue(so.globs_overlap("scripts/**", "scripts/done_contract.py"))

    def test_check_wave_pass_and_conflict(self) -> None:
        agents = so.load_studio_agents(REPO_ROOT)
        clean_wave = [
            "sandbox_runtime_engineer",
            "geometry_skeleton_engineer",
            "shader_baker_engineer",
            "engine_export_engineer",
            "frontend_ui_engineer",
            "backend_infra_engineer",
        ]
        self.assertEqual(so.find_write_conflicts(agents, clean_wave), [])
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            gdir = root / ".gemini/agents"
            gdir.mkdir(parents=True)
            for rid, glob in (("a_eng", "product/api/**"), ("b_eng", "product/api/routes/**")):
                (gdir / f"{rid}.md").write_text(
                    f"---\nname: {rid}\ndescription: test\nmodel: inherit\ncapability_tier: frontier_coding\n"
                    f"thinking_level: high\nread_only: false\nskills: []\ntools: []\nwrite_globs:\n  - {glob}\n---\n",
                    encoding="utf-8",
                )
            tmp_agents = so.load_studio_agents(root)
            conflicts = so.find_write_conflicts(tmp_agents, ["a_eng", "b_eng"])
            self.assertEqual(len(conflicts), 1)

    def test_route_and_build_brief(self) -> None:
        agents = so.load_studio_agents(REPO_ROOT)
        routed = so.route_prompt(agents, "Implement TSL NodeMaterial MRT baking and JFA dilation")
        self.assertEqual(routed["primary_role"], "shader_baker_engineer")
        brief = so.build_brief(REPO_ROOT, agents, "engine_export_engineer", "Build UE5 export preset", "E1")
        self.assertEqual(brief["role"], "engine_export_engineer")
        self.assertIn("meshoptimizer", brief["global_skills"])

    def test_audit_roster_passes_live_repo(self) -> None:
        res = so.audit_roster(REPO_ROOT)
        self.assertTrue(res["valid"], res["errors"])

    def test_validate_handoff_payload_cases(self) -> None:
        ok = so.validate_handoff_payload(REPO_ROOT, _base_handoff(), require_grading=True, pass_threshold=9.0)
        self.assertTrue(ok["valid"], ok["errors"])

        self_review = so.validate_handoff_payload(
            REPO_ROOT, _base_handoff(to_role="sandbox_runtime_engineer"), require_grading=True
        )
        self.assertFalse(self_review["valid"])
        self.assertTrue(any("Self-certification" in e for e in self_review["errors"]))

        bad_check = so.validate_handoff_payload(
            REPO_ROOT,
            _base_handoff(checks_run=[{"command": "npm test", "exit_code": 1}]),
            require_grading=True,
        )
        self.assertFalse(bad_check["valid"])
        self.assertTrue(any("exited with 1" in e for e in bad_check["errors"]))


if __name__ == "__main__":
    unittest.main()
