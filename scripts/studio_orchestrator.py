#!/usr/bin/env python3
from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import re
import sys
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import grading_rubric as gr

SCHEMA_VERSION = "1.0.0"
GIT_SHA_RE = re.compile(r"^[0-9a-fA-F]{7,40}$")
VALID_VERDICTS = frozenset({"PASS", "FAIL", "HOLD"})
DEPRECATED_GEMINI_RE = re.compile(r"^(?:gemini-2\.5-|gemini-2\.0-|gemini-1\.)", re.IGNORECASE)
DEPRECATED_MODEL_IDS = frozenset({"o3", "o4-mini", "grok-3", "grok-code-fast-1"})
VALID_CAPABILITY_TIERS = frozenset({"frontier_reasoning", "frontier_coding", "frontier_multimodal", "balanced_workhorse", "fast_throughput"})
VALID_THINKING_LEVELS = frozenset({"low", "medium", "high", "xhigh"})
VALID_PROVIDER_POLICIES = frozenset({"gemini_first_adaptive"})
GRADER_ONLY_GLOBS = ("studio/done_contract.json", "product/evidence/**/*.grade.json", "product/evidence/deliverables/**")

POD_DEFINITIONS: dict[str, tuple[str, tuple[str, ...]]] = {
    "direction_governance": ("Pod 1 · Direction & Governance", ("production_orchestrator", "technical_director")),
    "core_compilers": ("Pod 2 · Direct Translation Compilers", ("sandbox_runtime_engineer", "geometry_skeleton_engineer", "shader_baker_engineer", "engine_export_engineer")),
    "app_runtime_ui": ("Pod 3 · Full-Stack Runtime & UI", ("backend_infra_engineer", "frontend_ui_engineer")),
    "quality_security_ci": ("Pod 4 · Visual QA, Security & CI", ("qa_lead", "security_ci_engineer")),
}
DEFAULT_REVIEWERS: dict[str, tuple[str, ...]] = {
    "production_orchestrator": ("technical_director", "qa_lead"),
    "technical_director": ("qa_lead", "production_orchestrator"),
    "sandbox_runtime_engineer": ("qa_lead", "security_ci_engineer"),
    "backend_infra_engineer": ("security_ci_engineer", "qa_lead"),
    "qa_lead": ("technical_director",),
}
ROLE_KEYWORDS: dict[str, tuple[str, ...]] = {
    "production_orchestrator": ("orchestrate", "delegate", "wave", "triage", "handoff", "done_contract"),
    "technical_director": ("architecture", "ir", "assetir", "skeletonir", "claymeshir", "materialbakeir", "scope", "m0"),
    "sandbox_runtime_engineer": ("sandbox", "esbuild", "esm.sh", "importmap", "r3f", "iframe", "intercept", "suspense", "headless"),
    "geometry_skeleton_engineer": ("skeleton", "clay", "mesh", "manifold", "mikktspace", "xatlas", "displacement", "winding", "csg"),
    "shader_baker_engineer": ("bake", "baker", "tsl", "webgpu", "shadermaterial", "onbeforecompile", "mrt", "jfa", "dilation", "ao"),
    "engine_export_engineer": ("export", "ue5", "unreal", "unity", "gltfast", "godot", "roblox", "fbx", "usdz", "blender", "gltfpack"),
    "backend_infra_engineer": ("api", "fastify", "worker", "queue", "sqlite", "docker", "playwright", "chromium", "sse", "job"),
    "frontend_ui_engineer": ("ui", "web", "monaco", "viewport", "inspector", "diff", "slider", "react", "next", "vite"),
    "qa_lead": ("qa", "grade", "flip", "iou", "ciede2000", "ssim", "parity", "turntable", "audit", "verify"),
    "security_ci_engineer": ("security", "ssrf", "route", "ci", "workflow", "lint", "comment_rules", "anti_slop", "guard"),
}
GLOBAL_SKILLS_FOR_ROLE: dict[str, tuple[str, ...]] = {
    "geometry_skeleton_engineer": ("meshoptimizer", "blender-retopology-uv", "blender-asset-qa", "gamedev-pipeline-router"),
    "shader_baker_engineer": ("blender-pbr-materials", "blender-texture-baking", "gamedev-pipeline-router"),
    "engine_export_engineer": ("meshoptimizer", "blender-export-pipelines", "blender-asset-qa", "gamedev-pipeline-router"),
    "qa_lead": ("blender-asset-qa", "meshoptimizer", "gamedev-pipeline-router"),
    "frontend_ui_engineer": ("gemini-frontend-design",),
}


