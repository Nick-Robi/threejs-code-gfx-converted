#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import shlex
import shutil
import struct
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable

REPO_ROOT = Path(__file__).resolve().parents[1]
MANIFEST = "product/fixtures/production_manifest.json"
AUDIT_SCRIPT = "product/workers/blender/asset_audit.py"
CROSSFORMAT_SCRIPT = "product/workers/blender/cross_format_audit.py"
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.3\blender.exe"
STAGES = ("export", "verify", "audit", "crossformat", "summary")
RESOLUTIONS = (1024, 2048, 4096, 8192)
CONVERT_TARGETS = "canonical-glb,ue5,unity,godot,roblox,web,r3f,usdz"
CANONICAL, USDZ = "canonical/asset.glb", "presets/usdz/asset.usdz"
CROSSFORMAT = {"unity-fbx": "presets/unity/asset_unity.fbx", "ue5-fbx": "presets/ue5/asset_ue5.fbx",
               "ue5-usd": "presets/ue5/asset_ue5.usd", "usdz": USDZ}
PRESETS = {
    "web": "presets/web/asset_web.glb",
    "r3f": "presets/r3f/asset_r3f.glb",
    "unity": "presets/unity/asset_unity_gltfast.glb",
    "godot": "presets/godot/asset_godot.glb",
    "ue5": "presets/ue5/asset_ue5_interchange.glb",
    "roblox": "presets/roblox/asset_roblox_opt.glb",
}
LODS = {"lod1": "presets/lods/asset_lod1.glb", "lod2": "presets/lods/asset_lod2.glb"}
GLBS = {"canonical": CANONICAL, **PRESETS, **LODS}
VIEW_LIMITS = (
    ("flip-mean", "flipMean", "flipMeanMax", False),
    ("silhouette-iou", "silhouetteIoU", "silhouetteIoUMin", True),
    ("albedo-delta-e00-mean", "albedoDeltaE00Mean", "albedoDeltaE00MeanMax", False),
    ("albedo-delta-e00-p95", "albedoDeltaE00P95", "albedoDeltaE00P95Max", False),
    ("ssim", "ssim", "ssimMin", True),
    ("world-normal-error-mean", "worldNormalErrorMeanDeg", "worldNormalErrorMeanDegMax", False),
    ("world-normal-error-p95", "worldNormalErrorP95Deg", "worldNormalErrorP95DegMax", False),
)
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


def audit_report(out_root: Path, slug: str, kind: str) -> Path:
    return out_root / "_preset-audits" / f"{slug}__{kind}.json"


def parity_report(asset_dir: Path, target: str) -> Path:
    if target == "canonical":
        return asset_dir / "parity-report.json"
    return asset_dir / "qa-verify" / target / "parity-report.json"


def crossformat_command(cfg: Config, canonical: Path, candidate: Path, report: Path) -> tuple[str, ...]:
    files = ("--canonical", canonical.as_posix(), "--candidate", candidate.as_posix(), "--out", report.as_posix())
    return (cfg.blender, "--background", "--python", CROSSFORMAT_SCRIPT, "--", *files)


def plan_steps(fixtures: list[Fixture], stages: list[str], cfg: Config) -> list[Step]:
    steps: list[Step] = []
    exe = cfg.repo_root / cfg.exe
    audit_script = cfg.repo_root / AUDIT_SCRIPT
    cross_script = cfg.repo_root / CROSSFORMAT_SCRIPT
    for fx in fixtures:
        out = cfg.out_root / fx.slug
        res = cfg.res or fx.res
        if "export" in stages:
            cmd = (cfg.exe, "convert", fx.path, "--out", out.as_posix(), "--res", str(res), "--ssaa", "2")
            cmd += ("--lods", "--targets", CONVERT_TARGETS) + (() if cfg.ao else ("--no-ao",))
            done = (out / CANONICAL, out / "manifest.json")
            source = (cfg.repo_root / fx.path, exe)
            steps.append(Step("export", fx.slug, "export", cmd, source, done, out, True, res >= 4096))
        for target, rel in {**PRESETS, **LODS}.items() if "verify" in stages else ():
            dest = out / "qa-verify" / target
            cmd = (cfg.exe, "verify-glb", (out / rel).as_posix(), "--ref-dir", (out / "qa-work/ref").as_posix())
            cmd += ("--out", dest.as_posix(), "--target", target, "--strict")
            report = (parity_report(out, target),)
            steps.append(Step("verify", fx.slug, f"verify-{target}", cmd, (out / rel, exe), report, dest, True))
        for kind, rel in GLBS.items() if "audit" in stages else ():
            dest = audit_report(cfg.out_root, fx.slug, kind)
            cmd = (cfg.blender, "--background", "--python", AUDIT_SCRIPT, "--", "--input", (out / rel).as_posix())
            overlap = "1.0" if kind in LODS else "0.01"
            cmd += ("--profile", "game", "--strict", "--max-uv-overlap", overlap, "--out", dest.as_posix())
            steps.append(Step("audit", fx.slug, f"audit-{kind}", cmd, (out / rel, audit_script), (dest,), dest))
        for kind, rel in CROSSFORMAT.items() if "crossformat" in stages and cross_script.is_file() else ():
            dest = cfg.out_root / "_crossformat" / f"{fx.slug}__{kind}.json"
            cmd, source = crossformat_command(cfg, out / CANONICAL, out / rel, dest), (out / CANONICAL, out / rel, cross_script)
            steps.append(Step("crossformat", fx.slug, f"crossformat-{kind}", cmd, source, (dest,), dest, True))
    return steps


