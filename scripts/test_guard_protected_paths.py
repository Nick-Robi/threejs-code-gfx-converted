import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

REPO_ROOT = Path(__file__).resolve().parents[1]
GUARD_SCRIPT = REPO_ROOT / "tools/rehab/guard_protected_paths.py"
DEFAULT_PROTECTED = ["GEMINI.md", ".claude/settings.json", "tools/rehab"]


class GuardProtectedPathsTests(TestCase):
    def _clean_env(self, project_dir: Path | None = None) -> dict[str, str]:
        env = os.environ.copy()
        for key in ("REHAB_ROLE", "REHAB_PROTECTED_PATHS", "CLAUDE_PROJECT_DIR"):
            env.pop(key, None)
        if project_dir is not None:
            env["CLAUDE_PROJECT_DIR"] = str(project_dir)
        return env

    def _init_git(self, path: Path) -> None:
        proc = subprocess.run(["git", "init", "-q"], cwd=str(path), capture_output=True, text=True, check=False)
        self.assertEqual(proc.returncode, 0, proc.stderr)

    def _nested_repo_fixture(
        self, protected_paths: list[str] | None = None, copy_guard: bool = False
    ) -> tuple[Path, Path, Path]:
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        parent = Path(tmp.name).resolve()
        nested = parent / "nested"
        nested.mkdir()
        self._init_git(parent)
        self._init_git(nested)
        (parent / ".rehab-lint.json").write_text(
            json.dumps({"protected_paths": protected_paths or DEFAULT_PROTECTED}),
            encoding="utf-8",
        )
        script = GUARD_SCRIPT
        if copy_guard:
            script = parent / "tools/rehab/guard_protected_paths.py"
            script.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(GUARD_SCRIPT, script)
        return parent, nested, script

    def _run_guard(
        self, script: Path, cwd: Path, payload: dict[str, object], project_dir: Path | None = None
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(script)],
            input=json.dumps(payload),
            cwd=str(cwd),
            env=self._clean_env(project_dir),
            capture_output=True,
            text=True,
            check=False,
        )

    def test_blocks_protected_edit_from_nested_git_repo_with_claude_project_dir(self) -> None:
        parent, nested, script = self._nested_repo_fixture()
        abs_blocked = self._run_guard(
            script,
            nested,
            {"tool_name": "Edit", "tool_input": {"file_path": str(parent / "GEMINI.md")}},
            project_dir=parent,
        )
        self.assertEqual(abs_blocked.returncode, 2)
        self.assertIn("[RW-GUARD]", abs_blocked.stderr)

        rel_blocked = self._run_guard(
            script,
            nested,
            {"tool_name": "Edit", "tool_input": {"file_path": "../GEMINI.md"}},
            project_dir=parent,
        )
        self.assertEqual(rel_blocked.returncode, 2)
        self.assertIn("[RW-GUARD]", rel_blocked.stderr)

        allowed = self._run_guard(
            script,
            nested,
            {"tool_name": "Edit", "tool_input": {"file_path": str(nested / "src" / "page.tsx")}},
            project_dir=parent,
        )
        self.assertEqual(allowed.returncode, 0, allowed.stderr)
        self.assertEqual(allowed.stderr, "")

    def test_blocks_protected_edit_from_nested_git_repo_without_env_via_script_root(self) -> None:
        parent, nested, script = self._nested_repo_fixture(copy_guard=True)
        blocked = self._run_guard(
            script,
            nested,
            {"tool_name": "Edit", "tool_input": {"file_path": str(parent / "GEMINI.md")}},
        )
        self.assertEqual(blocked.returncode, 2)
        self.assertIn("[RW-GUARD]", blocked.stderr)

        allowed = self._run_guard(
            script,
            nested,
            {"tool_name": "Edit", "tool_input": {"file_path": str(nested / "app.tsx")}},
        )
        self.assertEqual(allowed.returncode, 0, allowed.stderr)

    def test_blocks_powershell_mutation_from_nested_repo(self) -> None:
        parent, nested, script = self._nested_repo_fixture()
        blocked = self._run_guard(
            script,
            nested,
            {"tool_name": "PowerShell", "tool_input": {"command": "'x' | Set-Content ../GEMINI.md"}},
            project_dir=parent,
        )
        self.assertEqual(blocked.returncode, 2)
        self.assertIn("[RW-GUARD]", blocked.stderr)

    def test_python_inline_eval_remains_fail_closed_on_protected_path(self) -> None:
        parent, _, script = self._nested_repo_fixture(protected_paths=[*DEFAULT_PROTECTED, ".rehab-lint.json"])
        blocked = self._run_guard(
            script,
            parent,
            {
                "tool_name": "Bash",
                "tool_input": {"command": "python -c \"import json; print(json.load(open('.rehab-lint.json')))\""},
            },
            project_dir=parent,
        )
        self.assertEqual(blocked.returncode, 2)
        self.assertIn("[RW-GUARD]", blocked.stderr)

    def test_unrelated_temp_repo_without_config_does_not_leak_studio_rules(self) -> None:
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        other = Path(tmp.name).resolve()
        self._init_git(other)
        allowed = self._run_guard(
            GUARD_SCRIPT,
            other,
            {"tool_name": "Edit", "tool_input": {"file_path": str(other / "GEMINI.md")}},
        )
        self.assertEqual(allowed.returncode, 0, allowed.stderr)

    def test_claude_settings_anchors_hooks_and_matches_powershell(self) -> None:
        settings = json.loads((REPO_ROOT / ".claude/settings.json").read_text(encoding="utf-8"))
        hooks = settings["hooks"]
        pre_entry = hooks["PreToolUse"][0]
        matchers = set(pre_entry["matcher"].split("|"))
        for tool_name in ("Edit", "Write", "Bash", "PowerShell"):
            self.assertIn(tool_name, matchers)
        pre_cmd = pre_entry["hooks"][0]["command"]
        self.assertIn("$CLAUDE_PROJECT_DIR", pre_cmd)
        self.assertIn("tools/rehab/guard_protected_paths.py", pre_cmd)

        task_cmd = hooks["TaskCompleted"][0]["hooks"][0]["command"]
        for token in (
            "$CLAUDE_PROJECT_DIR",
            "tools/rehab/anti_slop_lint.py",
            "--repo",
            "--baseline",
            "--hook-exit-2",
        ):
            self.assertIn(token, task_cmd)
        self.assertNotIn("--ratchet-baseline", task_cmd)
