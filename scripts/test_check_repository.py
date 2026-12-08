#!/usr/bin/env python3
from __future__ import annotations

import json
from pathlib import Path
import shutil
import sys
from tempfile import TemporaryDirectory
import unittest

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import check_repository as cr


class CheckRepositoryTests(unittest.TestCase):
    def _copy_governance(self, dst: Path) -> None:
        for rel in ("GEMINI.md", "AGENTS.md", "CLAUDE.md", "PRODUCTION.md", "README.md", "handoff.md", ".rehab-lint.json"):
            shutil.copy2(REPO_ROOT / rel, dst / rel)
        for folder in (".gemini", ".claude", "studio", "tools/rehab", "scripts", ".agents"):
            shutil.copytree(REPO_ROOT / folder, dst / folder)

    def test_live_repository_passes(self) -> None:
        res = cr.run_checks(REPO_ROOT)
        self.assertTrue(res["valid"], res["errors"])

    def test_detects_token_budget_breach(self) -> None:
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._copy_governance(root)
            (root / "GEMINI.md").write_text(("x " * 2600) + "\n", encoding="utf-8")
            res = cr.run_checks(root)
            self.assertFalse(res["valid"])
            self.assertTrue(any("token" in e or "lines" in e for e in res["errors"]))

    def test_detects_deprecated_model_and_missing_claude_parity(self) -> None:
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            self._copy_governance(root)
            (root / ".claude/agents/qa-lead.md").unlink()
            cat_path = root / "studio/model_catalog.json"
            cat = json.loads(cat_path.read_text(encoding="utf-8"))
            cat["task_profiles"]["orchestration"]["default_gemini_model"] = "gemini-2.5-pro"
            cat_path.write_text(json.dumps(cat, indent=2), encoding="utf-8")
            res = cr.run_checks(root)
            self.assertFalse(res["valid"])
            self.assertTrue(any("Parity" in e or "Missing Claude" in e for e in res["errors"]))
            self.assertTrue(any("deprecated" in e for e in res["errors"]))


if __name__ == "__main__":
    unittest.main()