@dataclass(frozen=True)
class AgentRecord:
    role_id: str
    description: str
    pod_id: str
    pod_label: str
    model: str
    capability_tier: str
    thinking_level: str
    read_only: bool
    skills: tuple[str, ...]
    tools: tuple[str, ...]
    write_globs: tuple[str, ...]
    mcp: tuple[str, ...]
    independent_reviewers: tuple[str, ...]


def pod_for_role(role_id: str) -> tuple[str, str]:
    for pod_id, (label, roles) in POD_DEFINITIONS.items():
        if role_id in roles:
            return pod_id, label
    return "unassigned", "Unassigned Pod"


def parse_frontmatter(text: str) -> tuple[dict[str, Any], str] | None:
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return None
    end_idx = next((idx for idx in range(1, len(lines)) if lines[idx].strip() == "---"), -1)
    if end_idx < 0:
        return None
    data: dict[str, Any] = {}
    list_key: str | None = None
    for raw in lines[1:end_idx]:
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if stripped.startswith("- ") and list_key is not None:
            data.setdefault(list_key, []).append(stripped[2:].strip().strip("'\""))
            continue
        list_key = None
        if ":" not in raw:
            continue
        key, val = raw.split(":", 1)
        k, v = key.strip(), val.strip()
        if v == "":
            data[k], list_key = [], k
        elif v == "[]":
            data[k] = []
        elif v.startswith("[") and v.endswith("]"):
            inner = v[1:-1].strip()
            data[k] = [p.strip().strip("'\"") for p in inner.split(",") if p.strip()] if inner else []
        else:
            data[k] = v.strip("'\"")
    return data, "\n".join(lines[end_idx + 1 :])


def load_studio_agents(root: Path) -> dict[str, AgentRecord]:
    agents_dir = root / ".gemini/agents"
    profiles = sorted(agents_dir.glob("*.md")) if agents_dir.is_dir() else []
    records: dict[str, AgentRecord] = {}
    for prof in profiles:
        parsed = parse_frontmatter(prof.read_text(encoding="utf-8"))
        if parsed is None:
            continue
        data, _ = parsed
        role_id = str(data.get("name") or prof.stem).strip()
        pod_id, pod_label = pod_for_role(role_id)
        records[role_id] = AgentRecord(
            role_id=role_id, description=str(data.get("description", "")).strip(),
            pod_id=pod_id, pod_label=pod_label, model=str(data.get("model", "")).strip(),
            capability_tier=str(data.get("capability_tier", "")).strip(),
            thinking_level=str(data.get("thinking_level", "")).strip(),
            read_only=str(data.get("read_only", "false")).strip().lower() == "true",
            skills=tuple(str(s).strip() for s in (data.get("skills") or []) if str(s).strip()),
            tools=tuple(str(t).strip() for t in (data.get("tools") or []) if str(t).strip()),
            write_globs=tuple(str(g).strip() for g in (data.get("write_globs") or []) if str(g).strip()),
            mcp=tuple(str(m).strip() for m in (data.get("mcp") or []) if str(m).strip()),
            independent_reviewers=DEFAULT_REVIEWERS.get(role_id, ("qa_lead",)),
        )
    return records


def _glob_tokens(pattern: str) -> list[str]:
    path = re.sub(r"^(?:\./)+", "", pattern.strip().replace("\\", "/"))
    tokens: list[str] = []
    for token in re.findall(r"\*\*/|\*\*|.", path):
        if token == "**/":
            tokens.extend(("**/", "**", "/"))
        else:
            tokens.append(token)
    return tokens


