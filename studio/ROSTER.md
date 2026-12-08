# Studio Roster

10 specialist roles across 4 pods. Profiles live in `.gemini/agents/<role_id>.md` with matching Claude adapters in `.claude/agents/<role-id>.md`. All roles use `model: inherit` with `gemini_first_adaptive` tiering (`studio/model_catalog.json`).

| Role ID | Pod | Owns (`write_globs`) | Key Skills & Tools | Docs | Independent Reviewer |
|---|---|---|---|---|---|
| `production_orchestrator` | Pod 1 · Direction | `studio/WORKBOARD.md`, `handoff.md`, `studio/done_contract.json`, `product/evidence/**` | `scripts/studio_orchestrator.py`, `scripts/done_contract.py`, `deep-research` | Workboard, Handoff, Contract | `technical_director`, `qa_lead` |
| `technical_director` | Pod 1 · Direction | `PRODUCTION.md`, `studio/ROSTER.md`, `GEMINI.md`, `AGENTS.md`, `CLAUDE.md`, `product/packages/{types,ir}/**` | `AssetIR`/`SkeletonIR`/`ClayMeshIR`/`MaterialBakeIR`, `M0 -> M6` | Core Specs & Governance | `qa_lead`, `production_orchestrator` |
| `sandbox_runtime_engineer` | Pod 2 · Compilers | `product/packages/compilers/{src,tests}/sandbox/**` | `esbuild-wasm`, `esm.sh`, Three/R3F/WebGPU shims, `Suspense` & freeze frame | No | `qa_lead`, `security_ci_engineer` |
| `geometry_skeleton_engineer` | Pod 2 · Compilers | `product/packages/compilers/{src,tests}/geometry/**`, `.../src/skeleton/**`, `product/workers/python/skeleton_extract.py` | `SkeletonIR`, GPU vertex bake, `manifold-3d`, `xatlas`, MikkTSpace | No | `qa_lead` |
| `shader_baker_engineer` | Pod 2 · Compilers | `product/packages/compilers/{src,tests}/baker/**` | WebGPU+TSL `vertexNode`/`mrtNode`, WebGL2 MRT, `RGBA32F` JFA, `three-mesh-bvh` AO | No | `qa_lead` |
| `engine_export_engineer` | Pod 2 · Compilers | `product/packages/compilers/{src,tests}/export/**`, `product/workers/blender/**`, `product/cli/**` | `@gltf-transform`, `gltfpack` 1.3, Blender 5.2 `bpy`, `HeadlessRecipe` CLI | No | `qa_lead` |
| `backend_infra_engineer` | Pod 3 · Runtime & UI | `product/api/**`, `product/workers/node/**`, `docker-compose.yml` | Fastify, SQLite/local store, SSE, Playwright Chromium WebGPU/ANGLE | No | `security_ci_engineer`, `qa_lead` |
| `frontend_ui_engineer` | Pod 3 · Runtime & UI | `product/web/**` | Monaco, cross-origin sandbox, shared `<View>` scissoring, UV/PBR/FLIP inspector | No | `qa_lead` |
| `qa_lead` | Pod 4 · QA & CI | Read-only (`[]`) | 14-view Khronos PBR Neutral FLIP/IoU/$\Delta E_{00}$/Normal checks, `grading_rubric.py` | No | `technical_director` |
| `security_ci_engineer` | Pod 4 · QA & CI | `.github/**`, `scripts/**`, `tools/rehab/**`, `.rehab-*`, `.agents/rules/**` | Route allowlists, SSRF/TDR guards, `comment_rules.ts`, `anti_slop_lint.py`, CI | Comment Rule Docs | `qa_lead` |
