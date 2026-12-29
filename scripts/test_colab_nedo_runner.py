import io
import json
import runpy
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from scripts import colab_nedo_and_turnaround_sweep as sweep


def cli(script, *args):
    output = io.StringIO()
    with patch.dict(sys.modules, {"torch": None}), patch.object(sys, "argv", [str(script), *map(str, args)]):
        with redirect_stdout(output):
            runpy.run_path(str(script), run_name="__main__")
    return output.getvalue().strip()


class ColabRunnerTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.glb = self.root / "synthetic.glb"
        sweep.synthetic_two_mesh_glb(self.glb)
        self.source = Path(sweep.__file__)
        self.runner = self.emit(self.source, "left.py", "slacksL")

    def emit(self, source, filename, mesh):
        out = self.root / filename
        result = json.loads(cli(source, "--input-glb", self.glb, "--mesh-filter", mesh, "--emit-colab-runner", out))
        self.assertEqual(result["runner"], str(out))
        self.assertEqual(result["garment_b64_bytes"], len(sweep.pack_glb_garment_b64(self.glb, mesh)))
        return out

    def check_mesh(self, source, mesh, *args):
        result = json.loads(cli(source, "--steps", 1, "--substeps", 1, *args))
        self.assertTrue(result["ok"])
        self.assertEqual(result["device"], "cpu")
        self.assertEqual(result["extracted_meshes"], [mesh])
        self.assertEqual((result["particle_count"], result["triangles"]), (4, 2))

    def test_explicit_glb_and_filters_override_bundled_default(self):
        self.check_mesh(self.runner, "slacksL")
        for flag in ("--mesh-filter", "--garment-part"):
            with self.subTest(flag=flag):
                self.check_mesh(self.runner, "slacksR", "--input-glb", self.glb, flag, "slacksR")
        with self.assertRaisesRegex(ValueError, "No garment matching"):
            cli(self.runner, "--input-glb", self.glb, "--mesh-filter", "missing", "--steps", 1)
        other = self.root / "right.glb"
        other.write_bytes(self.glb.read_bytes().replace(b"slacksL", b"fixture"))
        self.check_mesh(self.runner, "slacksR", "--input-glb", other)

    def test_explicit_payload_keeps_priority_and_pack_respects_filter(self):
        right = cli(self.runner, "--pack-glb", self.glb, "--garment-part", "slacksR")
        self.assertEqual(right, sweep.pack_glb_garment_b64(self.glb, "slacksR"))
        self.check_mesh(self.runner, "slacksR", "--garment-b64", right)
        self.check_mesh(self.runner, "slacksR", "--garment-b64", right, "--input-glb", self.glb, "--mesh-filter", "slacksL")
        self.check_mesh(self.runner, "slacksR", "--garment-b64", "", "--input-glb", self.glb, "--mesh-filter", "slacksR")

    def test_explicit_empty_payload_and_unbundled_cli_keep_the_grid(self):
        for script, args in ((self.source, []), (self.runner, ["--garment-b64", ""])):
            with self.subTest(script=script):
                result = json.loads(cli(script, "--rings", 2, "--cols", 8, "--steps", 1, "--substeps", 1, *args))
                self.assertTrue(result["ok"])
                self.assertEqual((result["source_mode"], result["particle_count"]), ("parametric_skirt", 16))

    def test_reemission_replaces_only_the_default(self):
        second = self.emit(self.runner, "right.py", "slacksR")
        self.check_mesh(second, "slacksR")
        self.check_mesh(second, "slacksL", "--input-glb", self.glb, "--garment-part", "slacksL")
        self.check_mesh(self.runner, "slacksL")
        third = self.emit(second, "left-again.py", "slacksL")
        self.assertEqual(third.read_bytes(), self.runner.read_bytes())
        self.check_mesh(third, "slacksL")


if __name__ == "__main__":
    unittest.main()
