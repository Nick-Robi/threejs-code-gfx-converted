#!/usr/bin/env python3
from __future__ import annotations

import json
import math
import struct
from pathlib import Path
from typing import Iterable, Protocol

CANONICAL, USDZ = "canonical/asset.glb", "presets/usdz/asset.usdz"
CONVERT_SUMMARY = "convert-summary.json"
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
LOD_STATES = ("required", "not-required", "unknown")
CAMERAS = {
    "ortho-front", "ortho-back", "ortho-left", "ortho-right", "ortho-top", "ortho-bottom",
    *(f"persp-{angle:03d}" for angle in range(0, 360, 45)),
}
VIEW_LIMITS = (
    ("flip-mean", "flipMean", "flipMeanMax", False),
    ("silhouette-iou", "silhouetteIoU", "silhouetteIoUMin", True),
    ("albedo-delta-e00-mean", "albedoDeltaE00Mean", "albedoDeltaE00MeanMax", False),
    ("albedo-delta-e00-p95", "albedoDeltaE00P95", "albedoDeltaE00P95Max", False),
    ("ssim", "ssim", "ssimMin", True),
    ("world-normal-error-mean", "worldNormalErrorMeanDeg", "worldNormalErrorMeanDegMax", False),
    ("world-normal-error-p95", "worldNormalErrorP95Deg", "worldNormalErrorP95DegMax", False),
)


class FixtureRow(Protocol):
    slug: str
    res: int


def read_json(path: Path) -> dict | None:
    try:
        doc = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return None
    return doc if isinstance(doc, dict) else None


def audit_report(out_root: Path, slug: str, kind: str) -> Path:
    return out_root / "_preset-audits" / f"{slug}__{kind}.json"


def parity_report(asset_dir: Path, target: str) -> Path:
    if target == "canonical":
        return asset_dir / "parity-report.json"
    return asset_dir / "qa-verify" / target / "parity-report.json"


def lod_requirement(asset_dir: Path) -> dict:
    doc = read_json(asset_dir / CONVERT_SUMMARY) or {}
    required, triangles = doc.get("lodsRequired"), doc.get("lodTriangleCount")
    if isinstance(triangles, bool) or not isinstance(triangles, int) or triangles < 0:
        triangles = None
    if not isinstance(required, bool) or triangles is None:
        return {"status": "unknown", "triangles": triangles}
    return {"status": "required" if required else "not-required", "triangles": triangles}


def lods_not_required(asset_dir: Path, lod_file: Path) -> bool:
    return not lod_file.exists() and lod_requirement(asset_dir)["status"] == "not-required"


def stamp_capture_res(stamp: dict) -> str | None:
    if not isinstance(stamp.get("command"), list):
        return None
    command = [str(word) for word in stamp["command"]]
    return command[command.index("--capture-res") + 1] if "--capture-res" in command[:-1] else None


def valid_camera_set(report: dict) -> bool:
    rows = report.get("views")
    count = report.get("viewCount", len(CAMERAS))
    return (
        isinstance(rows, list) and len(rows) == len(CAMERAS)
        and type(count) is int and count == len(rows)
        and all(isinstance(row, dict) and isinstance(row.get("view"), str) for row in rows)
        and {row["view"] for row in rows} == CAMERAS
    )


def failed_views(report: dict) -> list[dict]:
    limits = report["thresholds"] if isinstance(report.get("thresholds"), dict) else {}
    found: dict[str, set[str]] = {}
    for view in report["views"] if isinstance(report.get("views"), list) else ():
        if not isinstance(view, dict):
            continue
        for check, key, limit_key, higher_is_better in VIEW_LIMITS:
            value, limit = view.get(key), limits.get(limit_key)
            numeric = all(type(x) is int or (type(x) is float and math.isfinite(x)) for x in (value, limit))
            if not (numeric and (value >= limit if higher_is_better else value < limit)):
                found.setdefault(str(view.get("view")), set()).add(check)
    failures = report.get("failedViews", [])
    for listed in failures if isinstance(failures, list) else [None]:
        if not isinstance(listed, dict) or not isinstance(listed.get("failures"), list):
            found.setdefault("unknown", set()).add("invalid-failed-view")
            continue
        checks = {str(f.get("check")) if isinstance(f, dict) else "invalid-failure" for f in listed["failures"]}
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


