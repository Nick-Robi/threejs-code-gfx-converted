# Three2Asset User Wiki

![Three2Asset Studio Workbench & Multi-Engine Compiler](../assets/promo/hero-launch-visual.png)

Welcome to **Three2Asset** — a local-first compiler and native desktop workbench that translates pure **Three.js**, **React Three Fiber (R3F)**, and **WebGPU / TSL** code directly into **1:1 textured, game-engine-ready 3D assets** (`.glb`, `.fbx`, `.usd`, `.usdz`, and strictly typed React 19 / R3F v9 `.tsx` components).

Instead of guessing textures with an image generator, Three2Asset runs your actual scene code in an offline headless browser, extracts exact surface geometry and a 3-tier proto-skeleton (`SkeletonIR`), bakes every shader channel linearly on your GPU (`MaterialBakeIR` with `RGBA32F` Jump-Flood dilation and SSAA), packages ready-to-import bundles for **seven target presets** (UE5, Unity 6, Godot 4, Roblox, Web, R3F `.tsx`, and Apple USDZ), and proves visual accuracy with automated **14-view NVIDIA FLIP parity QA**.

> **Start with the page you need:** you do not need to read the entire wiki top to bottom. Use the 5-minute Quick Start below, then open the guide that matches your current task.

## Wiki Navigation

| Guide | What You Will Learn | Read This When... |
|---|---|---|
| [**Quick Start (This Page)**](README.md) | Prerequisites, `three2asset probe`, your first conversion, output folder anatomy, and verified gold, 320-case corpus, and 16 real-world flagship showcases. | You are running Three2Asset for the first time. |
| [**01 — Studio Workbench Guide**](01-Studio-Workbench-Guide.md) | The redesigned `t2a-studio` DCC interface (Geist typography, Hardware & Toolchain Health popover, 1:1 Parity Pipeline Rail, line-number code gutter, Proto-Skeleton X-Ray, split-wipe Magma FLIP diff, UV swatch selector, `R3F (.tsx)` target toggle, HiDPI `--scale` capture, and Colab G4/L4 offload). | You want to inspect, tweak, and bake assets visually in `t2a-studio`. |
| [**02 — CLI & REST API Reference**](02-CLI-and-REST-API-Reference.md) | Every `three2asset` subcommand and flag (`convert`, `probe`, `gold-suite`, `serve`, `emit-colab-batch`), `--targets r3f`, automatic multi-file import walking, `POST /api/jobs` `extraFiles`, env vars, and all `/api/*` REST + SSE endpoints. | You are scripting pipelines, running CI, or driving `t2a-server` over HTTP. |
| [**03 — Authoring Three.js & WebGPU/TSL**](03-Authoring-Threejs-and-WebGPU-TSL.md) | Entry shapes, the full pinned offline package catalog (`@react-three/drei`, `three-stdlib`, `three-custom-shader-material`, `simplex-noise`, `maath`, 22 `three/addons/*` modules), native local `./` & `../` imports, TSL PBR nodes, `onBeforeCompile`, `userData` studio tags, and unbakeable diagnostics. | You are writing or adapting `.js`/`.ts` scenes for clean 1:1 conversion. |
| [**04 — React Three Fiber Guide**](04-React-Three-Fiber-Guide.md) | Bare components vs `<Canvas>` (both WebGL2 and WebGPU/TSL), first-class `@react-three/drei` with automatic studio filtering & `TransformControls` child preservation, native multi-file local imports, freezing `useFrame`, and exporting typed React 19 / R3F v9 `.tsx` components (`--targets r3f`). | Your source asset is written in React Three Fiber (`.tsx`/`.jsx`) or you want typed R3F output. |
| [**05 — Game Engine Import Guides**](05-Game-Engine-Import-Guides.md) | Step-by-step import instructions for **Unreal Engine 5**, **Unity 6 (`glTFast 6.2` & FBX)**, **Godot 4**, **Roblox Studio**, **Web / Three.js**, **React Three Fiber (`.tsx`)**, and **Apple USDZ**. | You have an output bundle and want to import it into your game engine or app with zero normal/material bugs. |
| [**06 — Visual Parity QA & Troubleshooting**](06-Visual-Parity-QA-and-Troubleshooting.md) | Reading the 14-view FLIP / IoU / CIEDE2000 / SSIM / World Normal gates, Blender mesh audits, verified benchmark numbers across 344 fixtures, and fixing GPU fallback, Z-fighting, UV seams, and shader color-space issues. | A parity gate fails, a texture looks off, or a local tool isn't detected. |

