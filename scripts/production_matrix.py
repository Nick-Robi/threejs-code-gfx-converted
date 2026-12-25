#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import shlex
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts.production_matrix_report import (
    CANONICAL, CONVERT_SUMMARY, CROSSFORMAT, GLBS, LODS, PRESETS, audit_report, lods_not_required, parity_report,
    read_json, render_table, summarize,
)

MANIFEST = "product/fixtures/production_manifest.json"
AUDIT_SCRIPT = "product/workers/blender/asset_audit.py"
CROSSFORMAT_SCRIPT = "product/workers/blender/cross_format_audit.py"
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.3\blender.exe"
STAGES = ("export", "verify", "audit", "crossformat", "summary")
RESOLUTIONS = (1024, 2048, 4096, 8192)
CAPTURE_RESOLUTIONS = (512, 1024, 2048)
CONVERT_TARGETS = "canonical-glb,ue5,unity,godot,roblox,web,r3f,usdz"
Runner = Callable[[tuple[str, ...], Path], int]


class MatrixError(Exception):
    pass


@dataclass(frozen=True)
class Fixture:
    slug: str
    path: str
    res: int

    @property
    def id(self) -> str:
        return self.slug.split("-", 1)[0]


@dataclass(frozen=True)
class Config:
    repo_root: Path
    out_root: Path
    exe: str
    blender: str
    capture_res: int
    ao: bool = True
    res: int | None = None
    gpu_wrapper: tuple[str, ...] = ()


@dataclass(frozen=True)
class Step:
    stage: str
    slug: str
    name: str
    command: tuple[str, ...]
    inputs: tuple[Path, ...]
    outputs: tuple[Path, ...]
    clean: Path | None = None
    gpu: bool = False
    heavy: bool = False
    lod: bool = False


def parse_manifest(doc: object, repo_root: Path | None = None) -> list[Fixture]:
    rows = doc.get("fixtures") if isinstance(doc, dict) else None
    if not isinstance(rows, list) or not rows:
        raise MatrixError("manifest needs a non-empty 'fixtures' list")
    fixtures: list[Fixture] = []
    for row in rows:
        path, res = (row.get("path"), row.get("res")) if isinstance(row, dict) else (None, None)
        if not isinstance(path, str) or not path:
            raise MatrixError(f"manifest fixture needs a 'path' string: {row!r}")
        fixture = Fixture(Path(path).stem, path, res)
        if not (len(fixture.id) == 2 and fixture.id.isdigit()):
            raise MatrixError(f"{path}: file name must start with a two-digit id")
        if isinstance(res, bool) or res not in RESOLUTIONS:
            raise MatrixError(f"{path}: 'res' must be one of {RESOLUTIONS}, got {res!r}")
        if any(f.id == fixture.id for f in fixtures):
            raise MatrixError(f"{path}: duplicate fixture id {fixture.id}")
        if repo_root is not None and not (repo_root / path).is_file():
            raise MatrixError(f"{path}: fixture file does not exist")
        fixtures.append(fixture)
    return fixtures


def manifest_capture_res(doc: dict) -> int:
    value = doc.get("captureRes")
    if isinstance(value, bool) or value not in CAPTURE_RESOLUTIONS:
        raise MatrixError(f"manifest 'captureRes' must be one of {CAPTURE_RESOLUTIONS}, got {value!r}")
    return value


def select_fixtures(fixtures: list[Fixture], only: str | None) -> list[Fixture]:
    keys = [t.strip() for t in (only or "").split(",") if t.strip()]
    keys = [k.zfill(2) if k.isdigit() else k for k in keys]
    if not keys:
        return list(fixtures)
    unknown = [k for k in keys if not any(k in (f.id, f.slug) for f in fixtures)]
    if unknown:
        raise MatrixError(f"--only names unknown fixtures: {', '.join(unknown)}")
    return [f for f in fixtures if f.id in keys or f.slug in keys]


def select_stages(raw: str | None) -> list[str]:
    names = [t.strip() for t in (raw or "").split(",") if t.strip()]
    unknown = [n for n in names if n not in STAGES]
    if unknown:
        raise MatrixError(f"--stage must be one of {', '.join(STAGES)}; got {', '.join(unknown)}")
    return [s for s in STAGES if not names or s in names]


