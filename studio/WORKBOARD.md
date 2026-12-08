# Studio Workboard

`production_orchestrator` updates wave state and card lifecycle; `technical_director` owns `PRODUCTION.md` and `AssetIR` contracts. Keep evidence linked to `product/evidence/`.

## What Done Means

<!-- done-contract:begin view=cards -->
| Card | Parent | What done means | Evidence |
|---|---|---|---|
| `D1` | `M0` | PRODUCTION.md, studio/ROSTER.md, product/packages/types, and product/packages/ir compile cleanly and specify AssetIR, SkeletonIR, ClayMeshIR, MaterialBakeIR, and HeadlessRecipe. | `PRODUCTION.md`, `studio/ROSTER.md`, `product/evidence/D1/D1.grade.json` |
| `D2` | `M0` | check_repository.py, comment_rules.ts, anti_slop_lint.py, done_contract.py, CI workflow, and untrusted-code SSRF/watchdog threat baseline pass with zero violations. | `product/evidence/D2/D2.grade.json` |
| `C1` | `M1` | esbuild-wasm VFS, esm.sh singletons, dual three/webgpu/tsl and @react-three/fiber shims, Suspense barrier, frameloop=never stepping, and studio filter pass automated tests. | `product/evidence/C1/C1.grade.json` |
| `C2` | `M1` | GPU displacement readback, Batched/InstancedMesh unpack, det<0 CCW winding fix, SkeletonIR curve extraction, manifold-3d CSG, xatlas aBakeUv + xref remap, and MikkTSpace tangents pass tests. | `product/evidence/C2/C2.grade.json` |
| `T1` | `M2` | TSL vertexNode+mrtNode and WebGL2 MRT UV baking execute linearly with NoToneMapping, 2x-4x SSAA, RGBA32F JFA dilation, three-mesh-bvh AO, and unbakeable shader AST warnings. | `product/evidence/T1/T1.grade.json` |
| `T2` | `M2` | Automated 14-view neutral-IBL parity harness measures NVIDIA FLIP, Silhouette IoU, CIEDE2000, SSIM, and World Normal angular error with Magma error heatmaps. | `product/evidence/T2/T2.grade.json` |
| `E1` | `M3` | @gltf-transform dedup->flatten->weld->join->tangents->prune pipeline, gltfpack 1.3 presets, and deterministic HeadlessRecipe .mjs/CLI execution pass end-to-end. | `product/evidence/E1/E1.grade.json` |
| `E2` | `M3` | Headless Blender 5.2 bpy worker and engine preset packs produce valid UE5, Unity 6 glTFast/FBX, Godot 4, Roblox SurfaceAppearance, Web, and USDZ outputs verified against engine rules. | `product/evidence/E2/E2.grade.json` |
| `A1` | `M4` | Fastify API, SQLite job store, SSE progress stream, and Playwright Chromium WebGPU/ANGLE worker execute deterministically on RTX 5080 and respect clean cloud-pivot ports. | `product/evidence/A1/A1.grade.json` |
| `A2` | `M4` | Workbench UI integrates Monaco editor, cross-origin sandbox viewport, shared-context views, UV/PBR inspector, FLIP Magma slider, and one-click multi-engine bundle export. | `product/evidence/A2/A2.grade.json` |
| `R1` | `M5` | Chromium sandbox stays enabled with external egress blocked, TDR/loop/triangle watchdogs terminate pathological shaders cleanly, and gold-set Three/R3F/WebGPU assets pass >= 9.0. | `product/evidence/R1/R1.grade.json` |
| `O1` | `M6` | Local Docker Compose / workstation launch script, RTX 5080 WebGPU+Vulkan startup probe, runbook, and cloud-pivot boundary verification pass end-to-end. | `product/evidence/O1/O1.grade.json` |
<!-- done-contract:end -->

## Active Discovery & Build Queue (`M0 -> M6`)