---

## How Three2Asset Works

![Three2Asset Direct Compilation Pipeline](../assets/promo/pipeline-architecture-diagram.png)

*(Vector source available at [pipeline-architecture-diagram.svg](../assets/promo/pipeline-architecture-diagram.svg).)*

```mermaid
flowchart LR
  A["Three.js / R3F / WebGPU+TSL Code<br/>(+ Local ./ and ../ Imports)"] --> B["oxc AST Analyzer & Transpiler"]
  B --> C["Offline Chromium Sandbox<br/>14-View Reference Capture<br/>& Scene Extraction"]
  C --> D["t2a-geom<br/>Winding Repair · Dual-UV Atlas<br/>MikkTSpace Tangents · 3-Tier SkeletonIR"]
  D --> E["Hybrid GPU Baker (t2a-gpu)<br/>Shader AOVs -> wgpu BVH AO<br/>RGBA32F JFA Dilation -> Linear SSAA"]
  E --> F["Canonical GLB + Multi-Engine Packs<br/>UE5 · Unity 6 · Godot 4 · Roblox · Web · R3F (.tsx) · USDZ"]
  F --> G["14-View Parity QA (t2a-qa)<br/>FLIP · IoU · dE00 · SSIM · Normals"]
```

Key architectural guarantees:
- **100% Offline Sandbox:** Untrusted user code runs on an ephemeral `127.0.0.1` loopback server with Chromium network blocking (`--host-resolver-rules` + CDP `Fetch.requestPaused`). External URLs are blocked automatically, while local `./` and `../` modules resolve natively.
- **Deterministic Reproducibility:** Every run locks `--seed`, `--freeze-time`, `--freeze-frame`, and writes `recipe.json`, `reproduce.ps1`, `reproduce.sh`, `manifest.json`, and a deterministic `asset-bundle.zip`.
- **Linear PBR Math:** Textures bake with `NoToneMapping` and `msaa_samples = 0`, dilate in `RGBA32F` via Jump-Flood Algorithm (JFA) on native `wgpu`, downsample linearly (re-normalizing normal vectors), and encode sRGB only on BaseColor and Emissive maps.

---

## Prerequisites

| Requirement | Status | Notes |
|---|---|---|
| **Rust toolchain (`cargo`, Rust 1.85+)** | Required to build from source | Builds the 11-crate workspace (`three2asset` CLI + `t2a-studio` desktop app). |
| **Hardware GPU (Vulkan / DX12 / Metal)** | Strongly recommended | Used by native `wgpu` for BVH Ambient Occlusion, JFA dilation, SSAA downsampling, and the Studio 3D viewport. |
| **Chromium, Google Chrome, or Microsoft Edge** | Required | Auto-discovered from `T2A_CHROME_PATH`, `CHROME_PATH`, Playwright caches (`ms-playwright`), or system browser installs. |
| **`gltfpack` 1.3 (meshoptimizer)** | Optional (recommended) | Auto-discovered from `T2A_GLTFPACK_PATH`, `PATH`, or `~/.local/bin/gltfpack(.exe)`. Needed for optimized UE5/Unity/Godot/Web/R3F/Roblox `.glb` presets. |
| **Blender 5.2 LTS (`5.2.3 LTS`)** | Optional (recommended) | Auto-discovered from `T2A_BLENDER_PATH`, `PATH`, or `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe`. Needed for `.fbx`, `.usd`, `.usdz`, Roblox decimation/stud scaling, `quad` remeshing, and `asset_audit.py` mesh checks. |

> **Tip:** Even without Blender or `gltfpack`, Three2Asset still runs full conversions, produces `canonical/asset.glb`, exports `presets/r3f/` (`asset_r3f.glb` + `<AssetName>.tsx`), packs UE5/Unity/Roblox textures + import scripts, and runs 14-view Parity QA. Pass `--no-blender` anytime you want a fast pure-Rust + Chromium run.

---

## 5-Minute Quick Start

