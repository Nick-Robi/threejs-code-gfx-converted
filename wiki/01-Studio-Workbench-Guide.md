# 01 — Studio Workbench Guide

[← Wiki Home](README.md) · **Next:** [02 — CLI & REST API Reference →](02-CLI-and-REST-API-Reference.md)

**`t2a-studio`** is Three2Asset's native Rust desktop workbench built on `egui` and `wgpu` (`Vulkan` / `DX12` / `Metal`). Designed in the **Precision Foundry** DCC theme — bundled SIL OFL **Geist** and **Geist Mono** typography (non-ligature code & telemetry rendering), neutral obsidian/graphite surfaces (`#0D0E10` canvas, `#141518` panels, `#181A1E` cards) aligned to `product/brand/tokens.json`, Machined Engineering Bronze (`#E5A040`) primary actions, and Ice-Slate (`#7DB4D8`) signals — it scales responsively down to **`1080×680`**.

![Three2Asset Studio Workbench Overview](../assets/promo/hero-launch-visual.png)

---

## Launching Studio

### Interactive Desktop Mode

```powershell
# Launch with the default fixture (01-kitbash-turret)
.\target\release\t2a-studio.exe

# Launch with a specific built-in fixture preloaded in the editor
.\target\release\t2a-studio.exe --fixture 03-tsl-webgpu-crystal

# Launch and immediately inspect a previously baked job folder
.\target\release\t2a-studio.exe --job-dir .\out\turret --fixture 01-kitbash-turret

# Customize window size and local SQLite/artifact data directory
.\target\release\t2a-studio.exe --width 1600 --height 960 --data-dir .\my-studio-data

# Capture crisp 2x HiDPI offscreen proof screenshots (2880x1800) without opening a window
.\target\release\t2a-studio.exe --capture-dir .\captures --job-dir .\out\turret --fixture 01-kitbash-turret --scale 2.0
```

### Launch Options

| Flag | Default | Description |
|---|---|---|
| `--fixture <ID>` | `01-kitbash-turret` | Preloads a fixture from `product/fixtures/` into the Code Studio editor. |
| `--job-dir <DIR>` | *(none)* | Immediately loads an existing conversion output directory (containing `canonical/asset.glb`, `parity-report.json`, `textures/`, etc.). |
| `--data-dir <DIR>` | `./.t2a-studio-data` | Where Studio stores its SQLite job history database (`t2a-jobs.sqlite3`) and baked job artifacts (`artifacts/`). |
| `--width <PX>` | `1440` | Initial logical window width (minimum interactive size `1080×680`; side panels compact automatically below `1200 px`). |
| `--height <PX>` | `900` | Initial logical window height. |
| `--scale <FACTOR>` | `1.0` | HiDPI pixel-scale multiplier (`0.5` – `4.0`) for `--capture-dir` headless PNG renders (e.g. `--scale 2.0` renders `2880×1800` at `1440×900` logical layout). |
| `--capture-dir <DIR>` | *(none)* | **Headless screenshot mode.** Renders 4 offscreen PNG proof views (`studio-rust-viewport.png`, `studio-rust-skeleton.png`, `studio-rust-diff.png`, `studio-rust-uv.png`) and exits without opening a window. |

---

## Workbench Layout

```text
┌──────────────────────────────────────────────────────────────────────────────────────┐
│ 44px HEADER: [Prism] Three2Asset Studio | [Fixture Dropdown] | [Health Pill]         │
│                                [History (N)] [Colab G4/L4] [▶ Translate & Bake]      │
├───────────────────────┬─────────────────────────────────────┬────────────────────────┤
│ LEFT PANE (resizable) │ CENTER WORKSPACE                    │ RIGHT PANE (resizable) │
│                       │ Pipeline Rail:                      │                        │
│ Code Studio   [Open]  │  Code -> Geometry -> PBR -> 14-QA   │ • Job History (toggle) │
│  • Capability Chips   │ Segmented Tabs:                     │ • Parity QA Scorecard  │
│  • Unbakeable Alerts  │  [3D Viewport] [Skeleton X-Ray]     │ • Bake & Export        │
│  • Line-Number Gutter │  [1:1 Parity Diff] [UV Atlas & PBR] │   (incl. R3F (.tsx))   │
│    + Syntax Editor    │  [Outputs & Recipe]                 │ • Pipeline Telemetry   │
│                       │                                     │                        │
│ Scene Filter          │   Live wgpu Viewport / Split Wipe   │                        │
│  • Asset Meshes       │   + Magma Scale Bar / UV Canvas /   │                        │
│  • Studio Excluded    │   Grouped Outputs & CLI Repro       │                        │
└───────────────────────┴─────────────────────────────────────┴────────────────────────┘
```

