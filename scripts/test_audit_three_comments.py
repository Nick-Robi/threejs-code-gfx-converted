import subprocess
import unittest
from pathlib import Path


class CommentRulesTests(unittest.TestCase):
    def test_three_comments(self):
        subprocess.run(
            ["node", "--test", "scripts/test_audit_three_comments.mjs"],
            cwd=Path(__file__).resolve().parents[1],
            check=True,
            timeout=30,
        )
