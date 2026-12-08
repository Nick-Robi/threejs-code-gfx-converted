# Three2Asset — Full-Scope Product & Technical Plan (`M0 -> M6`)

## What Done Means

<!-- done-contract:begin view=product -->
**Finished product:** Pure Three.js, R3F, and WebGPU/TSL code converts deterministically on local RTX 5080 hardware via HeadlessRecipe into 1:1 textured unrigged UE5, Unity 6, Godot 4, Roblox, Web, and USDZ bundles passing all 14-view FLIP/IoU/DeltaE00/Normal QA gates and M0-M6 sign-offs.

| Node | What done means | Owner → reviewer |
|---|---|---|
| `M0` | M0 full scope, local-first RTX 5080 policy, AssetIR/SkeletonIR/ClayMeshIR/MaterialBakeIR contracts, 10-role roster, and security/anti-slop gates are locked and passing check_repository.py. | `technical_director` → `owner` |
| `M1` | Arbitrary Three/R3F/WebGPU snippets compile zero-boilerplate, freeze deterministically, capture GPU vertex displacement, extract SkeletonIR, unwrap dual-UVs, and generate MikkTSpace tangents. | `technical_director` → `qa_lead` |
| `M2` | WebGPU+TSL NodeMaterial and WebGL2 MRT shaders bake linearly with RGBA32F JFA dilation and pass the automated 14-view Khronos PBR Neutral visual parity harness. | `technical_director` → `qa_lead` |
| `M3` | HeadlessRecipe CLI and Blender 5.2 adapters convert canonical GLBs into verified UE5, Unity 6, Godot 4, Roblox, Web, and USDZ bundles passing gltfpack and asset QA gates. | `technical_director` → `qa_lead` |
| `M4` | Local RTX 5080 Fastify API, Playwright WebGPU worker, SSE progress stream, and studio Monaco/inspector/diff web workbench convert live snippets end-to-end. | `technical_director` → `qa_lead` |
| `M5` | Untrusted code isolation, SSRF route blocks, shader/TDR watchdogs, and full Three/R3F/WebGPU gold-set multi-engine parity checks score >= 9.0 with zero critical defects. | `technical_director` → `qa_lead` |
| `M6` | One-command local workstation/Docker startup, RTX 5080 GPU probe, ops runbook, and verified cloud-pivot port readiness are accepted by owner. | `production_orchestrator` → `owner` |
<!-- done-contract:end -->

## Product Vision & Deployment Policy

- **Product Name**: **Three2Asset** — Direct Code-to-Asset Translation Studio (`product/`).
- **One-Sentence Promise**: Directly compile unmodified Three.js, React Three Fiber (R3F), and WebGPU/TSL pure-code renders into 1:1 textured, unrigged game-engine assets (`.glb`, `.fbx`, `.usdz`) with exact mathematical surface geometry, proto-skeleton hierarchy, PBR maps, reproducible headless build recipes, and verified 14-view visual parity.
- **Autonomy Mode**: `hybrid_ai` (local-first deterministic mathematical compilers + automated visual parity QA; zero MCP/LLM-guessed texture synthesis).
- **3-Tier Compute & Deployment Baseline**:
  - **Tier 1 — Local Workstation (Default)**: **NVIDIA RTX 5080 (16 GB VRAM, `0 CU`)**, Windows 11 / Linux Docker Compose, **Node 24**, **Python 3.12**, **Blender 5.2.3 LTS**, **`gltfpack 1.3`**, and **Playwright Chromium** (`--enable-unsafe-webgpu` / ANGLE Vulkan or EGL) + `node:sqlite` / Postgres-ready port + local disk artifact bundle store + SSE job progress.
  - **Tier 2 — Google Colab Ephemeral Compute Offload (`colab-operator` / `colab-safe-run` + `IComputeOffload`)**: Burst via `colab-safe-run -Gpu cpu|T4|L4|G4` (never host live web/API/tunnels per Colab ToS; enforced by `colab_guard.py` `80 CU/day` and `>=200 CU` floor) across `cpu` (`~0.1 CU/hr`), `T4` (`16 GB`), `L4` (`24 GB`, Linux Chromium ANGLE-Vulkan container verification & medium sweeps), and `G4` Blackwell (`RTX PRO 6000`, `96 GB` VRAM / `~176 GB` RAM, `>16 GB` 8K `RGBA32F` multi-attachment SSAA+JFA bakes, dense `500k-5M` tri Laplacian/`Quadriflow` remeshes, and `5-20+` asset batch Cycles/FLIP+LPIPS sweeps).
  - **Tier 3 — Dedicated Cloud-Native GPU Pivot Gate**: Keep all GPU execution (`IBakerRunner`, `IComputeOffload`), queuing (`IJobQueue`), and artifact storage (`IArtifactStore`) behind clean interfaces in `product/packages/types/`. Pivot to dedicated cloud GPU workers (Stage A Firecracker bundler + Stage B Kata/VFIO L4/A10G GPU Chromium + BullMQ/Temporal + Cloudflare R2) **only if** Tier 1 + Tier 2 fail 1:1 visual parity (`FLIP < 0.05`, `IoU >= 0.99`, `Normal Error < 2 deg`), or public multi-tenant untrusted SaaS hosting is requested.
