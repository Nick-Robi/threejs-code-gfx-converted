from pathlib import Path
import re
import subprocess
import sys
import unittest

import yaml

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.rehab.anti_slop_lint import lint_repo, load_config


class StudioCiWorkflowTests(unittest.TestCase):
    def test_studio_ci_workflow_gates_all_required_suites(self) -> None:
        path = REPO_ROOT / ".github/workflows/studio-ci.yml"
        workflow = yaml.safe_load(path.read_text(encoding="utf-8"))
        jobs = workflow["jobs"]
        runners = {
            "validate-linux": ("LINUX", "ubuntu-slim"),
            "validate-windows": ("WINDOWS", "windows-latest"),
            "translation-tests": ("LINUX", "ubuntu-latest"),
        }
        self.assertTrue(runners.keys() <= jobs.keys(), f"Missing jobs {runners.keys() - jobs.keys()}")
        self.assertEqual(workflow["concurrency"]["group"], "studio-ci-${{ github.ref }}")
        self.assertIs(workflow["concurrency"]["cancel-in-progress"], True)
        self.assertIn("vars.CI_WINDOWS_RUNNER", jobs["validate-windows"]["if"])
        validation = {
            "python scripts/check_repository.py",
            "python tools/rehab/anti_slop_lint.py --repo .",
            "python -IB tools/rehab/verify_changes.py --audit-defects",
            'python -IB -m unittest discover -s scripts -p "test_*.py" -v',
            "node --test scripts/test_comment_rules.mjs",
        }
        translation = {
            "python -IB scripts/colab_nedo_and_turnaround_sweep.py --self-test",
            "npm ci --prefix product/sandbox-js",
            "node --test product/sandbox-js/tests/flagship_clearance.test.mjs",
            "node --test product/sandbox-js/tests/web_nedo_runtime.test.mjs",
            "node --test product/sandbox-js/tests/*.test.mjs",
            "node --test --test-isolation=none product/sandbox-js/tests/*.test.mjs",
            "cargo clippy --locked --workspace --lib --bins --no-deps -- -D warnings",
        }
        for suite in (
            "t2a-runtime --lib pipeline::motion",
            "t2a-export --test skinned_normals",
            "t2a-qa --test view_integrity",
            "t2a-geom --lib skin_binding",
            "t2a-export --test vrm_and_physics",
            "t2a-geom --test nedo_solver",
            "t2a-qa --test turnaround",
            "t2a-server --test mcp_server",
            "t2a-ir",
            "t2a-gpu --lib --test scene_pose --test pose_and_mtoon --test viewport_modes --test parallax --test finalize_extras",
            "t2a-runtime --test flagship_pipeline",
            "t2a-cli --test flagship_cli",
            "t2a-studio --lib --test creator_studio --test theme_contrast",
        ):
            translation.add(f"cargo test --locked -p {suite}")
        for name, (platform, fallback) in runners.items():
            with self.subTest(job=name):
                job = jobs[name]
                expected = f"fromJSON(vars.CI_{platform}_RUNNER || '\"{fallback}\"')"
                self.assertEqual(job["runs-on"], "${{ " + expected + " }}")
                self.assertFalse(job.get("continue-on-error"))
                if name != "validate-windows":
                    self.assertNotIn("if", job)
                commands = {
                    line.strip()
                    for step in job["steps"]
                    if "if" not in step and not step.get("continue-on-error")
                    for line in step.get("run", "").splitlines()
                }
                if name == "translation-tests":
                    targets = {"skin_binding", "moving_parts", "glb_motion"}
                    export_runs = [
                        set(line.split(" --test ")[1:]) for line in commands
                        if re.fullmatch(r"cargo test --locked -p t2a-export(?: --test [A-Za-z0-9_-]+)+", line)
                    ]
                    self.assertTrue(any(targets <= run for run in export_runs), f"Missing exporter suites {sorted(targets)}")
                required = translation if name == "translation-tests" else validation
                self.assertFalse(required - commands, f"Missing gates {sorted(required - commands)}")

    def test_clean_tracked_tree_passes_anti_slop_lint(self) -> None:
        tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=REPO_ROOT)
        paths = tracked.decode("utf-8").rstrip("\0").split("\0")
        self.assertIn("product/crates/t2a-server/src/mcp_protocol.rs", paths)
        violations = lint_repo(REPO_ROOT, load_config(REPO_ROOT, None), paths)
        errors = [f"{v.rule} {v.path}:{v.line} {v.problem}" for v in violations if v.severity == "error"]
        self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()
