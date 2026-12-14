# Three2Asset — Direct Code-to-Asset Translation Studio

On any defect follow `tools/rehab/DEFECTS.md` immediately.

Local-first full-stack compiler translating pure Three.js, React Three Fiber (R3F), and WebGPU/TSL code directly into 1:1 textured, unrigged game-engine assets (`SkeletonIR` + `ClayMeshIR` + `MaterialBakeIR` -> `.glb`/`.fbx`/`.usdz`).

## What Done Means

`studio/done_contract.json` defines the recursive product-to-task tree; `python scripts/done_contract.py evaluate` scores `min(criteria)`, `DONE` iff `>= 9.0`. Only `production_orchestrator` or `qa_lead` grade (`scripts/grading_rubric.py`); `deliver` latches `DONE` for owner sign-off.

## Direction, Delegation & Routing

- **Orchestration**: `production_orchestrator` runs `scripts/studio_orchestrator.py` (`route`, `check-wave`, `build-brief`, `validate-handoff`, `audit-roster`) and owns `studio/done_contract.json`. `technical_director` owns `PRODUCTION.md`, `AssetIR` contracts, and `M0 -> M6`.
- **Profiles & Policy**: 10 roles live in `.gemini/agents/*.md` and `.claude/agents/*.md` with `model: inherit` and `gemini_first_adaptive` routing (`studio/model_catalog.json`). Deprecated `gemini-2.5-*`/`2.0-*`/`1.*` pins fail `scripts/check_repository.py`.
- **Single-Writer, Default-FAIL & Grading**: Disjoint `write_globs` per wave (`check-wave`); every handoff emits Default-FAIL JSON (`PASS|FAIL|HOLD`) with raw exit-code evidence. Grade via `scripts/grading_rubric.py` (`10/10` anchors, `< 3.0` critical caps, `< 5.0 DISCARD + $deep-research`, zero self-review).

## Architecture & Local-First Invariants

- **Local-First + Colab Burst Hardware**: Target local `RTX 5080 (16 GB)` + Blender `5.2.3 LTS` + `gltfpack 1.3` + Node `24` + Python `3.12` + Chromium WebGPU/ANGLE-Vulkan first. Burst `>16 GB` VRAM / 8K bakes / Linux Vulkan tests / `5-20` asset batches via `colab-safe-run -Gpu cpu|T4|L4|G4` (never host live APIs/tunnels on Colab; [.agents/rules/colab-blackwell-compute.md](.agents/rules/colab-blackwell-compute.md)); pivot to dedicated cloud GPUs only if local+Colab fail 1:1 parity or multi-tenant SaaS is required.
- **Direct Mathematical Translation**: Compile `Code -> HeadlessRecipe -> AssetIR` (`SkeletonIR` + `ClayMeshIR` + `MaterialBakeIR`) with **WebGPU + TSL (`three/webgpu`, `three/tsl`) first-class** alongside WebGL2. Zero MCP/LLM texture guessing.
- **Layering & Boundary**: Forward-only imports inside `product/`: `types -> ir -> compilers -> runtime -> ui`. Never ship `tools/*` or authoring helpers inside `product/`.
- **3D & Engine Hard Gates**: Never `gltfpack` `.vrm`; Unity `glTFast 6.2` forbids `-cz`/`-ce khr`/`-tw`; Godot 4 & UE5 Interchange use `-noq`; Roblox caps `<= 20k` tris/MeshPart with unpacked `SurfaceAppearance` maps. Never alter winding or negative scale after MikkTSpace tangents; bake Linear (`NoToneMapping`, `samples: 0`, `RGBA32F` JFA dilation).

## Code Comments

Code says *what*; only single-line `WHY(<kind>):` comments (`spec`, `platform`, `perf`, `invariant`, `compat`; `<= 160` chars) allowed. No block comments, no JSDoc, no docstrings. A comment that explains any ticket belongs in the commit, the issue, or the MR. Lint suppression comments are not an exemption: fix the finding instead. Removals need `WHY-Removed:`. Enforced by `scripts/comment_rules.ts` and `.agents/rules/code-comments.md`.

## Doc Policy & Routing

| Need | Load / Run |
|---|---|
| Full-scope plan & `M0 -> M6` | [PRODUCTION.md](PRODUCTION.md) |
| Roles, pods & write globs | [studio/ROSTER.md](studio/ROSTER.md) · [studio/WORKBOARD.md](studio/WORKBOARD.md) |
| Recursive done contract | [studio/done_contract.json](studio/done_contract.json) · [handoff.md](handoff.md) |
| Repo & lint verification | `python scripts/check_repository.py` · `python tools/rehab/anti_slop_lint.py --repo .` |
| Global 3D skills | `meshoptimizer`, `blender-export-pipelines`, `blender-asset-qa`, `gamedev-pipeline-router` |
| Heavy GPU / batch burst | [.agents/rules/colab-blackwell-compute.md](.agents/rules/colab-blackwell-compute.md) (`colab-safe-run -Gpu G4\|L4`) |

- **Doc ownership**: `technical_director` edits `PRODUCTION.md`, `studio/ROSTER.md`, `GEMINI.md`, `AGENTS.md`, `CLAUDE.md`; `production_orchestrator` edits `studio/WORKBOARD.md`, `handoff.md`, `studio/done_contract.json`; others create no new `.md`. Token ceiling: `GEMINI.md <= 1200` tokens (`<= 120` lines).