- **Explicit v1 Non-Goals**:
  - Automatic skinned-mesh bone weight painting / humanoid deformation rigging (v1 outputs unskinned `SkeletonIR` + part pivots ready for v2 rigging).
  - LLM or MCP image-generation texture guessing.
  - Multi-tenant Stripe billing, OAuth SaaS accounts, or cloud ad-hoc npm package mirroring.

## Direct Mathematical Translation Layer (`Code -> Headless Code -> Asset`)

Instead of calling an external MCP or asking a vision model to approximate textures, Three2Asset compiles live Three.js/R3F/WebGPU scenes into a deterministic **Intermediate Representation (`AssetIR`)** via four mathematical modules:

1. **`SkeletonIR` (Structural Hierarchy & Proto-Skeleton Extraction)**:
   - Captures the exact `THREE.Object3D` transform hierarchy, local/world TRS matrices, bounding boxes, and pivot origins (bottom-center `minY = 0` normalized to 1 unit = 1 meter, Y-up).
   - **Analytical Primitive Spine Extraction**: Reads live `geometry.parameters` before merging (`TubeGeometry.parameters.path` Frenet frames, `LatheGeometry` symmetry axis + profile radii, `CylinderGeometry`/`CapsuleGeometry`/`ConeGeometry` principal axes, `ExtrudeGeometry` extrusion depth/curve).
   - **Arbitrary Mesh Curve-Skeleton Fallback**: For CSG, boolean, or displaced clay meshes (`>0` displaced vertices), computes deterministic cotangent-Laplacian / mean-curvature skeleton contraction in `product/workers/python/skeleton_extract.py` and detects reflection symmetry pairs (`x <-> -x`) for clean downstream v2 rigging attachment points.
2. **`ClayMeshIR` (Exact Surface Geometry, Winding & Dual-UV Conditioning)**:
   - **GPU Vertex Displacement Readback**: Executes the original vertex stage before UV unwrapping — via **`WebGPURenderer` `StorageBufferAttribute` + `await renderer.getArrayBufferAsync(...)`** for TSL `positionNode`, and via **WebGL2 Vertex-ID `RGBA32F` `WebGLRenderTarget` (`THREE.Points`) + async PBO `readRenderTargetPixels`** for `displacementMap`, `onBeforeCompile`, `three-custom-shader-material` (`csm_Position`), and `ShaderMaterial`.
   - **Batch & Instance Normalization**: Unpacks `BatchedMesh` ranges/matrices/colors; expands `InstancedMesh` when `instanceColor`, custom instanced attributes, world-space procedural shaders, or non-instanced engine presets (FBX/Roblox) apply.
   - **Winding & Crease-Safe Normal Repair**: Bakes `mesh.matrixWorld`; whenever `matrixWorld.determinant() < 0`, swaps triangle indices `(i1, i2)` so all front faces obey strict glTF CCW winding. Repairs normals using a temporary position-welded index buffer (preserving sharp edges above crease threshold without creating UV-seam creases) and strips unused `color` attributes when `material.vertexColors === false`.
   - **Three Clay Topology Modes**:
     - `hard-surface` *(default)*: separate clean submeshes + unified UV atlas (preserves crisp silhouettes, zero boolean slivers).
     - `manifold`: exact watertight 2-manifold CSG union via `manifold-3d` WASM (essential for refractive/transmissive props).
     - `quad`: headless Blender 5.2 Quadriflow remesh + high-to-low cage bake for dense organic sculpts.
   - **Dual-UV `xatlas` + MikkTSpace**: Packs non-overlapping `[0, 1]` UV islands into a separate attribute **`aBakeUv`** (preserving original `uv` so tiled textures and shader UV math evaluate 1:1), remaps *all* attributes via `xatlas` `xref`, and computes MikkTSpace `VEC4` tangents **strictly after** final triangulation and winding repair.
