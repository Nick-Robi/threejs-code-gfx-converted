import json
import subprocess
import tomllib
import unittest
from pathlib import Path

import yaml


ROOT = Path(__file__).resolve().parents[1]


class ComposeServiceTests(unittest.TestCase):
    def test_service_packages_native_entry_and_probes_its_bound_port(self):
        service = yaml.safe_load((ROOT / "docker-compose.yml").read_text(encoding="utf8"))["services"]["three2asset"]
        manifest = tomllib.loads((ROOT / "product/crates/t2a-cli/Cargo.toml").read_text(encoding="utf8"))
        binary = manifest["bin"][0]
        cmd = service["command"]
        self.assertEqual(cmd[:2], ["/usr/local/bin/" + binary["name"], "serve"])
        recipe = service["build"]["dockerfile_inline"]
        self.assertIn("-p " + manifest["package"]["name"], recipe)
        self.assertIn("target/release/" + binary["name"] + " " + cmd[0], recipe)
        self.assertTrue((ROOT / "product/crates/t2a-cli" / binary["path"]).is_file())
        port = cmd[cmd.index("--port") + 1]
        self.assertEqual(cmd[cmd.index("--host") + 1], "0.0.0.0")
        self.assertEqual(service["ports"], [f"127.0.0.1:{port}:{port}"])
        self.assertEqual(cmd[cmd.index("--data-dir") + 1], "/app/data")
        check = service["healthcheck"]["test"]
        self.assertEqual(check[:3], ["CMD", "node", "-e"])
        url = json.dumps(f"http://127.0.0.1:{port}/api/health")
        for response, expected in [("Promise.resolve({ok:true})", 0), ("Promise.resolve({ok:false})", 1),
                                   ("Promise.reject(new Error())", 1)]:
            mock = f"globalThis.fetch = url => {{ if (url !== {url}) process.exit(2); return {response}; }}; "
            result = subprocess.run(["node", "-e", mock + check[3]], timeout=10, check=False)
            self.assertEqual(result.returncode, expected)


if __name__ == "__main__":
    unittest.main()