def globs_overlap(glob_a: str, glob_b: str) -> bool:
    a, b = _glob_tokens(glob_a), _glob_tokens(glob_b)
    if not a or not b:
        return False
    pending = [(0, 0, False)]
    visited: set[tuple[int, int, bool]] = set()
    while pending:
        state = pending.pop()
        if state in visited:
            continue
        visited.add(state)
        i, j, in_segment = state
        if i == len(a) and j == len(b):
            if in_segment:
                return True
            continue
        left = a[i] if i < len(a) else None
        right = b[j] if j < len(b) else None
        if left == "**/":
            pending.extend(((i + 1, j, in_segment), (i + 3, j, in_segment)))
            continue
        if right == "**/":
            pending.extend(((i, j + 1, in_segment), (i, j + 3, in_segment)))
            continue
        if left in ("*", "**"):
            pending.append((i + 1, j, in_segment))
        if right in ("*", "**"):
            pending.append((i, j + 1, in_segment))
        if left is None or right is None:
            continue
        ni = i if left in ("*", "**") else i + 1
        nj = j if right in ("*", "**") else j + 1
        if in_segment and left in ("/", "**") and right in ("/", "**"):
            pending.append((ni, nj, False))
        if left != "/" and right != "/" and (
            left == right or left in ("*", "**", "?") or right in ("*", "**", "?")
        ):
            pending.append((ni, nj, True))
    return False


def find_write_conflicts(agents: dict[str, AgentRecord], roles: list[str]) -> list[dict[str, Any]]:
    conflicts: list[dict[str, Any]] = []
    writers = [r for r in roles if r in agents and not agents[r].read_only]
    for i, role_a in enumerate(writers):
        for role_b in writers[i + 1 :]:
            overlaps = [{"glob_a": ga, "glob_b": gb} for ga in agents[role_a].write_globs for gb in agents[role_b].write_globs if globs_overlap(ga, gb)]
            if overlaps:
                conflicts.append({"role_a": role_a, "role_b": role_b, "overlaps": overlaps})
    return conflicts


def route_prompt(agents: dict[str, AgentRecord], prompt: str) -> dict[str, Any]:
    low = prompt.lower()
    scores = sorted(((sum(1 for kw in ROLE_KEYWORDS.get(r, ()) if kw in low), r) for r in agents), key=lambda x: (-x[0], x[1]))
    matched = [r for cnt, r in scores if cnt > 0]
    primary = matched[0] if matched else "production_orchestrator"
    rec = agents.get(primary)
    return {
        "schema_version": SCHEMA_VERSION, "primary_role": primary, "matched_roles": matched or [primary],
        "reviewers": list(rec.independent_reviewers) if rec else ["qa_lead"],
        "write_globs": list(rec.write_globs) if rec else [], "global_skills": list(GLOBAL_SKILLS_FOR_ROLE.get(primary, ())),
    }


def build_brief(root: Path, agents: dict[str, AgentRecord], role_id: str, task: str, node_id: str | None) -> dict[str, Any]:
    if role_id not in agents:
        raise ValueError(f"Unknown role '{role_id}'")
    rec = agents[role_id]
    node_info: dict[str, Any] | None = None
    contract_path = root / "studio/done_contract.json"
    if node_id and contract_path.is_file():
        node_info = (json.loads(contract_path.read_text(encoding="utf-8")).get("nodes") or {}).get(node_id)
    return {
        "schema_version": SCHEMA_VERSION, "role": role_id, "task": task, "done_node": node_id,
        "what_done_means": (node_info or {}).get("what_done_means"), "write_globs": list(rec.write_globs),
        "independent_reviewers": list(rec.independent_reviewers),
        "global_skills": list(GLOBAL_SKILLS_FOR_ROLE.get(role_id, ("gamedev-pipeline-router",))),
        "oracles": ["python scripts/check_repository.py", "python tools/rehab/anti_slop_lint.py --repo .", "node scripts/comment_rules.ts --strict"],
    }