All side panes are resizable by dragging their vertical dividers (`250–500 px` left, `268–440 px` right).

---

## Top Header Bar (44 px)

1. **Translation Prism Mark & Wordmark** — Geometric isometric **Translation Prism** icon (Ice-Slate code facet, Titanium Pearl `AssetIR` top facet, Machined Bronze PBR output facet) paired with **Three2Asset Studio**.
2. **Fixture Selector Dropdown** — Loads any of the 8 built-in gold + hero fixtures with a quick badge (`R3F`, `WebGL2`, `WebGPU+TSL`, `51k · TSL`, `48k · TSL`). Hover an entry to see its full title.
3. **Honest Hardware & Toolchain Health Trigger + Popover** — A single color-coded health pill summarizes your workstation status without hiding fallbacks:
   - **Emerald `wgpu <GPU> · Ready`** — Native `wgpu`, hardware Chromium WebGPU, Blender LTS, and `gltfpack 1.3` are all ready.
   - **Amber `WebGPU (SW)`** — Chromium WebGPU fell back to a software adapter (e.g. SwiftShader); conversions still work, but hover/click to diagnose hardware acceleration.
   - **Amber `wgpu (SW)` / `Tools Partial` / `Hardware Unprobed`** — Native software adapter or missing optional Blender/`gltfpack` binary.
   - **Crimson `wgpu Offline` / `WebGPU Offline`** — Required GPU/browser adapter unavailable.
   - **Ice-Slate `Probing GPU...`** — Initial or manual probe in flight.
   - **Click the pill** to open the **Hardware & Toolchain Health** popover inspecting five rows — `Native wgpu`, `Chromium WebGPU`, `Blender LTS`, `gltfpack 1.3`, and `14-View FLIP QA` (`PURE RUST`) — plus a **`Reprobe Hardware`** button. Press `Esc` or click outside to close.
