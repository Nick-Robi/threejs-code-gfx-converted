# PIECES.md — The Box Board for Three2Asset

**Open Holes: 1** | **Placed: 23** | **Blocked: 0** | **Not Part of Picture: 0**

## The Picture (in the founder's words)
A lightweight, fast, local-first usable human software and full MCP translation layer that turns any natural-language design prompt into editable code and directly into a fully usable, rigged, UV-mapped, textured, component-split (swappable clothing & hair) game asset with zero need for Blender — achieving flagship Astra 6.3 realism, 9999999x improved anime character fluidity (`@bdsqlsz` VRM 1.0 MToon + PBR + outlines + turnaround calibration + `Humanoit` anatomy/hair/cloth/jiggle/NeDO), dynamic lighting/shaders, and hero-grade buildings, vehicles, materials, and props.

## Cold Review History
- **Round 1 (`w4-cold-box-review-01`, commit `d7b44fb`)**: Returned `FAIL` with 18 real blockers (`B01`–`B18`) and 4 minors (`N01`–`N04`).
- **Wave 5A (`ff19523`) + Wave 5B (`85e35aa`) + Studio banner polish (`dfaf26e`) + Pass 4 (`out/hillclimb/pass4/`)**: Closed all 18 blockers (`B01`–`B18`) and all 4 minors (`N01`–`N04`), with separated cause-specific `.rehab/defects/*.json` records and fresh live verification. Only `V1` remains open pending Independent Cold Review Round 2.

---

## Piece Inventory

### Stream A — Recover & Integrate Failed Astra 6.3 Checkpoints

| ID | Piece | Status | Proof / Evidence |
|---|---|---|---|
| `R1` | Commit verified Phase B (B1–B3: `t2a-runtime`, `t2a-cli`, `t2a-studio` design entry points + history nav + defects + `integration.json`) | **placed** | Commit `3c3e3a9`; independently verified by Cold Review Round 1 |
| `R2` | Complete Phase F (`F5` WebGPU physical parity + `F6` skinned normals under non-uniform scale + CI target) on `feat/phase-f-integration` and merge into `feat/prompt-to-playable` | **placed** | Commit `56122f0` merged at `7ee75bb`; Cold Review Round 1 verified FLIP max `0.027128` / mean `0.013373` and post-F Unity car + workshop reports (`exit 0`) |
| `R3` | Complete Phase C (`C2` vehicle 23 detached parts + Steering/Coachwork overlap repair; `C1` character & `C3` workshop contact guards & `.rehab/defects/design-*.json`) | **placed** | Commit `e888a34`; Cold Review Round 1 independently reran `contact_*.test.mjs` 24/24 PASS and verified 174 geometry artifacts |
| `R4` | Complete Checkpoint D2 (reusable Unity prefab menu action in bundles + `Three2AssetPrefab.cs` + saved-asset validation + `test_prefab.py`) | **placed** | Commit `cf13962`; Cold Review Round 1 verified all 6 Unity `6000.3.29f1` reports (`prefabReloaded: true`) + missing-wheel negative control (`exit 1`) + 19 Python tests |
| `R5` | Complete Checkpoint D1 (deterministic AST expansion of single compact generated module into concept/model pair + explicit `gpt-6.3-astra` naming + `design_source.rs`) | **placed** | Commit `3d17f5a`; Cold Review Round 1 verified AST expansion + 5 `design_source` tests |

### Stream B — Full MCP Translation Layer (`Humanoit`-inspired)

