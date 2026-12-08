# Active Studio Handoff

## What Done Means

All handoffs emit Default-FAIL JSON (`PASS|FAIL|HOLD`) backed by raw exit-code evidence and independent review under `scripts/studio_orchestrator.py` and `scripts/done_contract.py`.

## Current State (`M0` Discovery & Governance Bootstrap)

- **Completed**:
  - Proven studio governance ported (`comment_rules.ts`, `grading_rubric.py`, `done_contract.py`, `anti_slop_lint.py`, `guard_protected_paths.py`).
  - 10-role studio roster, disjoint `write_globs`, Gemini/Claude parity profiles, `studio/model_catalog.json`, and `studio_orchestrator.py` / `check_repository.py` verified.
  - Full-scope `M0 -> M6` plan and Direct Mathematical Translation architecture (`SkeletonIR`, `ClayMeshIR`, `MaterialBakeIR`, `HeadlessRecipe`) locked in [PRODUCTION.md](PRODUCTION.md) and [studio/done_contract.json](studio/done_contract.json).
- **Awaiting Owner Action**:
  1. Review [PRODUCTION.md](PRODUCTION.md) and [studio/done_contract.json](studio/done_contract.json).
  2. Sign off `M0` definition via: `python scripts/done_contract.py approve --confirm-owner`.
- **Next Wave After Approval**:
  - Dispatch `C1` (`sandbox_runtime_engineer`) and `C2` (`geometry_skeleton_engineer`) in parallel after `technical_director` commits `product/packages/types` & `product/packages/ir`.
