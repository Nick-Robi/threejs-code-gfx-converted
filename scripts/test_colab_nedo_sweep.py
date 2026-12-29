import math
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import colab_nedo_and_turnaround_sweep as sweep


class ColabNedoSweepTests(unittest.TestCase):
    def test_multi_primitive_glb_extraction_and_pack_roundtrip(self):
        with tempfile.TemporaryDirectory() as td:
            glb = Path(td) / "two_leg_slacks.glb"
            sweep.synthetic_two_mesh_glb(glb)
            verts, pins, edges, batches, tris, names = sweep.extract_garment_from_glb(glb)
            self.assertEqual(len(verts), 8)
            self.assertEqual(sorted(names), ["slacksL", "slacksR"])
            self.assertEqual(tris, 4)
            self.assertTrue(all(len({v for e in b for v in e}) == 2 * len(b) for b in batches))
            packed = sweep.unpack_garment_b64(sweep.pack_glb_garment_b64(glb))
            self.assertEqual(packed[1:], (pins, edges, batches, tris, names))

    def test_xpbd_compliance_and_accumulated_lambda_monotonicity(self):
        stretches = []
        for compliance in (1e-7, 1e-6, 1e-2):
            pos = np.array([[0.0, 0.0, 0.0], [1.1, 0.0, 0.0]])
            batch = (slice(None), [0], [1], np.zeros(1), np.ones(1), np.ones(1))
            lambdas = np.zeros(1)
            alpha = compliance / (1.0 / 480.0) ** 2
            for _ in range(10):
                sweep.solve_color(pos, batch, lambdas, alpha)
            stretch = float(pos[1, 0] - 1.0)
            self.assertTrue(math.isclose(stretch, 0.1 * alpha / (1.0 + alpha)))
            self.assertGreater(abs(float(lambdas[0])), 0.0)
            stretches.append(stretch)
        self.assertLess(stretches[0], stretches[1])
        self.assertLess(stretches[1], stretches[2])

    def test_pass_flagship_glbs_when_present(self):
        repo = Path(__file__).resolve().parents[1]
        root = next((p for p in (repo / "out/hillclimb/pass5", repo / "out/hillclimb/pass4")
                     if (p / "anime_vanguard/canonical/asset.glb").exists()), None)
        if root is None:
            self.skipTest("Optional flagship garment files are absent")
        for key, expected, meshes in (
            ("anime_vanguard", 1408, ["asymmetric_pleated_skirt"]),
            ("anime_swapped", 1680, ["slacksL", "slacksR"]),
            ("realistic_atelier", 1680, ["slacksL", "slacksR"]),
        ):
            verts, _, _, _, _, names = sweep.extract_garment_from_glb(root / key / "canonical/asset.glb")
            self.assertEqual(len(verts), expected)
            self.assertEqual(sorted(names), meshes)


if __name__ == "__main__":
    unittest.main()