def crossformat_command(cfg: Config, canonical: Path, candidate: Path, report: Path) -> tuple[str, ...]:
    files = ("--canonical", canonical.as_posix(), "--candidate", candidate.as_posix(), "--out", report.as_posix())
    return (cfg.blender, "--background", "--python", CROSSFORMAT_SCRIPT, "--", *files)


def plan_steps(fixtures: list[Fixture], stages: list[str], cfg: Config) -> list[Step]:
    steps: list[Step] = []
    exe, capture = cfg.repo_root / cfg.exe, ("--capture-res", str(cfg.capture_res))
    audit_script = cfg.repo_root / AUDIT_SCRIPT
    cross_script = cfg.repo_root / CROSSFORMAT_SCRIPT
    for fx in fixtures:
        out = cfg.out_root / fx.slug
        res = cfg.res or fx.res
        if "export" in stages:
            cmd = (cfg.exe, "convert", fx.path, "--out", out.as_posix(), "--res", str(res), "--ssaa", "2")
            cmd += capture + ("--strict", "--lods", "--targets", CONVERT_TARGETS) + (() if cfg.ao else ("--no-ao",))
            done = (out / CANONICAL, out / "manifest.json", out / CONVERT_SUMMARY)
            source = (cfg.repo_root / fx.path, exe)
            steps.append(Step("export", fx.slug, "export", cmd, source, done, out, True, res >= 4096))
        for target, rel in {**PRESETS, **LODS}.items() if "verify" in stages else ():
            dest = out / "qa-verify" / target
            cmd = (cfg.exe, "verify-glb", (out / rel).as_posix(), "--ref-dir", (out / "qa-work/ref").as_posix())
            cmd += ("--out", dest.as_posix()) + capture + ("--target", target, "--strict")
            report = (parity_report(out, target),)
            steps.append(Step("verify", fx.slug, f"verify-{target}", cmd, (out / rel, exe), report, dest, True, lod=target in LODS))
        for kind, rel in GLBS.items() if "audit" in stages else ():
            dest = audit_report(cfg.out_root, fx.slug, kind)
            cmd = (cfg.blender, "--background", "--python", AUDIT_SCRIPT, "--", "--input", (out / rel).as_posix())
            overlap = "1.0" if kind in LODS else "0.01"
            cmd += ("--profile", "game", "--strict", "--max-uv-overlap", overlap, "--out", dest.as_posix())
            steps.append(Step("audit", fx.slug, f"audit-{kind}", cmd, (out / rel, audit_script), (dest,), dest, lod=kind in LODS))
        for kind, rel in CROSSFORMAT.items() if "crossformat" in stages and cross_script.is_file() else ():
            dest = cfg.out_root / "_crossformat" / f"{fx.slug}__{kind}.json"
            cmd, source = crossformat_command(cfg, out / CANONICAL, out / rel, dest), (out / CANONICAL, out / rel, cross_script)
            steps.append(Step("crossformat", fx.slug, f"crossformat-{kind}", cmd, source, (dest,), dest, True))
    return steps


def is_fresh(step: Step, stamp: dict | None) -> bool:
    if stamp is None or tuple(stamp.get("command") or ()) != step.command:
        return False
    if not all(p.exists() for p in step.inputs + step.outputs):
        return False
    return min(p.stat().st_mtime for p in step.outputs) >= max(p.stat().st_mtime for p in step.inputs)


def remove_inside(path: Path, out_root: Path) -> None:
    root, target = out_root.resolve(), path.resolve()
    if root not in target.parents:
        raise MatrixError(f"refusing to delete {target}: not inside out-root {root}")
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    elif path.exists() or path.is_symlink():
        path.unlink()


def wrapped_command(step: Step, cfg: Config) -> tuple[str, ...]:
    if not (step.gpu and cfg.gpu_wrapper):
        return step.command
    return cfg.gpu_wrapper + (("--heavy",) if step.heavy else ()) + ("--",) + step.command