| ID | Piece | Status | Proof / Evidence |
|---|---|---|---|
| `M1` | Native Rust MCP JSON-RPC 2.0 stdio server (`three2asset mcp`) with strict JSON-RPC validation, `three2asset://guide` resource & prompts | **placed** | `85e35aa`: `mcp_protocol.rs` + `mcp_stdio.rs` enforce strict `jsonrpc == "2.0"` (`-32700` parse vs `-32600` invalid request), advertise `t2a_studio_command`, verified by `cargo test -p t2a-server --test mcp_server` (3/3 PASS) and `t2a-cli --test flagship_cli` (4/4 PASS) |
| `M2` | Full MCP translation tool suite wired to real flagship export, orientation, combined NeDO steps+outDir, and strict turnaround validation | **placed** | `85e35aa`: `t2a_generate_material_3d` applies `floor`/`wall`/`ceiling` rotation & rejects invalid values; `t2a_run_nedo_cloth` writes `physics/*` when both `steps` and `outDir` are passed; `t2a_render_turnaround` rejects missing/empty view folders; `t2a_translate_export` supports flagship VRM/physics/NeDO/turnaround export (`mcp_server.rs` 3/3 PASS) |
| `M3` | Single unified HMAC-SHA256 Studio loopback MCP bridge (one-time pairing code, role-bound HMAC challenge-response, mandatory session auth, Studio-owned Inspect/Control permission gate, undo) | **placed** | `85e35aa`: `mcp_bridge.rs` + `mcp_stdio.rs` + `server.rs` + `t2a-studio/src/turnaround_mcp_pane.rs` share RFC 2104 HMAC-SHA256 `"three2asset/mcp/v1"` mutual proofs, reject plaintext codes/replayed nonces/missing `sessionId`/5 failed attempts, remove client `set_permission`/`set_busy` (HTTP 403), verified in `mcp_server.rs`, `flagship_cli.rs`, `creator_studio.rs` & live `out/hillclimb/pass4/studio/mcp_drawer.png` |

### Stream C — Zero-Blender VRM 1.0, Rigging, Swappable Components & NeDO Physics

| ID | Piece | Status | Proof / Evidence |
|---|---|---|---|
| `P1` | Physics & Wardrobe IR (`t2a-types/src/physics.rs`): `SpringBoneChain`, `PhysicsCollider`, `NedoClothSpec`, `JiggleZone`, `WardrobeZoneManifest`, `VrmMtoonProfile`, `TurnaroundSpec` | **placed** | Commit `be0dc82`; verified by Cold Review Round 1 + `t2a-types` tests |
| `P2` | Spec-compliant Zero-Blender VRM 1.0 (`.vrm`) exporter: real facial morph targets bound in `VRMC_vrm.expressions` (`minItems >= 1`, no empty `morphTargetBinds`), distinct per-material `VRMC_materials_mtoon` profiles, `VRMC_springBone` + colliders, strict validator | **placed** | `ff19523`: `vrm_morphs.rs` + `vrm_writer.rs` synthesize 10 finite anatomical face morph targets (`empty_exprs=0`), 12–14 distinct MToon profiles across Pass 4 VRMs (`anime_vanguard`, `anime_swapped`, `realistic_atelier`), `55/55` humanoid bones, `0` issues, `hasMeshoptCompression: false`, verified by `t2a-export` (39/39 PASS) |
| `P3` | Pure-Rust NeDO solver bound to actual exported garment meshes + all-frame/pinned/inter-layer collision guarantees + functional multi-engine physics packs (Unity/Godot/UE5/Web WGSL+CPU) | **placed** | `ff19523` + `85e35aa`: `nedo_solver.rs` checks vertices/pins/edge midpoints/triangle centroids across all frames + inter-layer clearance (`11/11` PASS); `flagship_glb_qa.rs` extracts real GLB garment meshes (`1,408`–`1,680` particles, `0` penetrations on all 3 Pass 4 characters); `physics_scripts.rs` tested with live Python UE5 + live Node WebGPU/Three.js ES modules (`39/39` PASS) |
| `P4` | Complete Zero-Blender export pipeline: real physics GLB (`T2A_physics`), preserved `T2A_Part_*` renderable hierarchy for working wardrobe swaps, complete post-export ZIP packaging, and all 6 engine targets (Canonical/Web/Unity/Godot/UE5/Roblox) verified | **placed** | `ff19523` + `85e35aa`: `glb_writer.rs` parents `149/149`, `150/150`, `144/144` skinned meshes under `T2A_Part_*`; `canonical/asset_physics.glb` embeds `T2A_physics`; Pass 4 exports all 6 targets (`canonical-glb,web,unity,godot,ue5,roblox`) with Roblox max MeshPart `3,096`–`19,500 <= 20,000` tris and complete deterministic `asset-bundle.zip` (`211`–`241` files incl. VRM, physics GLB, NeDO, physics-packs, turnaround) |

### Stream D — Flagship Anime Fluidity, Realistic Humanoids, Buildings, Vehicles, Materials & Turnarounds