def validate_handoff_payload(
    root: Path, payload: Any, *, require_pass: bool = False, require_grading: bool = False,
    pass_threshold: float | None = None, allow_single_family: bool = True, expected_reviewer_model: str | None = None,
) -> dict[str, Any]:
    if not isinstance(payload, dict):
        return {"schema_version": SCHEMA_VERSION, "valid": False, "verdict": None, "errors": ["Handoff payload must be a JSON object"]}
    norm = dict(payload)
    for src, dst in (("task_id", "handoff_id"), ("author_role", "from_role"), ("reviewer_role", "to_role"), ("checks", "checks_run")):
        if dst not in norm and src in norm:
            norm[dst] = norm[src]
    valid_roles, errors = set(load_studio_agents(root)), []
    for key in ("handoff_id", "from_role", "to_role", "commit_sha", "artifacts", "checks_run", "verdict"):
        if key not in norm:
            errors.append(f"Missing required field '{key}'")
    from_role, to_role = norm.get("from_role"), norm.get("to_role")
    if not isinstance(from_role, str) or from_role not in valid_roles:
        errors.append(f"from_role '{from_role}' is not a registered studio agent")
    if not isinstance(to_role, str) or (to_role not in valid_roles and to_role != "owner"):
        errors.append(f"to_role '{to_role}' is not a registered studio agent or 'owner'")
    if isinstance(from_role, str) and from_role == to_role:
        errors.append(f"Self-certification forbidden: from_role and to_role cannot both be '{from_role}'")
    commit_sha, verdict = norm.get("commit_sha"), norm.get("verdict")
    if not isinstance(commit_sha, str) or not GIT_SHA_RE.match(commit_sha.strip()):
        errors.append(f"commit_sha must be a 7-40 char hex Git SHA (got {commit_sha!r})")
    if verdict not in VALID_VERDICTS:
        errors.append(f"verdict must be one of {sorted(VALID_VERDICTS)} (got {verdict!r})")
    if require_pass and verdict != "PASS":
        errors.append(f"Expected PASS verdict, got {verdict!r}")
    artifacts = norm.get("artifacts")
    artifact_list = [a.strip() for a in artifacts] if isinstance(artifacts, list) and all(isinstance(a, str) and a.strip() for a in artifacts) else []
    if not isinstance(artifacts, list) or len(artifact_list) != len(artifacts) or (verdict == "PASS" and not artifact_list):
        errors.append("artifacts must be a non-empty list of valid path strings for PASS")
    checks = norm.get("checks_run")
    if not isinstance(checks, list) or not checks:
        errors.append("checks_run must be a non-empty list")
    else:
        for idx, chk in enumerate(checks):
            if not isinstance(chk, dict) or not isinstance(chk.get("command"), str) or not chk["command"].strip():
                errors.append(f"checks_run[{idx}].command must be a non-empty string")
            elif not isinstance(chk.get("exit_code"), int) or isinstance(chk.get("exit_code"), bool):
                errors.append(f"checks_run[{idx}].exit_code must be an integer")
            elif verdict == "PASS" and chk["exit_code"] != 0:
                errors.append(f"verdict PASS rejected: checks_run[{idx}] exited with {chk['exit_code']}")
    gp = norm.get("grading_report")
    if gp is None and isinstance(norm.get("grading_report_path"), str):
        path = (root / norm["grading_report_path"].strip()).resolve()
        if not path.is_file():
            errors.append(f"grading_report_path not found: '{norm['grading_report_path']}'")
        else:
            gp = json.loads(path.read_text(encoding="utf-8"))
    if verdict == "PASS" and require_grading and gp is None:
        errors.append("verdict PASS rejected: grading_report is required")
    geval: dict[str, Any] | None = None
    if gp is not None:
        geval = gr.evaluate_grading_report(gp, pass_threshold=pass_threshold, require_cross_family=not allow_single_family, allow_single_family=allow_single_family, expected_reviewer_model=expected_reviewer_model)
        if not geval.get("valid") or (verdict == "PASS" and geval.get("verdict") != "PASS"):
            errors.extend(geval.get("errors") or [f"grading_report verdict {geval.get('verdict')} blocks PASS"])
        errors.extend(gr.validate_grading_binding(gp, expected_author_role=from_role if isinstance(from_role, str) else None, expected_artifacts=artifact_list, expected_commit_sha=commit_sha if isinstance(commit_sha, str) else None, expected_reviewer_model=expected_reviewer_model))
    return {"schema_version": SCHEMA_VERSION, "valid": not errors, "verdict": verdict, "grading_evaluation": geval, "errors": errors}


