import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from scripts import studio_orchestrator as app


class Orchestration(unittest.TestCase):
    def test_glob_overlap(self):
        for a, b, expected in (
            ("product/*/foo.py", "product/bar/*.py", True),
            ("product/*.js", "product/*.py", False),
            ("product/*/foo.py", "product/foo.py", False),
            ("product/**/a?d.*", "product/abd.py", True),
            ("product/**/a?d.*", "product/a/b/abd.py", True),
            ("product/**/foo", "product/xfoo", False),
            ("product/*/foo", "product/a/b/foo", False),
            ("./.agents/**", ".agents/a", True),
            (".agents/**", "agents/a", False),
            ("a*x", "a*y", False),
            ("**/*.grade.json", "product/build/**", True),
            ("", "*", False),
        ):
            for left, right in ((a, b), (b, a)):
                self.assertEqual(app.globs_overlap(left, right), expected, (left, right))
                writers = {"a": SimpleNamespace(read_only=False, write_globs=[left]),
                           "b": SimpleNamespace(read_only=False, write_globs=[right])}
                self.assertEqual(bool(app.find_write_conflicts(writers, ["a", "b"])), expected)
                writers["a"].read_only = True
                self.assertFalse(app.find_write_conflicts(writers, ["a", "b"]))


if __name__ == "__main__":
    unittest.main()