4. **`History (N)`** — Toggles the **Job History** card at the top of the right pane so you can reload any past SQLite conversion in one click.
5. **`Colab G4/L4`** — Opens the [Colab Ephemeral G4 / L4 Batch Offload modal](#colab-g4--l4-batch-offload-modal).
6. **`Translate & Bake`** *(switches to **`Cancel Bake`** while running)* — Enqueues the current editor code with your chosen bake settings and streams progress live to Pipeline Telemetry. When complete, Studio automatically loads the finished `.glb`, textures, skeleton, and 14-view QA captures into all tabs.

---

## Left Pane — Code Studio & Scene Filter

### Code Editor, Line-Number Gutter & Live AST Capabilities

- Click **`Open`** to load any `.js`, `.mjs`, `.jsx`, `.ts`, or `.tsx` file from disk; the header displays `<filename> · <N>L` (compacting to `<N>L` when the pane is narrow).
- **Line-Number Code Gutter:** Dedicated monospace gutter synced to the syntax-highlighted editor, with a 2 px Machined Bronze active-line rail, highlighted active row band, and independent vertical + horizontal scrolling.
- Every keystroke re-runs the native Rust `oxc` AST analyzer (`analyze_code_capabilities`) with zero network calls or build steps.
- **Capability Chips** summarize what Three2Asset detected in your code:
  - Renderer mode chip: **`WebGPU+TSL`**, **`R3F`**, or **`WebGL2`**
  - Feature chips: `onBeforeCompile`, `InstancedMesh`, `BatchedMesh`, `Clearcoat`, `Transmission`, `Displacement`, `AlphaTest`, `CanvasTex`, `ShaderMat`
  - Analytical proto-skeleton spine chips: `Spine:Tube`, `Spine:Lathe`, `Spine:Cylinder`, `Spine:Capsule`, `Spine:Cone`, `Spine:Extrude`
- **Unbakeable Diagnostics Banner** — If your code uses view-dependent Fresnel (`cameraPosition`), screen-space coordinates (`gl_FragCoord`), raymarching, `uTime`/`useFrame`, or `ShaderMaterial`, an amber warning box lists exact diagnostic codes (`T2A_UNBAKEABLE_*`) inline **before** you bake. See [03 — Authoring Three.js & WebGPU/TSL](03-Authoring-Threejs-and-WebGPU-TSL.md#fixing-unbakeable-shader-diagnostics) to resolve them.

> **Multi-file projects note:** Studio's inline editor edits a single source buffer. If your scene imports local sibling modules (`./parts/Wheel.tsx`, `../lib/kit.js`), run **`three2asset convert <INPUT>`** (which walks relative `./` and `../` imports automatically) or send `extraFiles` via **`POST /api/jobs`**, then open the finished folder in Studio via `--job-dir`.

### Scene Filter

Three2Asset automatically separates your **actual 3D asset** from **stage props** (lights, cameras, helpers, Drei staging helpers, studio floor planes, shadow catchers, and skyboxes).

After a bake completes (or when a job is loaded), the collapsible **`Scene Filter`** section lets you inspect and override every node:
- **`Include invisible nodes`** — Normally nodes with `visible = false` are skipped; check this to include them.
- **`Asset Meshes (N)`** — Nodes included in the export. Uncheck any node to force-exclude it on the next bake.
- **`Studio Excluded (N)`** — Stage/helper nodes automatically filtered out. Check any node to force-include it (for example, if your asset includes an architectural floor slab that looked like a studio backdrop).
- Hover any checkbox to see the exact classification reason and rule type (`Deterministic`, `Heuristic`, or `Override`).
- Click **`Reset`** whenever you want to clear manual checkbox overrides.

---

## Center Workspace — Pipeline Rail & 5 Inspection Tabs

### 1:1 Parity Pipeline Rail

Directly above the tab strip sits the live **Pipeline Rail** (`Code -> Geometry -> PBR Bake -> 14-View QA`):
- **`Code`** — Shows detected mode (`TSL`, `R3F`, or `GL2`); turns green once parsed cleanly or crimson on syntax error.
- **`Geometry`** — Shows triangle count (e.g. `12.2k`); click to jump straight to **`3D Viewport`**.
- **`PBR Bake`** — Shows baked material count (e.g. `6m`); click to jump to **`UV Atlas & PBR`**.
- **`14-View QA`** — Shows `14/14` (emerald) or `FAIL` (crimson); click to jump to **`1:1 Parity Diff`**.
- Stage indicator dots update live while a bake runs: hollow gray = Idle, solid Bronze dot on tinted Bronze pill = Active, Emerald = Pass, Crimson = Fail.

Below the rail, a concentric segmented control switches between the 5 workspace tabs: **`3D Viewport`**, **`Skeleton X-Ray`**, **`1:1 Parity Diff`**, **`UV Atlas & PBR`**, and **`Outputs & Recipe`**.

---

### Tab 1: 3D Viewport

A native `wgpu` 3D preview of `canonical/asset.glb` rendered in real time.

- **Shading Modes:**
  - **`PBR Neutral`** — Physically based rendering under neutral studio lighting (default).
  - **`Wireframe`** — Polygon triangle edges (uses hardware `POLYGON_MODE_LINE` when supported).
  - **`World Normal`** — World-space surface normals encoded as RGB so you can spot creases, smoothing breaks, or inverted faces instantly.
  - **`Flat Clay`** — Unshaded matte clay look for pure silhouette and topology inspection.
- **Toolbar Controls:**
  - **`Grid`** — Toggles the ground reference plane at `Y = 0`.
  - **`Reset`** — Re-frames the camera tightly around the asset's bounding box.
  - **`EV` slider (`0.30` – `2.20`)** — Adjusts viewport exposure (automatically wraps to a second row on compact widths `< 580 px`).
- **HUD Overlay (top-left):** Displays `Asset`, `Tris · Meshes`, `Mats · Verts`, and active `Mode · wgpu v30`.

#### Viewport Mouse Controls

| Action | Control |
|---|---|
| **Orbit** | Left-click + drag (`LMB`) |
| **Pan** | Right-click + drag (`RMB`), Middle-click + drag (`MMB`), or `Shift` + Left-click drag |
| **Zoom** | Mouse wheel scroll |
| **Reset Camera** | Double-click inside viewport (or click **`Reset`**) |

---

### Tab 2: Skeleton X-Ray

Displays the same interactive 3D viewport with Three2Asset's **3-tier `SkeletonIR` X-Ray overlay** drawn through the mesh. In `PBR Neutral` mode, viewport exposure automatically dims to `0.72` so skeleton lines remain crisp.

- **`X-Ray Layers` Strip:**
  - **`Hierarchy`** *(Ice-Slate)* — Exact `THREE.Object3D` node tree and part pivots (Tier 1).
  - **`Spines (N/B)`** *(Emerald)* — Analytical primitive centerlines + Frenet normal/binormal frames extracted from `TubeGeometry`, `LatheGeometry`, `CylinderGeometry`, `CapsuleGeometry`, `ConeGeometry`, and `ExtrudeGeometry` (Tier 2).
  - **`Curves`** *(Bronze)* — Mean-curvature / cotangent-Laplacian contracted skeleton joints for sculpted, CSG, or merged geometry (Tier 3).
- **`Opacity` slider (`0.20` – `1.00`)** — Controls overlay intensity.
- **Proto-Skeleton HUD (top-right):** Shows extraction method (`Analytical`, `LaplacianContraction`, or `Hybrid`), `Nodes · Joints`, and `Spines · Symmetry` pairs.

---

### Tab 3: 1:1 Parity Diff

Visual verification comparing the **live Three.js / WebGPU reference render** (`REF · Three.js`) directly against the **baked `canonical/asset.glb`** (`BAKED · Canonical`) across all 14 camera angles.

- **Interactive Split Wipe:**
  - Click or drag directly on the comparison image (or drag the **`Wipe`** slider from `0.02` to `0.98`) to sweep the Ice-Slate `<>` handle between reference (left) and baked output (right).
- **`FLIP Magma` + `Alpha` slider (`0.10` – `1.00`):**
  - Overlays the perceptual NVIDIA FLIP error map on top of the split view. Transparent/dark pixels mean zero perceptible difference; bright orange/yellow pixels pinpoint exact areas of divergence.
- **Magma Scale Bar (bottom of canvas):**
  - Continuous 7-stop Magma LUT legend (`0.0` to `1.0`) showing live overlay opacity percentage and an **emerald gate tick at `0.05`** (plus reference ticks at `0.25`, `0.50`, `0.75`).
- **`Contact Sheet` button:**
  - Switches to the full `qa-contact-sheet.png` grid showing all 14 views at once (`Reference | Baked | FLIP Magma`).
- **14-View Selector Grid:**
  - Six orthographic cardinal views (`00 Front`, `01 Back`, `02 Left`, `03 Right`, `04 Top`, `05 Btm`) and eight perspective turntable views (`06 P000` through `13 P315` at 45° azimuth steps; opens on `07 P045` by default).
  - Each chip displays a status dot (emerald = all gates pass, crimson = gate fail) and bronze highlight when selected. Hover any chip for the full tooltip including **`dE00 p95`** and **`Normal p95`** values.
- **Per-View Metric Readout Bar:**
  - Displays exact `FLIP`, `p95` (FLIP p95), `IoU`, `dE00`, `SSIM`, and `Normal` angle error for the selected view, color-coded emerald/crimson against thresholds — and automatically appends `(p95 ...)` inline whenever a view's `dE00` or `Normal` p95 exceeds its gate.

---

### Tab 4: UV Atlas & PBR

Inspects every baked texture map and the packed `aBakeUv` UV layout.

- **Single-Row Material Swatch Selector:**
  - Combines the **`Material`** dropdown (`Name (N maps)`) with up to 4 quick-select **color swatch chips** on a single compact row (fitting gracefully to pane width).
  - Each swatch dot is sampled from the baked `BaseColor` **and `Emissive`** textures — so glowing materials display their true emissive color instead of a dark black base tint! Hover any swatch for raw material type, map count, per-material UV chart count, and triangle count.
  - On job load, Studio automatically picks the material with the richest texture detail.
- **Channel Tabs:**
  - **`BaseColor`** (sRGB albedo or unlit color)
  - **`Normal`** (Linear OpenGL `+Y` tangent-space normal map)
  - **`ORM`** (Linear packed map: **R = Ambient Occlusion**, **G = Roughness**, **B = Metallic**)
  - **`Emissive`** (sRGB HDR-normalized emissive map; shows `—` if the material is not emissive)
  - **`Coverage`** (binary texel coverage mask when emitted)
- **Channel Isolation (`RGBA` | `R` | `G` | `B` | `A`):**
  - Click **`R`**, **`G`**, **`B`**, or **`A`** to view any single channel in grayscale. Especially useful on **`ORM`**:
    - `ORM` + `R` = baked GPU BVH Ambient Occlusion
    - `ORM` + `G` = Roughness
    - `ORM` + `B` = Metallic
- **`aBakeUv Wire` checkbox:** Overlays the triangle UV wireframe in Ice-Slate so you can verify chart packing, padding, and seam alignment (meshes over ~4,500 triangles are automatically strided to keep interaction smooth).
- **Atlas Stats HUD:** Displays per-material `Charts` (hover for total across all materials), `Tris`, `Fill %`, `Texels/m`, `Pad` (px), `OOB` (`0` = zero out-of-bounds UVs), `JFA Dilated` / `Native Map` status, and map resolution (e.g. `2048×2048`).

---

### Tab 5: Outputs & Recipe

Browse every generated deliverable and inspect reproducibility scripts without leaving Studio.

- **Header Buttons:** **`Open Folder`** (reveals the job directory in Windows Explorer / macOS Finder / Linux file manager) and **`Copy Path`** (copies the full directory path to clipboard), plus total file count.
- **Grouped File List:** Organizes outputs into `Canonical`, `Engine Presets` (including `presets/r3f/<AssetName>.tsx` and `asset_r3f.glb`), `Baked Textures`, `14-View QA`, and `Bundle & Recipe` (skipping raw `qa-work/` captures), with exact file sizes plus **`Copy`** and **`Reveal`** buttons per file.
- **`CLI Repro` Strip:** Shows the exact `three2asset convert ...` command in non-ligature Geist Mono with a one-click **`Copy`** button.
- **Embedded Script Viewer:** Switch between **`recipe.json`**, **`manifest.json`**, **`reproduce.ps1`**, and **`reproduce.sh`** to inspect hashes, options, and shell commands.

---

## Right Pane — History, Scorecard, Controls & Telemetry

### Job History (Top-Bar Toggle)

When **`History (N)`** is toggled on in the top bar, **Job History** opens at the top of the right pane listing every past SQLite job (`t2a-jobs.sqlite3`) with its FLIP score or status, a **`Refresh`** button, and a one-click **`Load`** button.

### Parity QA Scorecard

Shows the overall verdict (**`14/14 PASS`** or **`PARITY FAIL`**) and five pass/fail metric cards summarizing all 14 views:
- **NVIDIA FLIP** (mean, gate `< 0.05`, worst view)
- **Silhouette IoU** (mean, gate `≥ 0.99`, minimum view)
- **Unlit Albedo dE00** (mean, gate `< 1.5`, p95 `< 3.0`)
- **Structural SSIM** (mean, gate `≥ 0.96`, minimum view)
- **World Normal Err** (mean, gate `< 2.0°`, p95 `< 5.0°`)

See [06 — Visual Parity QA & Troubleshooting](06-Visual-Parity-QA-and-Troubleshooting.md) for threshold tables and remediation steps.

### Bake & Export Controls

| Control | Options / Range | Default | Notes |
|---|---|---|---|
| **Resolution** | `512 px`, `1024 px`, `2048 px`, `4096 px` | `2048 px` | Final baked texture size. Use `1024` for fast iteration, `2048`–`4096` for hero assets. *(8K is available via CLI or Colab G4 modal.)* |
| **SSAA** | `1x`, `2x`, `4x` | `2x` | Supersampling before linear downsample. `2x` gives crisp edges with low VRAM; `4x` maximizes fine shader detail. |
| **Clay Mode** | `Hard-Surface`, `Manifold`, `Quad` | `Hard-Surface` | `Hard-Surface` preserves clean submeshes; `Manifold` produces watertight geometry for refractive/transmissive glass; `Quad` runs Blender 5.2 Quadriflow (`10,000` default target faces) + Cycles cage bake (capped at `2048px`). |
| **Freeze Time** | `0.00 s` – `60.00 s` | `0.00 s` | Virtual clock timestamp where animated (`useFrame` / `uTime`) scenes freeze before capture. |
| **`GPU BVH AO`** | On / Off | On | Traces hemisphere ambient occlusion rays on native `wgpu` into the ORM Red channel. |
| **`14-View QA`** | On / Off | On | Captures 14 candidate views and evaluates FLIP/IoU/dE00/SSIM/Normals. Uncheck for faster drafts. |
| **Export Targets** | `UE5`, `Unity 6`, `Godot 4`, `Roblox`, `Web`, **`R3F (.tsx)`**, `USDZ` | Classic 6 on; click **`R3F (.tsx)`** to enable | `canonical/asset.glb` is always exported alongside your selected target packs. Enabling **`R3F (.tsx)`** emits `presets/r3f/asset_r3f.glb` + strictly typed `<AssetName>.tsx`. |

### Pipeline Telemetry

Displays live progress (`0%`–`100%`, switching to `READY` / `IDLE` when finished) with a 4 px progress bar and scrolling stage-by-stage log streamed from the background `JobManager`.

---

## Colab G4 / L4 Batch Offload Modal

Click **`Colab G4/L4`** in the top bar when you need to burst heavy workloads beyond local VRAM — such as 8K `RGBA32F` bakes, dense remeshes, or multi-fixture sweeps. Press `Esc` to close.

- **Supported Tiers:**
  - **`G4`** Blackwell (`RTX PRO 6000`, 96 GB VRAM, `~8.5 CU/hr`) — best for 8K bakes and large sweeps
  - **`L4`** Ada (24 GB VRAM, `~4.0 CU/hr`) — best for Linux Vulkan/WebGPU sweeps and medium batches
  - **`T4`** Turing (16 GB VRAM, `~1.5 CU/hr`) — lightweight CI and data prep
  - **`cpu`** (`~0.1 CU/hr`) — Linux headless smoke tests
  - *(Policy guard: `A100`/`H100`, `--keep`, interactive mounts, and tunnels are strictly blocked.)*
- **Controls:** Choose GPU tier (default `G4`), resolution (`1024px` – `8192px`, default `2048px`), SSAA (`1x`/`2x`/`4x`, default `2x`), `GPU BVH AO` (enabled by default in the Studio modal), `Timeout (sec)` (`60` – `3600`, default `1800`), and toggle which fixtures to include.
- **Output:** Preview the generated `colab-safe-run` command and PowerShell launcher live in non-ligature monospace, then click **`Save Batch Bundle`** (writes `run_colab_batch.ps1` + `colab_batch_job.py`) or **`Copy colab-safe-run Command`**.
- After your remote run finishes, verify zero lingering sessions with `colab-guard status`.

---

[← Wiki Home](README.md) · **Next:** [02 — CLI & REST API Reference →](02-CLI-and-REST-API-Reference.md)