### Step 1 — Build the CLI and Desktop Studio

From the repository root:

```powershell
cargo build --release -p t2a-cli -p t2a-studio
```

This creates two native binaries:
- `target/release/three2asset` (or `target\release\three2asset.exe` on Windows) — CLI & REST/SSE server
- `target/release/t2a-studio` (or `target\release\t2a-studio.exe` on Windows) — Native Rust DCC Desktop Studio

*(Optional)* Add `target/release` to your `PATH` (or invoke the binaries directly as shown below).

### Step 2 — Probe Your Machine

Verify that Three2Asset detects your GPU, Chromium, `gltfpack`, and Blender:

```powershell
.\target\release\three2asset.exe probe
```

```bash
# macOS / Linux
./target/release/three2asset probe
```

Example output:

```text
Three2Asset Environment Probe (2026-12-09T00:24:27.290Z)
  Native wgpu GPU  : NVIDIA GeForce RTX 5080 (Vulkan: NVIDIA GeForce RTX 5080, maxTex=16384)
  Chromium WebGPU  : webgpu=true webgl2=true (ANGLE (NVIDIA, Vulkan 1.3.0, ...))
  gltfpack 1.3     : C:\Users\you\.local\bin\gltfpack.exe
  Blender 5.2 LTS  : C:\Program Files\Blender Foundation\Blender 5.2\blender.exe (Blender 5.2.3 LTS)
  Pure-Rust QA/Lap : qa=true laplacian=true
  Ready Locally    : true
```