def read_json(path: Path) -> dict | None:
    try:
        doc = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return None
    return doc if isinstance(doc, dict) else None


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
        if any(not p.exists() for p in step.inputs):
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


def failed_views(report: dict) -> list[dict]:
    limits = report.get("thresholds") or {}
    found: dict[str, set[str]] = {}
    for view in report.get("views") or []:
        for check, key, limit_key, higher_is_better in VIEW_LIMITS:
            value, limit = view.get(key), limits.get(limit_key)
            numeric = all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in (value, limit))
            if not (numeric and (value >= limit if higher_is_better else value < limit)):
                found.setdefault(str(view.get("view")), set()).add(check)
    for listed in report.get("failedViews") or []:
        checks = {str(f.get("check")) for f in listed.get("failures") or []}
        found.setdefault(str(listed.get("view")), set()).update(checks)
    return [{"view": view, "checks": sorted(checks)} for view, checks in found.items()]


def glb_stats(path: Path) -> dict | None:
    try:
        with path.open("rb") as fh:
            magic, _, _, chunk_len, chunk_type = struct.unpack("<IIIII", fh.read(20))
            if magic != 0x46546C67 or chunk_type != 0x4E4F534A:
                return None
            doc = json.loads(fh.read(chunk_len).decode("utf-8"))
        accessors, meshes = doc.get("accessors") or [], doc.get("meshes") or []
        triangles = 0
        for prim in (p for m in meshes for p in m.get("primitives") or []):
            index = prim.get("indices", (prim.get("attributes") or {}).get("POSITION"))
            triangles += accessors[index]["count"] // 3
        used = [n["mesh"] for n in doc.get("nodes") or [] if "mesh" in n]
        return {"triangles": triangles, "drawCalls": sum(len(meshes[i].get("primitives") or []) for i in used)}
    except (OSError, ValueError, struct.error, LookupError, TypeError, AttributeError):
        return None


def size_mb(path: Path) -> float | None:
    return round(path.stat().st_size / 1048576, 3) if path.is_file() else None


def summarize_fixture(fx: Fixture, out_root: Path) -> dict:
    out = out_root / fx.slug
    problems: list[str] = []
    stats = glb_stats(out / CANONICAL)
    sizes = {name: size_mb(out / rel) for name, rel in {"canonical": CANONICAL, "web": PRESETS["web"], **LODS, "usdz": USDZ}.items()}
    problems += [f"{name}: file missing" for name in ("canonical", "usdz") if sizes[name] is None]
    if stats is None and sizes["canonical"] is not None:
        problems.append("canonical: unreadable GLB")
    parity: dict[str, dict | None] = {}
    for target in GLBS:
        report = read_json(parity_report(out, target))
        if report is None:
            parity[target] = None
            problems.append(f"{target}: parity report missing")
            continue
        views = failed_views(report)
        parity[target] = {"passed": report.get("passed") is True, "profile": report.get("gateProfile"), "failedViews": views}
        if views or report.get("passed") is not True:
            problems.append(f"{target}: parity gate failed, {len(views)} failed views")
    blender: dict[str, dict | None] = {}
    for kind in GLBS:
        audit = read_json(audit_report(out_root, fx.slug, kind))
        if audit is None:
            blender[kind] = None
            problems.append(f"{kind}: Blender audit missing")
            continue
        errors, warnings = len(audit.get("errors") or []), len(audit.get("warnings") or [])
        blender[kind] = {"pass": audit.get("pass") is True, "errors": errors, "warnings": warnings}
        if errors or audit.get("pass") is not True:
            problems.append(f"{kind}: Blender audit failed, {errors} errors")
    for name in ("export", *(f"crossformat-{kind}" for kind in CROSSFORMAT)):
        stamp = read_json(out_root / "_logs" / fx.slug / f"{name}.json")
        if stamp is not None and stamp.get("exitCode") != 0:
            problems.append(f"{name}: exit code {stamp.get('exitCode')}")
    return {"slug": fx.slug, "res": fx.res, **(stats or {"triangles": None, "drawCalls": None}),
            "sizesMb": sizes, "parity": parity, "blender": blender, "problems": problems}


