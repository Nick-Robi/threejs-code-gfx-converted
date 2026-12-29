#!/usr/bin/env python3
from __future__ import annotations

from pathlib import Path
import sys
import unittest

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import done_contract as dc


class DoneContractTests(unittest.TestCase):
    def test_live_contract_validates_and_docs_synced(self) -> None:
        contract = dc.load_contract(REPO_ROOT)
        self.assertEqual(dc.validate_contract(REPO_ROOT, contract), [])
        self.assertEqual(dc.sync_docs(REPO_ROOT, contract, write=False), [])
        ci = dc.ci_check(REPO_ROOT, contract)
        self.assertTrue(ci["valid"], ci["errors"])

    def test_evaluate_contract_and_add_task_dry_run(self) -> None:
        contract = dc.load_contract(REPO_ROOT)
        eval_res = dc.evaluate_contract(REPO_ROOT, contract)
        self.assertTrue(eval_res["valid"], eval_res["errors"])
        self.assertIn(eval_res["action"], ("NOT_STARTED", "ITERATE", "DISCARD", "DONE"))
        self.assertEqual(eval_res["action"] == "DONE", eval_res["done_score"] >= dc.DONE_BAR)
        incomplete = {**contract, "owner_approval": None}
        blocked = dc.evaluate_contract(REPO_ROOT, incomplete)
        self.assertTrue(blocked["valid"], blocked["errors"])
        self.assertIn(blocked["action"], ("NOT_STARTED", "ITERATE", "DISCARD"))
        self.assertIn("owner_approval", str(blocked["gaps_to_done"]))
        updated = dc.add_task(
            REPO_ROOT,
            contract,
            parent="C1",
            node_id="C1-sub",
            title="Capture WebGPU vertex storage buffers",
            what_done_means="TSL positionNode computes vertex displacement and reads back exact float positions via getArrayBufferAsync.",
            owner="shader_baker_engineer",
            reviewer="qa_lead",
            grade_paths=[],
            handoff_paths=[],
            artifact_paths=[],
            commands=[],
            by="production_orchestrator",
        )
        self.assertIn("C1-sub", updated["nodes"])
        self.assertEqual(dc.validate_contract(REPO_ROOT, updated), [])

    def test_rejects_self_review_node(self) -> None:
        contract = dc.load_contract(REPO_ROOT)
        contract["nodes"]["D1"]["reviewer"] = contract["nodes"]["D1"]["owner"]
        errors = dc.validate_contract(REPO_ROOT, contract)
        self.assertTrue(any("self-review" in e for e in errors))

    def test_rejects_missing_grade_on_leaf(self) -> None:
        contract = dc.load_contract(REPO_ROOT)
        contract["nodes"]["D1"]["criteria"] = [
            {"id": "doc", "type": "artifact", "paths": ["PRODUCTION.md"], "describes": "PRODUCTION.md exists on disk"}
        ]
        errors = dc.validate_contract(REPO_ROOT, contract)
        self.assertTrue(any("leaf nodes need" in e for e in errors))


if __name__ == "__main__":
    unittest.main()