def run_steps(steps: list[Step], cfg: Config, runner: Runner, force: bool, echo: Callable = print) -> list[dict]:
    results = []
    for step in steps:
        log = cfg.out_root / "_logs" / step.slug / f"{step.name}.log"
        stamp = read_json(log.with_suffix(".json"))
        if step.lod and lods_not_required(cfg.out_root / step.slug, step.inputs[0]):
            status, code = "not-required", None
        elif any(not p.exists() for p in step.inputs):
            status, code = "missing-input", None
        elif not force and is_fresh(step, stamp):
            status, code = "fresh", stamp.get("exitCode")
        else:
            if step.clean is not None:
                remove_inside(step.clean, cfg.out_root)
            for folder in {log.parent, *(p.parent for p in step.outputs)}:
                folder.mkdir(parents=True, exist_ok=True)
            started = time.monotonic()
            code = runner(wrapped_command(step, cfg), log)
            stamp = {"command": list(step.command), "exitCode": code, "seconds": round(time.monotonic() - started, 1)}
            log.with_suffix(".json").write_text(json.dumps(stamp, indent=2), encoding="utf-8")
            status = "ran"
        results.append({"stage": step.stage, "slug": step.slug, "name": step.name, "status": status, "exitCode": code})
        echo(f"[{status:<13}] {step.slug} {step.name} exit={code}")
    return results


def subprocess_runner(repo_root: Path) -> Runner:
    def run(command: tuple[str, ...], log: Path) -> int:
        with log.open("wb") as sink:
            try:
                return subprocess.run(command, cwd=repo_root, stdout=sink, stderr=subprocess.STDOUT, check=False).returncode
            except OSError as err:
                sink.write(f"failed to start {command[0]}: {err}\n".encode("utf-8"))
                return 127

    return run


def parse_args(argv: Iterable[str] | None) -> argparse.Namespace:
    ap = argparse.ArgumentParser(description="Export, verify, audit and summarize the production fixture matrix.")
    ap.add_argument("--stage", help=f"comma list of {','.join(STAGES)}; default all")
    ap.add_argument("--only", help="comma list of fixture ids or slugs, e.g. 01,11")
    ap.add_argument("--manifest", default=MANIFEST)
    ap.add_argument("--exe", default="target/release/three2asset.exe")
    ap.add_argument("--out-root", default="out/production")
    ap.add_argument("--blender", default=shutil.which("blender") or BLENDER)
    ap.add_argument("--no-ao", action="store_true", help="export without baked ambient occlusion")
    ap.add_argument("--res", type=int, choices=RESOLUTIONS, help="override every fixture's manifest resolution")
    ap.add_argument("--force", action="store_true", help="rerun steps whose outputs are already up to date")
    ap.add_argument("--gpu-wrapper", default="", help="command prefix for GPU steps, called as <prefix> [--heavy] -- <command>")
    ap.add_argument("--summary-json", help="summary path; default <out-root>/production-summary.json")
    return ap.parse_args(argv)


def main(argv: Iterable[str] | None = None, runner: Runner | None = None, echo: Callable = print) -> int:
    args, repo_root = parse_args(argv), REPO_ROOT
    try:
        manifest = read_json(repo_root / args.manifest)
        if manifest is None:
            raise MatrixError(f"cannot read manifest {args.manifest}")
        fixtures = select_fixtures(parse_manifest(manifest, repo_root), args.only)
        stages = select_stages(args.stage)
        wrapper, capture = tuple(shlex.split(args.gpu_wrapper)), manifest_capture_res(manifest)
        cfg = Config(repo_root, repo_root / args.out_root, args.exe, args.blender, capture, not args.no_ao, args.res, wrapper)
        steps = plan_steps(fixtures, stages, cfg)
        if "crossformat" in stages and not (repo_root / CROSSFORMAT_SCRIPT).is_file():
            echo(f"[skipped      ] crossformat: {CROSSFORMAT_SCRIPT} does not exist")
        results = run_steps(steps, cfg, runner or subprocess_runner(repo_root), args.force, echo)
    except MatrixError as err:
        echo(f"error: {err}")
        return 2
    if "summary" not in stages:
        return 1 if any(r["exitCode"] != 0 and r["status"] != "not-required" for r in results) else 0
    summary = summarize(fixtures, cfg.out_root, cfg.capture_res)
    target = repo_root / (args.summary_json or cfg.out_root / "production-summary.json")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    echo(render_table(summary))
    echo(f"summary: {target.as_posix()}")
    return 0 if summary["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