def audit_roster(root: Path) -> dict[str, Any]:
    agents, errors, catalog_roles = load_studio_agents(root), [], set()
    if not agents:
        errors.append("No studio agents found under .gemini/agents/")
    cat_path = root / "studio/model_catalog.json"
    if not cat_path.is_file():
        errors.append("Missing studio/model_catalog.json")
    else:
        for prof in (json.loads(cat_path.read_text(encoding="utf-8")).get("task_profiles") or {}).values():
            catalog_roles.update(prof.get("roles") or [])
    for role_id, rec in sorted(agents.items()):
        if rec.pod_id == "unassigned":
            errors.append(f"Role '{role_id}' is not assigned to any pod in POD_DEFINITIONS")
        if catalog_roles and role_id not in catalog_roles:
            errors.append(f"Role '{role_id}' missing from studio/model_catalog.json task_profiles")
        if not rec.read_only and role_id != "production_orchestrator":
            for glob in rec.write_globs:
                for guarded in GRADER_ONLY_GLOBS:
                    if globs_overlap(glob, guarded):
                        errors.append(f"Role '{role_id}' write_glob '{glob}' overlaps grader-only '{guarded}'")
    return {"schema_version": SCHEMA_VERSION, "valid": not errors, "role_count": len(agents), "errors": errors}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="studio_orchestrator.py")
    parser.add_argument("--project-root", type=Path, default=REPO_ROOT)
    sub = parser.add_subparsers(dest="cmd", required=True)
    p_route = sub.add_parser("route"); p_route.add_argument("--prompt", required=True); p_route.add_argument("--format", choices=("json", "markdown"), default="json")
    p_wave = sub.add_parser("check-wave"); p_wave.add_argument("--roles", nargs="+", required=True); p_wave.add_argument("--format", choices=("json", "markdown"), default="json")
    p_brief = sub.add_parser("build-brief"); p_brief.add_argument("--role", required=True); p_brief.add_argument("--task", required=True); p_brief.add_argument("--node", default=None); p_brief.add_argument("--format", choices=("json", "markdown"), default="markdown")
    p_val = sub.add_parser("validate-handoff"); p_val.add_argument("--file", type=Path, required=True); p_val.add_argument("--require-grading", action="store_true"); p_val.add_argument("--pass-threshold", type=float, default=9.0)
    p_aud = sub.add_parser("audit-roster"); p_aud.add_argument("--format", choices=("json", "markdown"), default="json")
    args = parser.parse_args(argv)
    root = args.project_root.resolve()
    agents = load_studio_agents(root)
    if args.cmd == "route":
        res = route_prompt(agents, args.prompt)
    elif args.cmd == "check-wave":
        missing, conflicts = [r for r in args.roles if r not in agents], find_write_conflicts(agents, args.roles)
        res = {"schema_version": SCHEMA_VERSION, "valid": not missing and not conflicts, "missing_roles": missing, "conflicts": conflicts}
    elif args.cmd == "build-brief":
        res = build_brief(root, agents, args.role, args.task, args.node)
    elif args.cmd == "validate-handoff":
        res = validate_handoff_payload(root, json.loads((args.file if args.file.is_absolute() else root / args.file).read_text(encoding="utf-8")), require_grading=args.require_grading, pass_threshold=args.pass_threshold)
    else:
        res = audit_roster(root)
    print(json.dumps(res, indent=2))
    return 0 if res.get("valid", True) else 1


if __name__ == "__main__":
    raise SystemExit(main())