| ID | Piece | Status | Proof / Evidence |
|---|---|---|---|
| `A1` | Flagship Anime Character Engine: smooth hands, flush eye/lash profile, smooth shoulder transitions, hair/accessory clearance, real MToon exterior contour rendering | **placed** | `ff19523`: reworked anime orbital sockets, nose, jaw, curved arched hands, feet, shoulders, and hair layers; real front-face-culled inverted-hull `MToonCel` pass in `t2a-gpu` (`0..8 mm`, `19/19` PASS); Pass 4 `out/hillclimb/pass4/{anime_vanguard,anime_swapped}` visually verified (`0 deg / 0 non-manifold`) |
| `A2` | Mutually Exclusive Component-Split Swappable Wardrobe & Hair with verified exported GLB/VRM mesh visibility toggling and zero-clipping across all zones & slider extremes (`0.75..1.30`) | **placed** | `ff19523`: `flagship_clearance.test.mjs` verifies 192 slider-extreme character builds / 24,256 meshes with `0` intersections; `glb_writer.rs` preserves `T2A_Part_*` renderable subtrees (`149/149` meshes under `T2A_Part_*`) |
| `A3` | Flagship Realistic Humanoid Anatomy: realistic jaw/nose/eyes/hair/hands/feet, natural sleeve-to-torso fit, zero hair/blazer clipping | **placed** | `ff19523`: reworked realistic anatomy + `flagship_clearance.test.mjs` (`0` intersections across all fit corners); Pass 4 `out/hillclimb/pass4/realistic_atelier` (`41,568` tris, `104` bones, `Eyeline 161.7 cm`, `0 deg / 0 non-manifold`) visually verified |
| `A4` | Flagship Buildings, Vehicles & Hero Props: collision-free hypercar wheel wells, stationary calipers, non-intersecting doors, modeled cockpit interior, shrine door terrace clearance | **placed** | `ff19523`: `gt_hypercar` wheel intersections `20 -> 0` (`31.70 mm` gap), door intersections `10 -> 0` (`13.18 mm` gap), stationary brake calipers (`2.50 mm` gap), modeled leather cockpit + translucent greenhouse; `cyber_shrine` door `10.0 mm` terrace clearance closed/75° open + finished rear facade (`56/56` flagship Node tests PASS; Pass 4 renders visually verified) |
| `A5` | 3D-Layered Procedural Material Generator: full-frame hero framing, matching periodic boundary normals across seams, responsive palette/world_variant controls on all 5 materials, real POM ray-march preview | **placed** | `ff19523` + `85e35aa`: all 5 materials pass periodic position + normal equality & palette/variant responsiveness (`flagship_clearance.test.mjs`); `t2a-gpu` 12+4-step `PomHexTile` ray march (`tests/parallax.rs` PASS); Pass 4 `mossy_cobblestone` renders unclipped (`91,632` tris, `0 deg / 0 non-manifold`) |
| `A6` | True Orthographic Calibrated 8-View Turnaround Sheet Generator: genuine orthographic projection, common scale, skeleton-derived anatomical landmarks (real eye/chin/hips heights), exact skin joint count, computed topology counts, reject empty/incomplete views | **placed** | `ff19523` + `85e35aa`: true `OrbitCamera::orthographic` + uniform `ortho_half_height`, real `skin_joint_count` (`104`), real computed GLB topology counts, GLB bone-derived landmarks (`realistic_atelier` eye match `< 1 mm`), distinct `0.38` macro closeup, empty-dir rejection (`t2a-qa` 19/19, `t2a-runtime` flagship 5/5, Pass 4 turnarounds visually verified) |

### Stream E — Usable Human Software (`t2a-studio` + CLI) & Colab Compute Burst