def summarize_fixture(fx: FixtureRow, out_root: Path, capture_res: int | None = None) -> dict:
    out = out_root / fx.slug
    problems: list[str] = []
    stats = glb_stats(out / CANONICAL)
    sizes = {name: size_mb(out / rel) for name, rel in {"canonical": CANONICAL, "web": PRESETS["web"], **LODS, "usdz": USDZ}.items()}
    lods = lod_requirement(out)
    if lods["status"] == "unknown":
        problems.append(f"lods: {CONVERT_SUMMARY} does not state lodsRequired with its lodTriangleCount")
    waived = {name for name, rel in LODS.items() if lods["status"] == "not-required" and not (out / rel).exists()}
    required = {"canonical": CANONICAL, "usdz": USDZ, **PRESETS, **LODS}
    problems += [f"{name}: file missing" for name, rel in required.items() if name not in waived and not (out / rel).is_file()]
    if stats is None and sizes["canonical"] is not None:
        problems.append("canonical: unreadable GLB")
    parity: dict[str, dict | None] = {}
    for target in GLBS:
        report = None if target in waived else read_json(parity_report(out, target))
        if report is None:
            parity[target] = None
            problems += [] if target in waived else [f"{target}: parity report missing"]
            continue
        views = failed_views(report)
        complete = valid_camera_set(report)
        passed = complete and not views and report.get("passed") is True
        parity[target] = {"passed": passed, "profile": report.get("gateProfile"), "failedViews": views}
        if views or report.get("passed") is not True:
            problems.append(f"{target}: parity gate failed, {len(views)} failed views")
        elif not complete:
            problems.append(f"{target}: expected exactly one view per camera and matching viewCount ({len(CAMERAS)})")
    blender: dict[str, dict | None] = {}
    for kind in GLBS:
        audit = None if kind in waived else read_json(audit_report(out_root, fx.slug, kind))
        if audit is None:
            blender[kind] = None
            problems += [] if kind in waived else [f"{kind}: Blender audit missing"]
            continue
        errors, warnings = len(audit.get("errors") or []), len(audit.get("warnings") or [])
        blender[kind] = {"pass": audit.get("pass") is True, "errors": errors, "warnings": warnings}
        if errors or audit.get("pass") is not True:
            problems.append(f"{kind}: Blender audit failed, {errors} errors")
    captures = ["export", *(f"verify-{target}" for target in GLBS if target != "canonical" and target not in waived)]
    audits = [f"audit-{target}" for target in GLBS if target not in waived]
    for name in (*captures, *audits, *(f"crossformat-{kind}" for kind in CROSSFORMAT)):
        path = out_root / "_logs" / fx.slug / f"{name}.json"
        if not path.exists():
            continue
        stamp = read_json(path) or {}
        if type(stamp.get("exitCode")) is not int or stamp["exitCode"] != 0:
            problems.append(f"{name}: exit code {stamp.get('exitCode')}")
    for name in captures:
        stamp = read_json(out_root / "_logs" / fx.slug / f"{name}.json")
        if capture_res is not None and stamp is not None and stamp_capture_res(stamp) != str(capture_res):
            problems.append(f"{name}: captured at {stamp_capture_res(stamp)}, the matrix requires {capture_res}")
    return {"slug": fx.slug, "res": fx.res, **(stats or {"triangles": None, "drawCalls": None}),
            "lods": lods, "sizesMb": sizes, "parity": parity, "blender": blender, "problems": problems}


def failed_step(step: dict) -> bool:
    return step["status"] != "not-required" and (type(step["exitCode"]) is not int or step["exitCode"] != 0)


def summarize(fixtures: Iterable[FixtureRow], out_root: Path, capture_res: int | None = None,
              results: Iterable[dict] = ()) -> dict:
    rows = [summarize_fixture(fx, out_root, capture_res) for fx in fixtures]
    by_slug = {row["slug"]: row for row in rows}
    for step in results:
        if not failed_step(step):
            continue
        row = by_slug[step["slug"]]
        row.setdefault("failedSteps", []).append(step)
        status = step["status"] if step["exitCode"] is None else f"exit code {step['exitCode']}"
        problem = f"{step['name']}: {status}"
        target = step["name"].partition("-")[2]
        if problem not in row["problems"] and f"{target}: file missing" not in row["problems"]:
            row["problems"].append(problem)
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
    totals["lods"] = {state: sum(row["lods"]["status"] == state for row in rows) for state in LOD_STATES}
    totals["problems"] = sum(len(row["problems"]) for row in rows)
    ok = bool(rows) and not totals["problems"]
    return {"outRoot": out_root.as_posix(), "captureRes": capture_res, "ok": ok, "totals": totals, "fixtures": rows}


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
        lines.append(f"    lods {row['lods']['status']} ({cell(row['lods']['triangles'])} triangles at export)")
        lines += [f"    PROBLEM {p}" for p in row["problems"]]
    totals = summary["totals"]
    lines.append(f"{'OK' if summary['ok'] else 'FAIL'}: {totals['fixtures']} fixtures, {totals['problems']} problems, failed views {totals['failedViews']}")
    return "\n".join(lines)