| Card | Milestone | Owner | Reviewer | Status | Scope Summary |
|---|---|---|---|---|---|
| `D1` | `M0` | `technical_director` | `qa_lead` | In Progress | `PRODUCTION.md` + `product/packages/{types,ir}` (`AssetIR`, `SkeletonIR`, `ClayMeshIR`, `MaterialBakeIR`, `HeadlessRecipe`) |
| `D2` | `M0` | `security_ci_engineer` | `qa_lead` | In Progress | Governance scripts, `comment_rules.ts`, `anti_slop_lint.py`, CI workflow, local sandbox threat baseline |
| `C1` | `M1` | `sandbox_runtime_engineer` | `qa_lead` | Backlog | `esbuild-wasm` + `esm.sh` + dual `three`/`webgpu`/`tsl`/`@react-three/fiber` shims + freeze frame |
| `C2` | `M1` | `geometry_skeleton_engineer` | `qa_lead` | Backlog | `SkeletonIR`, GPU displacement readback, `det<0` winding repair, `manifold-3d`, `xatlas` `aBakeUv`, MikkTSpace |
| `T1` | `M2` | `shader_baker_engineer` | `qa_lead` | Backlog | WebGPU+TSL (`vertexNode`/`mrtNode`) & WebGL2 MRT PBR baker, `RGBA32F` JFA dilation, `three-mesh-bvh` AO |
| `T2` | `M2` | `qa_lead` | `production_orchestrator` | Backlog | 14-view Khronos PBR Neutral capture + NVIDIA FLIP, Silhouette IoU, $\Delta E_{00}$, SSIM, Normal QA |
| `E1` | `M3` | `engine_export_engineer` | `qa_lead` | Backlog | `@gltf-transform` canonical GLB, `gltfpack 1.3`, standalone `HeadlessRecipe` CLI |
| `E2` | `M3` | `engine_export_engineer` | `qa_lead` | Backlog | Blender `5.2` adapters & UE5 / Unity 6 / Godot 4 / Roblox / Web / USDZ export packs |
| `A1` | `M4` | `backend_infra_engineer` | `qa_lead` | Backlog | Local RTX 5080 Fastify API, SQLite + local disk bundle store, SSE stream, Playwright WebGPU worker |
| `A2` | `M4` | `frontend_ui_engineer` | `qa_lead` | Backlog | Monaco editor, cross-origin sandbox, shared `<View>` scissoring, UV/PBR/FLIP Magma diff UI |
| `R1` | `M5` | `security_ci_engineer` | `qa_lead` | Backlog | SSRF route blocks, `useFrame`/TDR watchdog soak tests, full gold-set parity sweep |
| `O1` | `M6` | `backend_infra_engineer` | `qa_lead` | Backlog | Self-hosted Docker/workstation launcher, RTX 5080 GPU startup probe, cloud-pivot port audit |

## Reference Hardware & Local Lab

| Surface | Local Spec | Purpose |
|---|---|---|
| Local Workstation GPU | NVIDIA GeForce RTX 5080 (`16303 MiB` VRAM, driver `621.14`) | Headless Chromium WebGPU/ANGLE baking, Cycles/Quadriflow Blender `5.2.3 LTS`, 14-view QA |
| Local Toolchain | Node `24.22.3`, Python `3.12.10`, Blender `5.2.3 LTS`, `gltfpack 1.3` | Compilation, governance tests, FBX/USDZ adapters, meshopt/KTX2 compression |
| Colab Offload Tier (`cpu`/`T4`/`L4`/`G4`) | `cpu` / `T4` (`16 GB`) / `L4` (`24 GB`) / `G4` (`96 GB` Blackwell) via `colab-safe-run` (`G:\T3Projects\_colab-shared\outbox\threejs-code-gfx-converted\`) | `>16 GB` VRAM 8K bakes, dense `Quadriflow`/Laplacian meshes, Linux Vulkan checks, batch Cycles & FLIP/LPIPS sweeps |

## Milestone Gates (`M0 -> M6`)

| Gate | Status | Evidence Path | Reviewer |
|---|---|---|---|
| `M0` Discovery & IR Lock | Open (`D1`, `D2` active) | `product/evidence/M0/gate.handoff.json` | `owner` |
| `M1` Compiler Core (`C1`, `C2`) | Pending `M0` | `product/evidence/C2/C2.grade.json` | `qa_lead` |
| `M2` Shader Baker & QA (`T1`, `T2`) | Pending `M1` | `product/evidence/T2/T2.grade.json` | `qa_lead` |
| `M3` Export & CLI (`E1`, `E2`) | Pending `M2` | `product/evidence/E2/E2.grade.json` | `qa_lead` |
| `M4` Local Full-Stack UI (`A1`, `A2`) | Pending `M3` | `product/evidence/A2/A2.grade.json` | `qa_lead` |
| `M5` Hardening & Release (`R1`) | Pending `M4` | `product/evidence/R1/R1.grade.json` | `qa_lead` |
| `M6` Self-Hosted Ops (`O1`) | Pending `M5` | `product/evidence/O1/O1.grade.json` | `owner` |

## Card Lifecycle

`Backlog -> Ready (owner, acceptance criteria, write_globs) -> In progress (one writer) -> Review (independent grader, Default-FAIL JSON) -> Done (delivered & latched)`.