3. **`MaterialBakeIR` (WebGPU + TSL & WebGL2 Direct GPU PBR Evaluation)**:
   - **WebGPU + TSL First-Class Path (`three/webgpu`, `three/tsl`)**: Clones `MeshStandardNodeMaterial` / `MeshPhysicalNodeMaterial`, overrides `material.vertexNode` to output `vec4(aBakeUv * 2.0 - 1.0, 0.0, 1.0)` while preserving `positionLocal`/`positionWorld`/`normalWorld`, and binds **`material.mrtNode`** (`mrt({...})`) to sample `diffuseColor`, tangent-space normal, ORM, `emissive`, physical attributes, and coverage mask directly in one pass.
   - **WebGL2 PBR Path (`MeshStandardMaterial`, `MeshPhysicalMaterial`, `onBeforeCompile`, CSM, `ShaderMaterial`)**: Injects a post-user shader patch right before `#include <lights_physical_fragment>` using an **identity `viewMatrix`** (keeping `bumpMap` `dFdx`/`dFdy` valid) targeting a 5-attachment MRT `WebGLRenderTarget(w, h, { count: 5 })`: BaseColor+Alpha (`RGBA16F`), OpenGL `+Y` Tangent Normal (`RGBA16F`), ORM (`RGBA8`, R=AO/G=Rough/B=Metal), HDR Emissive (`RGBA16F` + `KHR_materials_emissive_strength`), and **Dedicated Binary Coverage Mask** (`R8`, never overloaded on alpha!). Custom `ShaderMaterial` / `MeshToonMaterial` bakes `gl_FragColor` to `KHR_materials_unlit`.
   - **Strict Linear & Jump-Flood Order**: Bake strictly with `renderer.toneMapping = THREE.NoToneMapping` and `samples: 0` (never hardware MSAA before dilation!) at 2x–4x SSAA $\rightarrow$ run `RGBA32F` (`FloatType`, never `HalfFloatType`) **Jump-Flood Algorithm (JFA)** dilation once per atlas (`11` passes @ 2K, `12` passes @ 4K) $\rightarrow$ downsample in linear space (re-normalizing normals!) $\rightarrow$ encode sRGB on BaseColor/Emissive only.
   - **GPU Ambient Occlusion & Unbakeable Analysis**: Optional `three-mesh-bvh` / `three-gpu-baker` hemisphere raytracing (64–256 rays/texel) packed into ORM Red; static GLSL/TSL AST + uniform scanner warns on view-dependent (`cameraPosition`), raymarched SDF, `gl_FragCoord`, and time-animated (`uTime`) terms.
4. **`HeadlessRecipe` (Deterministic Code $\rightarrow$ Headless Code Emitter)**:
   - Emits a standalone, zero-UI `.mjs` recipe + CLI command (`three2asset build <input.tsx|ts> --target ue5,unity,godot,roblox,web,usdz`) executing identically across interactive Studio exports, headless batch runs, and CI parity tests.

## Monorepo & Forward-Only Layer Architecture

Layers strictly enforce `types -> ir -> compilers -> runtime -> ui`:

```text
product/
  packages/types/       # Layer 0: Shared ports (IBakerRunner, IComputeOffload, IJobQueue, IArtifactStore), engine enums, QA schemas
  packages/ir/          # Layer 1: AssetIR, SkeletonIR, ClayMeshIR, MaterialBakeIR, HeadlessRecipe Zod/TS contracts
  packages/compilers/   # Layer 2: src/{sandbox,geometry,skeleton,baker,export} + unit/integration suites
  api/                  # Layer 3: Fastify REST + SSE stream + SQLite + local disk bundle service
  workers/              # Layer 3: node/ (Playwright Chromium WebGPU/ANGLE), blender/ (5.2 bpy), python/ (skeleton + FLIP QA)
  cli/                  # Layer 3: HeadlessRecipe standalone CLI
  web/                  # Layer 4: Next.js/Vite + Monaco + cross-origin sandbox + shared <View> diff inspector
```

## Multi-Engine Export Matrix & 1:1 Visual Parity Gates

`@gltf-transform` executes in strict order (`dedup -> flatten -> weld -> join -> tangents -> prune`) to emit one **Canonical Uncompressed GLB**, fanning out via `gltfpack 1.3` and headless Blender `5.2.3 LTS`:

| Target | Format | Coord / Units | Normal Map Y | Channel Packing | Flags & Hard Caps |
|---|---|---|---|---|---|
| **Unreal Engine 5 (5.4–5.6+)** | `.glb` (Interchange), `.usd` (MaterialX), `.fbx` | LH, +Z up, cm | **DirectX (-Y)** | **ORM** (`TC_Masks`, Linear) | `gltfpack -noq -kn -km -ke` (no native meshopt; pre-flip G for FBX, bundle Interchange G-flip preset for glTF) |
| **Unity 6 (`glTFast 6.2` / FBX)** | `.glb` (primary), `.fbx` + C# importer | LH, +Y up, m | **OpenGL (+Y)** | glTFast auto-swizzle; FBX URP (`R=Metal,A=Smooth`) / HDRP `MaskMap` | `gltfpack -kn -km -ke` (add `-cc` with `meshopt.decompress`; **NEVER `-cz` or `-tw`**) |
| **Godot 4 (4.3–4.6)** | `.glb` (`GLTFDocument`) | RH, +Y up, m | **OpenGL (+Y)** | **ORM** (`ORMMaterial3D`) | `gltfpack -noq -kn -km -ke` (core Godot lacks meshopt/quantization) |
| **Roblox Studio** | `.glb` (`SurfaceAppearance`) | RH, +Y up, studs (`x3.5714`) | **OpenGL (+Y)** | **Unpacked PNGs** (Color, Normal, Roughness, Metalness; no AO) | Core uncompressed GLB; `<= 20,000` tris/MeshPart; UV0 in `[0,1]`; `1024^2` PBR cap |
| **Web / Three.js (r187+)** | `.glb` | RH, +Y up, m | **OpenGL (+Y)** | **ORM** | `gltfpack -cc -kn -km -ke -tc color -tu normal,attrib -tl 2048` |
| **Apple / AR** | `.usdz` | RH, +Y up, m | **OpenGL (+Y)** | `UsdPreviewSurface` / MaterialX | Blender `5.2` `wm.usd_export` |