As long as **`Ready Locally : true`**, you can convert scenes immediately. If Chromium reports `SwiftShader` or `unavailable`, see [06 — Visual Parity QA & Troubleshooting](06-Visual-Parity-QA-and-Troubleshooting.md#1-gpu-fallback-or-missing-hardware-adapter).

### Step 3 — Run Your First Conversion

Convert the built-in React Three Fiber turret fixture (`01-kitbash-turret.tsx`) into a complete multi-engine bundle:

```powershell
.\target\release\three2asset.exe convert product\fixtures\01-kitbash-turret.tsx --out .\out\turret
```

```bash
# macOS / Linux
./target/release/three2asset convert product/fixtures/01-kitbash-turret.tsx --out ./out/turret
```

Want to convert a real-world-photo R3F fixture (using `@react-three/drei` and a local `./rw_kit.js` import) **and** emit a strictly typed React 19 / R3F v9 `.tsx` component?

```powershell
.\target\release\three2asset.exe convert product\fixtures\real-world\02-apollo-astronaut-suit.tsx `
  --out .\out\apollo-suit --res 1024 --targets canonical-glb,r3f,unity,ue5
```

Or try a WebGPU + TSL procedural crystal shader with GPU vertex displacement:

```powershell
.\target\release\three2asset.exe convert product\fixtures\03-tsl-webgpu-crystal.js --out .\out\crystal --res 1024
```

Live stage progress prints to `stderr`, and when finished a clean JSON summary prints to `stdout`:

```json
{
  "assetId": "01-kitbash-turret-ef5f4f024316",
  "assetName": "01-kitbash-turret",
  "bundleZip": "./out/turret/asset-bundle.zip",
  "bundleZipSha256": "...",
  "canonicalGlb": "./out/turret/canonical/asset.glb",
  "durationMs": 27409.3,
  "flipMean": 0.0176,
  "materials": 10,
  "parityPassed": true,
  "rendererMode": "r3f",
  "silhouetteIoUMin": 0.99998,
  "triangles": 908,
  "warnings": [],
  "worldNormalMeanDeg": 0.39
}
```
*(Representative `1024px` `2x SSAA` summary for `01-kitbash-turret.tsx`; `durationMs` and paths vary by machine and selected `--targets`.)*

### Step 4 — Understand the Output Folder

Every conversion writes a self-contained directory:

```text
out/turret/
├── canonical/
│   ├── asset.glb                    # Uncompressed glTF 2.0 source of truth (TEXCOORD_0=aBakeUv, TEXCOORD_1=uv, TANGENT, proto-skeleton nodes)
│   ├── asset-ir.json                # Complete AssetIR (SkeletonIR + ClayMeshIR + MaterialBakeIR + StudioFilterSummary)
│   ├── skeleton-ir.json             # 3-tier proto-skeleton hierarchy, analytical spines, Laplacian joints & symmetry pairs
│   └── blender-audit.json           # Blender 5.2 asset_audit.py geometry & material audit (emitted when Blender runs)
├── textures/                        # JFA-dilated linear/sRGB canonical PBR PNGs per material
├── presets/
│   ├── export_report.json           # Blender 5.2 round-trip verification summary (emitted when Blender runs)
│   ├── ue5/                         # asset_ue5_interchange.glb, asset_ue5.fbx, asset_ue5.usd, ue5_interchange_import.py, textures/T_*_Normal_DX.png & T_*_ORM.png
│   ├── unity/                       # asset_unity_gltfast.glb, asset_unity.fbx, Three2AssetImportPostprocessor.cs, URP MetallicSmoothness & HDRP MaskMap
│   ├── godot/                       # asset_godot.glb (-noq -kn -km -ke)
│   ├── roblox/                      # asset_roblox.glb (+ asset_roblox_opt.glb, <=20k tris/part, studs), unpacked SurfaceAppearance PNGs (<=1024px)
│   ├── web/                         # asset_web.glb (meshopt + KTX2, 2048px cap)
│   ├── r3f/                         # asset_r3f.glb (-cc -noq) + <AssetName>.tsx typed React 19 / R3F v9 useGLTF component (when r3f target is selected)
│   └── usdz/                        # asset.usdz (Blender 5.2 UsdPreviewSurface)
├── heatmaps/                        # view_00_flip_magma.png .. view_13_flip_magma.png (excluded from asset-bundle.zip)
├── qa-work/                         # Raw 14-view ref/ and candidate/ captures (excluded from asset-bundle.zip)
├── qa-contact-sheet.png             # 14-view Ref | Baked | FLIP Magma visual summary sheet
├── parity-report.json               # Full per-view & aggregate QA metrics and gate verdicts
├── recipe.json                      # Deterministic HeadlessRecipe metadata
├── reproduce.ps1                    # One-click Windows PowerShell reproduce script
├── reproduce.sh                     # One-click POSIX shell reproduce script
├── manifest.json                    # SHA-256 checksums of every allowlisted deliverable file
└── asset-bundle.zip                 # Deterministic archive of allowlisted deliverables (canonical/, textures/, presets/, top-level metadata & QA summary)
```

### Step 5 — Inspect Visually in Desktop Studio

Open the job you just built directly inside the native Rust DCC workbench:

```powershell
.\target\release\t2a-studio.exe --job-dir .\out\turret --fixture 01-kitbash-turret
```

Or launch Studio with no arguments to pick a fixture, edit code live, and click **Translate & Bake**:

```powershell
.\target\release\t2a-studio.exe
```

---

## Built-In Gold & Hero Fixtures

Three2Asset ships 8 core gold + hero fixtures under `product/fixtures/` covering every supported authoring style. At `1024px` `2x SSAA`, **7/8 pass strict 14-view parity** with **`oob=0` on 8/8** (the 8th, `04-shader-stylized-orb`, intentionally includes view-dependent `cameraPosition` Fresnel to verify `T2A_UNBAKEABLE_VIEW_DEPENDENT` diagnostics):

| Fixture ID | File | Mode | Verified Parity | What It Demonstrates |
|---|---|---|---|---|
| `01-kitbash-turret` | `01-kitbash-turret.tsx` | R3F (`<Canvas>`) | **PASS** | Articulated pivot hierarchy, Lathe/Extrude/Cylinder spines, mirrored `-X` wing winding repair, clearcoat, `CanvasTexture`, UV repeat/offset, and auto-stripped studio floor/lights/grid. |
| `02-procedural-relic` | `02-procedural-relic.js` | WebGL2 | **PASS** | `MeshStandardMaterial` + `onBeforeCompile` 3D procedural marble/gold veins, roughness/metalness variation, HDR emissive runes, and vertex displacement. |
| `03-tsl-webgpu-crystal` | `03-tsl-webgpu-crystal.js` | WebGPU + TSL | **PASS** | `MeshPhysicalNodeMaterial` with TSL `positionNode` displacement, `colorNode`, `roughnessNode`, `metalnessNode`, `emissiveNode`, clearcoat, and iridescence. |
| `04-shader-stylized-orb` | `04-shader-stylized-orb.js` | WebGL2 (Unlit) | Diagnostic test | Custom `THREE.ShaderMaterial` with `cameraPosition` Fresnel and `uTime`, testing `KHR_materials_unlit` baking and unbakeable diagnostics. |
| `05-instanced-flora` | `05-instanced-flora.js` | WebGL2 | **PASS** | `InstancedMesh` + `instanceColor`, `TubeGeometry` (`CatmullRomCurve3`) analytical spines, and `alphaTest` cutout foliage. |
| `06-bare-r3f-lantern` | `06-bare-r3f-lantern.tsx` | R3F (Bare) | **PASS** | Bare default-exported component (auto-wrapped in `<Canvas>`), `MeshPhysicalMaterial` glass transmission, and HDR emissive filament core. |
| `07-abyssal-sunken-galleon` | `07-abyssal-sunken-galleon.js` | WebGPU + TSL | **PASS** (`FLIP 0.0037`, `Norm 0.37°`) | High-poly (~51k tri) procedural sunken wooden galleon, internal ribs, bronze cannons, tattered sails, kelp, coral, and sculpted manta ray. |
| `08-wasteland-war-interceptor` | `08-wasteland-war-interceptor.js` | WebGPU + TSL | **PASS** (`FLIP 0.0037`, `Norm 0.34°`) | High-poly (~48k tri) procedural desert war-buggy with tubular roll-cage, wishbone coilover suspension, `InstancedMesh` tire lugs, and supercharged V8. |

Run all 8 built-in fixtures as a single automated regression sweep:

```powershell
.\target\release\three2asset.exe gold-suite --out-dir .\out\gold-suite --res 1024
```

---

## Verified 320-Case Corpus & 16 Real-World Flagship Showcase

![Three2Asset 8-Category Pure-Math Asset Showcase](../assets/promo/category-showcase-grid.png)

Beyond the 8 built-in gold fixtures, Three2Asset is stress-tested across **336 additional pure-math assets** spanning 8 real-world and game-dev categories (`humanoids`, `vehicles`, `plants`, `environments`, `buildings`, `animals`, `machinery`, and `fantasy`):

### 1. 320-Case 8-Category Corpus (`product/fixtures/corpus/`)

- **Composition:** 40 procedural assets × 8 categories (`128` WebGPU+TSL — `112` JS factories + `16` bare R3F + WebGPU/TSL — `112` WebGL2 JS factories, and `80` WebGL2 R3F — `48` bare + `32` `<Canvas>`, totaling **96 R3F `.tsx` fixtures** including `@react-three/drei`), sharing modular local libraries under `product/fixtures/corpus/lib/`.
- **Measured Sweep Results (`scratch/corpus-sweep/report.json`, `1024px`, `2x SSAA`):**
  - **320 / 320 converted (`100%`)** with **0 UV out-of-bounds** and **0 skeleton out-of-bounds**
  - **320 / 320** pass NVIDIA FLIP, SSIM, Silhouette IoU, and World Normal Error gates
  - **84 / 84** unique archetypes pass Blender 5.2 `asset_audit.py`
  - **295 / 320 (`92.19%`)** pass every strict 14-view gate simultaneously (corpus averages: `FLIP 0.0035`, `IoU min 0.99995`, `SSIM 0.9988`, `Normal 0.33°`, `dE00 0.21`)

### 2. 16 Real-World Photo → Pure-Math Flagships (`product/fixtures/real-world/`)

![Real-World Reference Photo to Pure-Math 3D Conversion Showcase](../assets/promo/real-world-photo-to-3d.png)

Each of the 8 categories pairs **two reference-photo reconstructions** built purely from Three.js / WebGPU+TSL math and React Three Fiber (all sharing `./rw_kit.js`, which transitively imports `../corpus/lib/geom_kit.js`): one WebGPU+TSL `.js` factory and one bare R3F `.tsx` component (7 using `@react-three/drei` `RoundedBox` / `Instances`, `07` & `08` also importing `simplex-noise`, and `16` pure bare R3F).

- **Measured Results (`scratch/real-world-conversions/report.json`, `1024px`, `2x SSAA`):** **16 / 16 converted**, **16 / 16 strict 14-view Parity PASS**, **16 / 16 Blender `asset_audit.py` PASS**, **16 / 16 zero skeleton OOB**, and **16 / 16 exported R3F `.tsx`** (plus **24 / 24** R3F `.tsx` outputs across real-world + gold fixtures pass `tsc --strict`).

| # | Category | Fixture (`product/fixtures/real-world/`) | Mode | Tris | FLIP Mean | Normal Err | Parity & Blender |
|---|---|---|---|---:|---:|---:|---|
| 01 | Humanoids | `01-medieval-plate-knight.js` — Etched Gothic Field Plate Armor | WebGPU+TSL | 9,064 | `0.0040` | `0.39°` | PASS / PASS |
| 02 | Humanoids | `02-apollo-astronaut-suit.tsx` — Apollo A7L Lunar EVA Spacesuit | R3F + Drei | 12,222 | `0.0017` | `0.39°` | PASS / PASS |
| 03 | Vehicles | `03-vintage-sport-biplane.js` — Arrow Sport A2-60 Radial Biplane | WebGPU+TSL | 6,252 | `0.0019` | `0.36°` | PASS / PASS |
| 04 | Vehicles | `04-classic-steam-locomotive.tsx` — BR 9F 92220 Evening Star Locomotive | R3F + Drei | 7,052 | `0.0031` | `0.32°` | PASS / PASS |
| 05 | Plants | `05-solitary-oak-tree.js` — Frosted Solitary Winter Meadow Oak | WebGPU+TSL | 15,500 | `0.0039` | `0.41°` | PASS / PASS |
| 06 | Plants | `06-potted-bonsai-pine.tsx` — Glazed Ceramic Potted Bonsai | R3F + Drei | 9,996 | `0.0020` | `0.37°` | PASS / PASS |
| 07 | Environments | `07-icelandic-basalt-seastack.js` — Valahnukamol Basalt Sea Stack | WebGPU+TSL | 2,952 | `0.0035` | `0.40°` | PASS / PASS |
| 08 | Environments | `08-ibiza-cliff-beach-cove.tsx` — Pou des Lleo Coastal Cliff & Beach Cove | R3F + Drei | 3,392 | `0.0024` | `0.24°` | PASS / PASS |
| 09 | Buildings | `09-coastal-stone-lighthouse.js` — Saint-Martin-de-Re Harbor Lighthouse | WebGPU+TSL | 4,080 | `0.0031` | `0.30°` | PASS / PASS |
| 10 | Buildings | `10-kofukuji-wooden-pagoda.tsx` — Kofuku-ji Five-Story Timber Pagoda | R3F + Drei | 6,196 | `0.0019` | `0.20°` | PASS / PASS |
| 11 | Animals | `11-green-sea-turtle.js` — Pacific Green Sea Turtle | WebGPU+TSL | 4,772 | `0.0020` | `0.39°` | PASS / PASS |
| 12 | Animals | `12-great-horned-owl.tsx` — Joshua Tree Great Horned Owl | R3F + Drei | 3,656 | `0.0022` | `0.38°` | PASS / PASS |
| 13 | Machinery | `13-stationary-steam-engine.js` — Fitchburg 150 HP Horizontal Mill Engine | WebGPU+TSL | 5,960 | `0.0047` | `0.31°` | PASS / PASS |
| 14 | Machinery | `14-stal-steam-turbine.tsx` — STAL Double-Rotation Steam Turbine | R3F + Drei | 7,552 | `0.0020` | `0.35°` | PASS / PASS |
| 15 | Fantasy | `15-gothic-longsword.js` — 15th-Century Hand-and-a-Half Longsword | WebGPU+TSL | 1,740 | `0.0006` | `0.40°` | PASS / PASS |
| 16 | Fantasy | `16-gilded-arcane-chalice.tsx` — Engraved Ceremonial Pewter Chalice | R3F (Bare) | 2,784 | `0.0038` | `0.38°` | PASS / PASS |

See [06 — Visual Parity QA & Troubleshooting](06-Visual-Parity-QA-and-Troubleshooting.md#verified-benchmark-results) for the full per-category breakdown and gate thresholds.

---

**Next:** [01 — Studio Workbench Guide →](01-Studio-Workbench-Guide.md)
