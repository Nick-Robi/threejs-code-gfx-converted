import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import test_verify_import as fixtures


check = fixtures.check
FIRST = "Assets/Bundle/asset_unity.prefab"
SECOND = "Assets/Bundle/asset_unity 1.prefab"
AVATAR = "Assets/Bundle/asset_unity 1.asset"


class PrefabDeliveryTests(unittest.TestCase):
    def setUp(self):
        self.job = fixtures.UnityImportTests()
        self.job.setUp()
        self.addCleanup(self.job.doCleanups)
        self.job.result.update(prefabReloaded=True, originalPreserved=True, bodyHit=True, prefabPath=SECOND)
        self.files = [FIRST, SECOND]
        self.project = self.job.out / "project"

    def simulate(self, command, **kwargs):
        for name in self.files:
            (self.project / name).write_bytes(b"%YAML 1.1")
        return self.job.simulate(command, **kwargs)

    def run_editor(self):
        with patch.object(subprocess, "run", side_effect=self.simulate) as run:
            result = check.verify(self.job.fbx, self.job.result["kind"], self.job.out, require_prefab=True)
        run.assert_called_once()
        self.assertEqual(result["unityExit"], 0)
        return result

    def test_delivery_uses_only_repo_editor_sources_and_ignores_neighboring_code(self):
        for folder in ("", "Editor", "Editor~", "Plugins", "textures"):
            for name in ("Three2AssetCheck.cs", "Three2AssetPrefab.cs", "Extra.dll", "Example.asmdef"):
                rogue = self.job.fbx.parent / folder / name
                rogue.parent.mkdir(exist_ok=True)
                rogue.write_bytes(b"untrusted")
        result = self.run_editor()
        self.assertEqual(result["status"], "PASS", result)
        assets = self.project / "Assets"
        scripts = {path.relative_to(assets).as_posix(): path.read_bytes() for path in assets.rglob("*.cs")}
        menu = check.PREFAB.read_text(encoding="utf-8").encode()
        self.assertEqual(result["prefabScriptSha256"], hashlib.sha256(menu).hexdigest())
        self.assertEqual(scripts, {
            "Editor/Three2AssetPrefab.cs": menu,
            "Editor/Three2AssetCheck.cs": (check.WORKER / "Editor/Three2AssetCheck.cs").read_text(encoding="utf-8").encode(),
            f"Editor/{check.SCRIPT}.cs": check.reviewed_source().encode(),
        })
        self.assertFalse(list(assets.rglob("*.dll")) + list(assets.rglob("*.asmdef")))

    def test_command_line_rejects_import_only_report(self):
        self.job.result.pop("prefabReloaded")
        args = ["verify_import", "--kind", "prop", "--input", str(self.job.fbx), "--out", str(self.job.out)]
        with patch.object(subprocess, "run", side_effect=self.simulate), patch.object(sys, "argv", args), patch("builtins.print"):
            self.assertEqual(check.main(), 1)
        result = json.loads((self.job.out / "report.json").read_text(encoding="utf-8"))
        self.assertIn("reload", result["error"])

    def test_new_prefab_must_exist_on_disk(self):
        self.files.remove(SECOND)
        result = self.run_editor()
        self.assertEqual(result["status"], "FAIL")
        self.assertIn("missing or linked", result["error"])

    def test_cannot_claim_original_preserved_without_original(self):
        self.files.remove(FIRST)
        self.assertEqual(self.run_editor()["status"], "FAIL")

    def test_no_stale_overwritten_empty_or_external_prefab(self):
        self.assertEqual(self.run_editor()["status"], "PASS")
        for field, value in (("originalPreserved", False), ("prefabReloaded", 1), ("prefabPath", FIRST),
                             ("prefabPath", "../escape.prefab"), ("prefabPath", "Assets/Bundle/Control.prefab"),
                             ("prefabPath", "Assets/Bundle/asset_unity 1.prefab.cs")):
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                check.verify_prefab(self.project, "prop", {**self.job.result, field: value})
        (self.project / SECOND).write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "empty prefab"):
            check.verify_prefab(self.project, "prop", self.job.result)

    def test_collider_required_for_props_and_vehicle(self):
        self.assertEqual(self.run_editor()["status"], "PASS")
        for kind in ("vehicle", "prop"):
            for value in (False, None, 1):
                with self.subTest(kind=kind, value=value), self.assertRaisesRegex(ValueError, "body collision"):
                    check.verify_prefab(self.project, kind, {**self.job.result, "bodyHit": value})

    def test_character_needs_own_persistent_avatar(self):
        self.job.result.update(kind="character", humanoid=True, avatarPath=AVATAR, weightedVertices=24,
                               restored=True, bentVertices=6, maxBendMetres=0.2, maxRestErrorMetres=0.00001)
        self.files.append(AVATAR)
        self.assertEqual(self.run_editor()["status"], "PASS")
        with self.assertRaisesRegex(ValueError, "persistent Avatar"):
            check.verify_prefab(self.project, "character", {**self.job.result, "avatarPath": FIRST})
        (self.project / AVATAR).unlink()
        with self.assertRaisesRegex(ValueError, "missing or linked"):
            check.verify_prefab(self.project, "character", self.job.result)

    def test_missing_wheel_fails_even_with_body_and_reloaded_prefab(self):
        self.job.result.update(kind="vehicle", wheelsMoved=3)
        result = self.run_editor()
        self.assertEqual(result["status"], "FAIL")
        self.assertIn("wheel movement", result["error"])

    def test_saved_environment_needs_all_floor_hits_and_moving_door(self):
        self.job.result.update(kind="environment", floorHits=3, doors=1, bodyHit=False)
        self.assertEqual(self.run_editor()["status"], "PASS")
        for field, value in (("floorHits", 2), ("doors", 0)):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "walkable floor or door"):
                check.verify_results("environment", {**self.job.result, field: value}, self.job.item, self.job.maps)


if __name__ == "__main__":
    unittest.main()
