import posixpath
import re
import shlex
import subprocess
import unittest
from pathlib import Path, PurePosixPath

import yaml


ROOT = Path(__file__).resolve().parents[1]
INCLUDE = re.compile(r'\binclude(?:_str|_bytes)?\s*!\s*\(\s*(?:r#*)?"([^"]+)"')


def rust_inputs():
    crates = ROOT / "product/crates"
    for source in sorted(crates.glob("*/src/**/*.rs")):
        parent = PurePosixPath(source.parent.relative_to(ROOT))
        for literal in INCLUDE.findall(source.read_text(encoding="utf-8")):
            yield PurePosixPath(posixpath.normpath(parent / literal))


def builder_files(recipe):
    tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT)
    files = {PurePosixPath(name) for name in tracked.decode().split("\0") if name}
    builder = False
    copied = {}
    workdir = PurePosixPath("/")
    for line in recipe.splitlines():
        words = shlex.split(line, comments=True)
        if not words:
            continue
        instruction, args = words[0].upper(), words[1:]
        if instruction == "FROM":
            builder = [word.lower() for word in args[-2:]] == ["as", "builder"]
        if not builder:
            continue
        if instruction == "WORKDIR":
            workdir /= args[0]
        elif instruction == "COPY":
            if args[0].startswith("--"):
                raise AssertionError(f"Unsupported builder COPY options: {line}")
            *sources, target = args
            destination = workdir / target
            for source in map(PurePosixPath, sources):
                if source in files:
                    path = destination / source.name if target.endswith("/") else destination
                    copied[path] = source
                else:
                    for path in files:
                        if path.is_relative_to(source):
                            copied[destination / path.relative_to(source)] = path
        elif instruction == "RUN" and args[:2] == ["cargo", "build"]:
            return {path.relative_to(workdir): src for path, src in copied.items() if path.is_relative_to(workdir)}
    raise AssertionError("Missing cargo build in the builder stage")


class ComposeBuildTests(unittest.TestCase):
    def setUp(self):
        compose = yaml.safe_load((ROOT / "docker-compose.yml").read_text(encoding="utf-8"))
        self.build = compose["services"]["three2asset"]["build"]

    def test_builder_copies_rust_includes_before_cargo_build(self):
        self.assertEqual((ROOT / self.build["context"]).resolve(), ROOT)
        copied = builder_files(self.build["dockerfile_inline"])
        required = set(rust_inputs())
        parents = {path.parent.as_posix() for path in required}
        self.assertIn("product/workers/native-web", parents)
        self.assertIn("product/workers/unity/Native", parents)
        for path in sorted(required):
            with self.subTest(include=path.as_posix()):
                self.assertTrue((ROOT / path).is_file(), f"Missing build input {path}")
                self.assertEqual(copied.get(path), path, f"Builder must copy {path} at its source-relative path")

    def test_browser_references_survive_compose_interpolation(self):
        recipe = self.build["dockerfile_inline"]
        command, = (line for line in recipe.splitlines() if line.startswith("RUN browser="))
        self.assertIn('test -x "$$browser"', command)
        self.assertIn('ln -s "$$browser" /usr/bin/chromium', command)


if __name__ == "__main__":
    unittest.main()
