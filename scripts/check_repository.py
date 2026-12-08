#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts import done_contract as dc
from scripts import studio_orchestrator as so

SCHEMA_VERSION = "1.0.0"
MAX_GEMINI_LINES = 120
MAX_GEMINI_TOKENS = 1200
MAX_SHIM_LINES = 10
MAX_AGENT_TOKENS = 800


def estimate_tokens(text: str) -> int:
    return max(1, (len(text) + 3) // 4) if text else 0


def _is_deprecated_model(model_id: str) -> bool:
    low = model_id.strip().lower()
    return bool(so.DEPRECATED_GEMINI_RE.match(low) or low in so.DEPRECATED_MODEL_IDS)


def _check_docs_and_shims(root: Path, errors: list[str]) -> dict[str, int]:
    gemini_path = root / "GEMINI.md"
    metrics: dict[str, int] = {}
    if not gemini_path.is_file():
        errors.append("Missing canonical context file GEMINI.md")
    else:
        gtext = gemini_path.read_text(encoding="utf-8")
        glines, gtokens = len(gtext.splitlines()), estimate_tokens(gtext)
        metrics["gemini_lines"] = glines
        metrics["gemini_tokens"] = gtokens
        if glines > MAX_GEMINI_LINES:
            errors.append(f"GEMINI.md has {glines} lines (limit {MAX_GEMINI_LINES})")
        if gtokens > MAX_GEMINI_TOKENS:
            errors.append(f"GEMINI.md has ~{gtokens} tokens (limit {MAX_GEMINI_TOKENS})")
    for shim in ("AGENTS.md", "CLAUDE.md"):
        sp = root / shim
        if not sp.is_file():
            errors.append(f"Missing required context shim {shim}")
            continue
        stext = sp.read_text(encoding="utf-8")
        slines = len(stext.splitlines())
        if slines > MAX_SHIM_LINES:
            errors.append(f"{shim} has {slines} lines (limit {MAX_SHIM_LINES})")
        if "GEMINI.md" not in stext:
            errors.append(f"{shim} must reference GEMINI.md")
    return metrics


def _check_agent_profiles(root: Path, errors: list[str]) -> int:
    gdir, cdir = root / ".gemini/agents", root / ".claude/agents"
    profiles = sorted(gdir.glob("*.md")) if gdir.is_dir() else []
    if not profiles:
        errors.append("No agent profiles found in .gemini/agents/")
        return 0
    for prof in profiles:
        gtext = prof.read_text(encoding="utf-8")
        if estimate_tokens(gtext) > MAX_AGENT_TOKENS:
            errors.append(f"{prof.name}: exceeds {MAX_AGENT_TOKENS} token ceiling")
        parsed = so.parse_frontmatter(gtext)
        if parsed is None:
            errors.append(f".gemini/agents/{prof.name}: missing YAML frontmatter")
            continue
        gdata, _ = parsed
        role_id = prof.stem
        for req in ("name", "description", "model", "capability_tier", "thinking_level", "read_only", "skills", "tools", "write_globs"):
            if req not in gdata:
                errors.append(f".gemini/agents/{prof.name}: missing frontmatter key '{req}'")
        if gdata.get("name") != role_id:
            errors.append(f".gemini/agents/{prof.name}: name '{gdata.get('name')}' != '{role_id}'")
        if gdata.get("model") != "inherit":
            errors.append(f".gemini/agents/{prof.name}: model must be 'inherit' (got {gdata.get('model')!r})")
        if _is_deprecated_model(str(gdata.get("model", ""))):
            errors.append(f".gemini/agents/{prof.name}: deprecated model pin")
        if gdata.get("capability_tier") not in so.VALID_CAPABILITY_TIERS:
            errors.append(f".gemini/agents/{prof.name}: invalid capability_tier '{gdata.get('capability_tier')}'")
        if gdata.get("thinking_level") not in so.VALID_THINKING_LEVELS:
            errors.append(f".gemini/agents/{prof.name}: invalid thinking_level '{gdata.get('thinking_level')}'")
        cprof = cdir / f"{role_id.replace('_', '-')}.md"
        if not cprof.is_file():
            errors.append(f"Missing Claude Code parity profile .claude/agents/{cprof.name}")
            continue
        cparsed = so.parse_frontmatter(cprof.read_text(encoding="utf-8"))
        if cparsed is None:
            errors.append(f".claude/agents/{cprof.name}: missing YAML frontmatter")
            continue
        cdata, _ = cparsed
        for key in ("name", "description", "read_only", "write_globs"):
            if gdata.get(key) != cdata.get(key):
                errors.append(f"Parity mismatch on '{key}' between .gemini/agents/{prof.name} and .claude/agents/{cprof.name}")
    return len(profiles)


def _check_model_catalog(root: Path, agent_roles: set[str], errors: list[str]) -> None:
    cat_path = root / "studio/model_catalog.json"
    if not cat_path.is_file():
        errors.append("Missing studio/model_catalog.json")
        return
    try:
        cat = json.loads(cat_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        errors.append(f"studio/model_catalog.json invalid JSON: {exc}")
        return
    if cat.get("default_provider_policy") not in so.VALID_PROVIDER_POLICIES:
        errors.append(f"studio/model_catalog.json: invalid default_provider_policy {cat.get('default_provider_policy')!r}")
    for mid, meta in (cat.get("gemini_models") or {}).items():
        if isinstance(meta, dict) and meta.get("status") == "active" and _is_deprecated_model(mid):
            errors.append(f"studio/model_catalog.json: active deprecated model '{mid}'")
    seen: dict[str, str] = {}
    for pname, prof in (cat.get("task_profiles") or {}).items():
        for mid_key in ("default_gemini_model", "fallback_gemini_model"):
            val = str(prof.get(mid_key, ""))
            if val and _is_deprecated_model(val):
                errors.append(f"studio/model_catalog.json: profile '{pname}' references deprecated '{val}'")
        for role in prof.get("roles") or []:
            if role in seen:
                errors.append(f"studio/model_catalog.json: role '{role}' mapped in multiple profiles ({seen[role]}, {pname})")
            seen[role] = pname
    missing = sorted(agent_roles - set(seen))
    if missing:
        errors.append(f"studio/model_catalog.json: unmapped roles {missing}")


def _check_protected_paths(root: Path, errors: list[str]) -> None:
    cfg_path = root / ".rehab-lint.json"
    if not cfg_path.is_file():
        errors.append("Missing .rehab-lint.json")
        return
    cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
    for rel in cfg.get("protected_paths") or []:
        if not (root / rel).exists():
            errors.append(f"Protected path listed in .rehab-lint.json is missing: '{rel}'")


def run_checks(root: Path) -> dict[str, Any]:
    errors: list[str] = []
    metrics = _check_docs_and_shims(root, errors)
    role_count = _check_agent_profiles(root, errors)
    agents = so.load_studio_agents(root)
    _check_model_catalog(root, set(agents), errors)
    roster_audit = so.audit_roster(root)
    errors.extend(roster_audit.get("errors") or [])
    contract_path = root / dc.CONTRACT_RELPATH
    if not contract_path.is_file():
        errors.append(f"Missing {dc.CONTRACT_RELPATH}")
    else:
        contract = dc.load_contract(root)
        ci_res = dc.ci_check(root, contract)
        errors.extend(ci_res.get("errors") or [])
    _check_protected_paths(root, errors)
    return {
        "schema_version": SCHEMA_VERSION,
        "valid": not errors,
        "role_count": role_count,
        "metrics": metrics,
        "errors": errors,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="check_repository.py")
    parser.add_argument("--project-root", type=Path, default=REPO_ROOT)
    args = parser.parse_args(argv)
    res = run_checks(args.project_root.resolve())
    print(json.dumps(res, indent=2))
    return 0 if res["valid"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