| ID | Piece | Status | Proof / Evidence |
|---|---|---|---|
| `U1` | First-Class "Create / Character & Asset Studio" Workspace with honest generator/routing copy (distinguishing local preset router, Astra authoring dialog, MCP pairing, and Colab batch) | **placed** | `85e35aa` + `dfaf26e`: `creator_pane.rs` labels `Local Presets` ("Parametric router across 17 curated archetypes"), `GPT-6.3 Astra`, `MCP Bridge`, `Colab Burst` (preserving tier); `app.rs` truncates status banner cleanly before `Dismiss` (`out/hillclimb/pass4/studio/create.png`, `t2a-studio` 38/38 PASS) |
| `U2` | Interactive Humanoit-style Customizer & Wardrobe Swapper with verified slider-extreme clearance (`0.75..1.30`) and responsive material palette/variant controls | **placed** | `ff19523` + `85e35aa`: `dropdown_swaps_regenerate_the_active_model` + `192`-corner clearance tests + Pass 4 Studio `customize.png` verified |
| `U3` | Live Physics, Pose & Dynamic Lighting/Shader Studio: real `MToonCel` silhouette outline pass (`0..8 mm`), real `PomHexTile` ray march, and posed-bone-accurate collider/spring overlay | **placed** | `ff19523` + `85e35aa`: `outline_width_mm` mapped linearly across `0..8 mm`; `PACK_SCENE` exports real `104` bones / `103` edges (`max matrix error 2.18e-8`) + `vrmMtoon`; live posed collider & spring overlay visually verified in `out/hillclimb/pass4/studio/physics_lighting.png` |
| `U4` | Studio Turnaround Calibration Viewer, Unified HMAC MCP Control Drawer, and Complete Zero-Blender Export Bar verified with live VRM-verified & paired-MCP captures | **placed** | `85e35aa` + `dfaf26e`: `out/hillclimb/pass4/studio/turnaround.png` shows green `VRM 1.0 VERIFIED` + `NeDO 0 Penetrations` + `Zero-Blender` + measured landmarks + ortho sheet; `mcp_drawer.png` shows active HMAC-paired bridge, `Allow Control`, real audit log & `Undo last edit` button |
| `C1` | Colab GPU Burst Runner (`scripts/colab_nedo_and_turnaround_sweep.py`) wired to real exported GLB garments with physically tight stretch (`< 2%`) and all-frame `0` penetration checks on real Colab CUDA | **placed** | `ff19523`: race-free 6-color GPU XPBD Gauss-Seidel + `--input-glb` / `--emit-colab-runner`, verified on live Colab Tesla T4 CUDA (`0` leaked VMs): `80×180` (`28,440` tris, `120×8`) `0` penetrations / `0.072 mm` (`1.20%`) stretch (`run-20261216-172534.log`) and real Vanguard GLB skirt (`1,408` particles, `90×8`) `0` penetrations / `0.043 mm` (`0.205%`) stretch (`run-20261216-172754.log`) |

### Stream F — Multi-Pass Visual Hill-Climb, Full Gates & Independent Cold Review

| ID | Piece | Status | Proof / Evidence |
|---|---|---|---|
| `V1` | Pass 4 visual hill-climb across all 6 assets & all 6 engine targets + live verified Studio captures, separated cause-specific defect records, CI gating flagship/VRM/NeDO/MCP/Studio, tracked `PIECES.md`, and fresh independent cold reviewer returning `verdict: "PASS"` with `0` blockers | **hole** | Pass 4 renders, Studio captures, `.github/workflows/studio-ci.yml`, separated `.rehab/defects/*.json`, and tracked `PIECES.md` are ready; awaiting Independent Cold Review Round 2 (`verdict: "PASS"`) |

---

## Decisions Made For You
1. **Default Export Mode**: Zero-Blender mode (`enable_blender: false`) is the default across Studio, CLI `flagship`, and MCP flagship exports, producing Canonical GLB, Rigged Physics GLB (`T2A_physics`), VRM 1.0 (`.vrm`), real-garment NeDO WebGPU payload, Unity/Godot/UE5/Web physics packs, calibrated true-ortho 8-view turnaround PNG, and all 6 engine bundles (`canonical-glb, web, unity, godot, ue5, roblox`) with zero Blender dependency. Optional Blender FBX/USDZ remains opt-in (`--enable-blender`).
2. **Unified Local MCP Security**: Both `three2asset mcp` (stdio/HTTP) and `t2a-studio` (TCP loopback) enforce mutual RFC 2104 HMAC-SHA256 authentication (`"three2asset/mcp/v1"`), nonce replay protection, 5-attempt lockout, mandatory `sessionId`, and Studio-local-only `Inspect` vs `Control` permission gates (clients can never self-elevate permissions or toggle busy).
3. **Colab Compute Burst Tier**: Live CUDA verification ran on Colab `T4` (16 GB) via `colab-safe-run` (Colab CLI `L4` returned transient HTTP 503 capacity error; `0` leaked VMs verified); the runner supports `T4`/`L4`/`G4` seamlessly and preserves user tier selection in Studio.
4. **Live Viewport Animation vs Exported NeDO Physics**: Studio's interactive viewport uses fast deterministic kinematic secondary motion for instant 60 FPS feedback (clearly labeled in UI) while rendering geometrically exact bone/collider overlays from real GLB joint matrices; full XPBD cloth draping runs on the actual exported garment mesh during export and Colab GPU burst.