def summarize(fixtures: list[Fixture], out_root: Path) -> dict:
    rows = [summarize_fixture(fx, out_root) for fx in fixtures]
    groups = {"canonical": ("canonical",), "presets": tuple(PRESETS), "lods": tuple(LODS)}
    failed = {name: 0 for name in groups}
    by_check: dict[str, int] = {}
    for row in rows:
        for group, targets in groups.items():
            for view in (v for t in targets for v in (row["parity"][t] or {}).get("failedViews", ())):
                failed[group] += 1
                for check in view["checks"]:
                    by_check[check] = by_check.get(check, 0) + 1
    totals = {"fixtures": len(rows), "failedViews": failed, "failedViewChecks": by_check}
    totals["problems"] = sum(len(row["problems"]) for row in rows)
    return {"outRoot": out_root.as_posix(), "ok": bool(rows) and not totals["problems"], "totals": totals, "fixtures": rows}


def render_table(summary: dict) -> str:
    def cell(value: object) -> str:
        return "-" if value is None else f"{value:.2f}" if isinstance(value, float) else str(value)

    order = tuple(GLBS)
    lines = [f"{'asset':<40} {'tris':>8} {'dc':>4} {'canMB':>7} {'webMB':>7} {'lod1MB':>7} {'lod2MB':>7} {'usdzMB':>7}",
             f"    failed views and Blender errors/warnings, in order: {' '.join(order)}"]
    for row in summary["fixtures"]:
        sizes = row["sizesMb"]
        nums = [row["triangles"], row["drawCalls"], *(sizes[k] for k in ("canonical", "web", "lod1", "lod2", "usdz"))]
        lines.append(f"{row['slug']:<40} {cell(nums[0]):>8} {cell(nums[1]):>4} " + " ".join(f"{cell(n):>7}" for n in nums[2:]))
        views = [cell(None if row["parity"][t] is None else len(row["parity"][t]["failedViews"])) for t in order]
        audits = ["-" if row["blender"][k] is None else f"{row['blender'][k]['errors']}/{row['blender'][k]['warnings']}" for k in order]
        lines.append(f"    failed views {' '.join(views)} | blender E/W {' '.join(audits)}")
        lines += [f"    PROBLEM {p}" for p in row["problems"]]
    totals = summary["totals"]
    lines.append(f"{'OK' if summary['ok'] else 'FAIL'}: {totals['fixtures']} fixtures, {totals['problems']} problems, failed views {totals['failedViews']}")
    return "\n".join(lines)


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
        cfg = Config(repo_root, repo_root / args.out_root, args.exe, args.blender, not args.no_ao, args.res, tuple(shlex.split(args.gpu_wrapper)))
        steps = plan_steps(fixtures, stages, cfg)
        if "crossformat" in stages and not (repo_root / CROSSFORMAT_SCRIPT).is_file():
            echo(f"[skipped      ] crossformat: {CROSSFORMAT_SCRIPT} does not exist")
        results = run_steps(steps, cfg, runner or subprocess_runner(repo_root), args.force, echo)
    except MatrixError as err:
        echo(f"error: {err}")
        return 2
    if "summary" not in stages:
        return 1 if any(r["exitCode"] != 0 for r in results) else 0
    summary = summarize(fixtures, cfg.out_root)
    target = repo_root / (args.summary_json or cfg.out_root / "production-summary.json")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    echo(render_table(summary))
    echo(f"summary: {target.as_posix()}")
    return 0 if summary["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