**14-View Automated Parity QA Gates** (6 orthographic cardinal + 8 perspective turntable @ 45 deg azimuth / 25 deg elevation under neutral studio HDRI + `THREE.NeutralToneMapping` / Khronos PBR Neutral):
- **NVIDIA FLIP** (`flip-evaluator`): mean `< 0.05` (same-renderer Three.js round-trip), `< 0.12` (cross-engine Blender/UE5/Godot).
- **Silhouette IoU**: `>= 0.99` (standard), `>= 0.97` (decimated/CSG).
- **Unlit Albedo $\Delta E_{00}$**: mean `< 1.5`, P95 `< 3.0`.
- **SSIM**: `>= 0.96`; **World Normal Angular Error**: mean `< 2.0 deg`, P95 `< 5.0 deg`.

## Risk Register, Cut Order & Milestones (`M0 -> M6`)

| Risk | Likelihood | Impact | Mitigation | Owner |
|---|---|---|---|---|
| TSL `vertexNode` + `positionNode` eval order breaks world-space noise | Medium | High | Test pinned `three/tsl` release early in `T1` with procedural world-noise fixture | `shader_baker_engineer` |
| UE5 Interchange double-flips or misses OpenGL->DirectX normal green channel | Medium | High | 1-mesh hemisphere normal smoke test in UE 5.5/5.6 (`E2`) before locking preset | `engine_export_engineer` |
| Chromium WebGPU `--enable-unsafe-webgpu` headless variance on Win/Linux | Medium | Medium | Dual WebGPU + ANGLE-Vulkan/GL-EGL launch probe asserting `RTX 5080` renderer | `backend_infra_engineer` |
| `xatlas` over-fragments noisy displaced clay meshes into excessive islands | High | Medium | Expose `texelsPerUnit` + Blender `quad` fallback (`Quadriflow` + cage bake) | `geometry_skeleton_engineer` |
| Malicious `useFrame` loops or raymarch shaders wedge local Chromium GPU | Medium | High | Virtualized `rAF` tick cap, triangle/VRAM budget guards, Playwright `route.abort` | `security_ci_engineer` |
| Colab CLI `G4` HTTP 503 / CU overspend interrupts batch burst | Medium | Medium | Auto-fallback to `L4` (24 GB) or `--attach` for 96 GB `G4`; enforce `colab_guard.py` CU floor & `colab stop` | `backend_infra_engineer` |

**Cut Order** (if scope or schedule tightens): Apple USDZ export -> Blender `quad` Quadriflow remesh mode -> `three-mesh-bvh` GPU AO pass -> Roblox auto-decimation -> Cloud-native Docker GPU kit.

| Milestone | Scope | Gate Owner -> Reviewer |
|---|---|---|
| `M0` | Discovery, governance, `AssetIR` contracts, threat baseline (`D1`, `D2`) | `technical_director` -> `owner` |
| `M1` | Compiler core: sandbox interception (`C1`) + `SkeletonIR`/`ClayMeshIR` (`C2`) | `technical_director` -> `qa_lead` |
| `M2` | Direct shader baker (`T1` WebGPU/TSL + WebGL2 + JFA) + 14-view QA (`T2`) | `technical_director` -> `qa_lead` |
| `M3` | Canonical GLB/`HeadlessRecipe` (`E1`) + multi-engine Blender/preset packs (`E2`) | `technical_director` -> `qa_lead` |
| `M4` | Local RTX 5080 Fastify/Playwright worker (`A1`) + Workbench UI (`A2`) | `technical_director` -> `qa_lead` |
| `M5` | Security stress tests, SSRF/TDR guards & full gold-set parity gate (`R1`) | `technical_director` -> `qa_lead` |
| `M6` | Self-hosted deployment, GPU health probe & cloud-pivot audit (`O1`) | `production_orchestrator` -> `owner` |
