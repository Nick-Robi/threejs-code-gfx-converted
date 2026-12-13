# 06 — Visual Parity QA & Troubleshooting

[← 05 — Game Engine Import Guides](05-Game-Engine-Import-Guides.md) · [Wiki Home](README.md)

Every conversion in Three2Asset can be mathematically verified for **1:1 visual fidelity** using our pure-Rust 14-view QA engine (`t2a-qa`) and Blender's geometry/material audit (`asset_audit.py`). This page explains what every metric means, summarizes our verified benchmarks across 344 fixtures, and walks through fixing the most common issues quickly.

---

## How 14-View Visual Parity QA Works

![Three2Asset 4-Stage Visual Parity Proof Strip](../assets/promo/parity-proof-strip.png)

When `runParityQa` is enabled (the default unless you pass `--no-qa`):

1. **Before geometry conversion**, the sandbox captures **14 reference views** of your live Three.js / R3F / WebGPU scene (`qa-work/ref/`) under a fixed **`khronos-pbr-neutral`** lighting rig (`THREE.NeutralToneMapping`):
   - **6 Orthographic Cardinal Views:** `00 Front`, `01 Back`, `02 Left`, `03 Right`, `04 Top`, `05 Btm`
   - **8 Perspective Turntable Views:** `06 P000` through `13 P315` (45° azimuth steps at 25° elevation)
2. For each of the 14 views, four AOV passes are captured: **`lit`** (final shaded render), **`alpha`** (silhouette mask), **`albedo`** (unlit diffuse color), and **`normal`** (world-space normals).
3. **After export**, `canonical/asset.glb` is reloaded into the exact same neutral lighting rig and framed identically to render 14 candidate views (`qa-work/candidate/`).
4. Pure-Rust **`t2a-qa`** compares all 14 view pairs in parallel and writes:
   - **`parity-report.json`** — Aggregate and per-view metrics + pass/fail reasons
   - **`qa-contact-sheet.png`** — Visual grid (`Reference | Baked | FLIP Magma`) for all 14 views
   - **`heatmaps/view_00_flip_magma.png` .. `view_13_flip_magma.png`** — Per-view perceptual error maps

---

## Parity QA Gate Thresholds

| Metric | Same-Renderer Gate *(default)* | Cross-Engine Gate | What It Measures | What a Failure Usually Means |
|---|---|---|---|---|
| **NVIDIA FLIP (mean)** | **`< 0.05`** | **`< 0.12`** | Perceptual visual difference (color + edges + shading) between `lit` renders. | Material mismatch, missing emissive/clearcoat, wrong color space, or visible UV seam bleeding. |
| **Silhouette IoU (mean)** | **`>= 0.99`** | **`>= 0.97`** | Intersection-over-Union of `alpha` foreground masks (`1.0` = pixel-perfect shape match). | Missing vertex displacement readback, studio filter excluded a real mesh, wrong `alphaTest` cutoff, or decimation shifted edges. |
| **Unlit Albedo ΔE₀₀ (dE00)** | **mean `< 1.5`**, **P95 `< 3.0`** | **mean `< 1.5`**, **P95 `< 3.0`** | Perceptual CIEDE2000 color distance across overlapping foreground pixels on `albedo`. | sRGB vs Linear gamma mistake, double-multiplied vertex colors, extreme high-frequency procedural noise, or `ShaderMaterial` color-space mismatch. |
| **Structural SSIM (mean)** | **`>= 0.96`** | **`>= 0.96`** | Structural similarity (luminance, contrast, local detail) on `lit` renders. | Low bake resolution (`--res 512`) blurring crisp decals, or low `--texels-per-unit` starving small parts. |
| **World Normal Error** | **mean `< 2.0°`**, **P95 `< 5.0°`** | **mean `< 2.0°`**, **P95 `< 5.0°`** | Angular error (degrees) between reference and baked world-space surface normals. | Bad crease angle (`--crease-angle`), inverted winding on mirrored geometry, or flipped tangent-space normal map. |
| **Inverted DirectX `-Y` Green Check** | **0 views detected** | **0 views detected** | Auto-detects when `mean > 2.0°` and flipping the green channel reduces error by `> 2.0°` and to `< 50%` of the unflipped error. | DirectX `-Y` normal map accidentally loaded where OpenGL `+Y` was expected (or double-flipped in UE5). |

> **Per-View vs Aggregate Verdicts:** `parity-report.json` evaluates overall `passed` against the aggregate metrics plus the per-view DirectX green-channel check. Inside `t2a-studio`'s **1:1 Parity Diff** tab, each of the 14 view chips (`00 Front`..`13 P315`) is individually badged green or red, shows inline `(p95 ...)` alerts when a view exceeds p95 bounds, and renders a continuous **FLIP Magma scale bar** with the `0.05` gate marked in emerald.

---

## Verified Benchmark Results

Three2Asset's compiler is continuously validated across three suites totaling **344 fixtures**:

| Suite | Scope | Converted | Strict 14-View Parity | Blender `asset_audit.py` | Key Measured Metrics |
|---|---|---:|---:|---:|---|
| **Built-In Gold & Hero Fixtures** (`product/fixtures/`) | 8 core fixtures (WebGL2, WebGPU+TSL, R3F; `1024px`, `2x SSAA`) | **8 / 8** | **7 / 8** *(fixture 04 tests view-dependent Fresnel diagnostics; `oob=0` on 8/8)* | **PASS** | `07-abyssal-sunken-galleon`: `FLIP 0.0037`, `Norm 0.37°`; `08-wasteland-war-interceptor`: `FLIP 0.0038`, `Norm 0.34°` |
| **320-Case 8-Category Corpus** (`scratch/corpus-sweep/report.json`) | 40 × 8 categories (`1024px`, `2x SSAA`) | **320 / 320 (100%)** | **295 / 320 (92.19%)** *(320/320 pass FLIP, SSIM, IoU, Normal, UV/Skel OOB)* | **84 / 84** unique archetypes PASS | Mean `FLIP 0.0035`, `IoU min 0.99995`, `SSIM 0.9988`, `Normal 0.33°`, `dE00 0.21` |
| **16 Real-World Photo Flagships** (`scratch/real-world-conversions/report.json`) | 2 × 8 categories: 8 WebGPU+TSL + 8 bare R3F (7 with Drei; `1024px`, `2x SSAA`) | **16 / 16 (100%)** | **16 / 16 (100%)** | **16 / 16 (100%)** | `FLIP 0.0006–0.0047`, `IoU 1.0000`, `Normal 0.20°–0.41°`, `16/16` R3F `.tsx` exported (`24/24` gold+real-world `.tsx` pass `tsc --strict`) |

### 320-Case Corpus Per-Category Breakdown (`1024px`, `2x SSAA`)

| Category | Cases | Converted | Strict Parity Pass | Avg FLIP Mean | Avg World Normal Err | Avg Min IoU |
|---|---:|---:|---:|---:|---:|---:|
| **Animals** | 40 | 40 | 39 (97.5%) | `0.00228` | `0.34°` | `0.99995` |
| **Machinery** | 40 | 40 | 39 (97.5%) | `0.00446` | `0.31°` | `1.00000` |
| **Fantasy** | 40 | 40 | 39 (97.5%) | `0.00354` | `0.36°` | `0.99985` |
| **Humanoids** | 40 | 40 | 38 (95.0%) | `0.00263` | `0.32°` | `1.00000` |
| **Buildings** | 40 | 40 | 36 (90.0%) | `0.00406` | `0.31°` | `1.00000` |
| **Vehicles** | 40 | 40 | 36 (90.0%) | `0.00348` | `0.32°` | `0.99998` |
| **Plants** | 40 | 40 | 35 (87.5%) | `0.00258` | `0.34°` | `0.99995` |
| **Environments** | 40 | 40 | 33 (82.5%) | `0.00505` | `0.34°` | `0.99989` |

*(Every one of the 25 strict-gate misses across the 320 cases is `albedo dE00` on high-frequency procedural noise at `1024px` — bumping `--res 2048` or `--ssaa 4` resolves high-frequency albedo aliasing.)*

---

## Blender Mesh Audit (`asset_audit.py`)

When Blender 5.2 is available, both `three2asset convert` (writing `canonical/blender-audit.json`) and `three2asset gold-suite` audit `canonical/asset.glb` via `product/workers/blender/asset_audit.py`.

Available profiles: `game` *(default)*, `character`, `prop`, `roblox`, `print`.

| Check | What It Catches | Severity (`game` / `roblox`) |
|---|---|---|
| **BVH Z-Fighting (`zfighting`)** | Coplanar overlapping faces within `--eps 0.001` pointing the same direction. | Error / Error |
| **Floating / Detached Islands (`floating`)** | Unconnected mesh shells floating outside the main body beyond `--tol 0.002`. | Error / Error |
| **Inside-Out / Inconsistent Normals** | Closed shells with negative signed volume, negative world determinant, or inconsistent winding edges. | Error / Error |
| **Degenerate / Zero-Length Geometry** | Zero-area triangles (`< 1e-10`) or zero-length edges (`< 1e-7`). | Error / Error |
| **Unapplied Scale** | Object scale deviating from `[1, 1, 1]` by `> 1e-4`. | Error / Error |
| **UV Health** | Missing UV map, zero-area UV faces, UV overlap `> 10%`, or UVs outside `[0, 1]` (strict `0%` OOB on `roblox`). | Error / Error |
| **Material Color Space Wiring** | Image feeding `Roughness`, `Metallic`, `Normal`, `Alpha`, or `IOR` still marked sRGB instead of Non-Color. | Error / Error |
| **Non-Manifold & Boundary Edges** | Edges shared by `>2` faces / wire edges (`nm`), or open borders (`bd`). | Non-manifold: Warning; Boundary: Allowed (`game`) / **Error** (`roblox` & `print`) |
| **Triangle Budget** | MeshPart exceeding `20,000` tris (`roblox` profile). | N/A / **Error** |

---

## Troubleshooting Playbook

### 1. GPU Fallback or Missing Hardware Adapter

**Symptoms:**
- `t2a-studio`'s top-bar health pill shows amber **`WebGPU (SW)`** or **`wgpu (SW)`** (click the pill to inspect adapters and click **`Reprobe Hardware`**)
- `three2asset probe` prints `Chromium WebGPU : ... (SwiftShader ...)` or `unavailable`
- `Native wgpu GPU : Unavailable` or very slow baking / timeouts

**Causes & Fixes:**
1. **Chromium fell back to SwiftShader (software rasterizer):**
   - On laptops or dual-GPU desktops (integrated + discrete GPU), headless Playwright Chromium can bind SwiftShader or the iGPU.
   - Point Three2Asset to your system Chrome or Edge installation instead:
     ```powershell
     $env:T2A_CHROME_PATH = "C:\Program Files\Google\Chrome\Application\chrome.exe"
     .\target\release\three2asset.exe probe
     ```
   - Ensure your Windows Graphics Settings assign `chrome.exe` and `t2a-studio.exe` to **High Performance** (your discrete RTX/Radeon GPU).
2. **No Chromium binary detected at all:**
   - Install Google Chrome, Microsoft Edge, or Playwright Chromium (`npx playwright install chromium`), or set `T2A_CHROME_PATH` / `CHROME_PATH`.
3. **NVIDIA RTX 50-series (Blackwell) debug validation or backend selection issues:**
   - Always build/run release binaries (`cargo build --release`) or confirm `wgpu::InstanceFlags::empty()` is active (already configured by default in `t2a-gpu` and `t2a-studio`).
   - To force a specific native `wgpu` backend (for example switching between Vulkan and DX12 on Windows), set `T2A_WGPU_BACKEND=vulkan` or `T2A_WGPU_BACKEND=dx12` (also accepts `metal` / `gl`).

---

### 2. Z-Fighting (Flashing or Striped Coplanar Surfaces)

**Symptoms:**
- Magma FLIP heatmap lights up in noisy diagonal stripes on overlapping panels
- `asset_audit.py` reports `z-fighting: MeshA<->MeshB (N pairs)`

**Causes & Fixes:**
1. **Two procedural meshes share the exact same plane** (for example, a decal plane placed at `z = 0.5` on top of a box wall at `z = 0.5`, or two coplanar shadow catchers).
   - Offset decals, trim plates, or labels outward along the surface normal by at least **`0.002 m`** (`2 mm`).
2. **Intersecting closed solids on glass/crystalline assets:**
   - Re-run with **`--clay-mode manifold`** so intersecting volumes are merged cleanly into a watertight shell.
3. **Unwanted shadow catcher wasn't excluded:**
   - Check **`Scene Filter`** in `t2a-studio` or tag the mesh `mesh.userData.three2assetRole = "studio"`.

---

### 3. Visible UV Seams, Dark Edge Bleed, or Blurry Details

**Symptoms:**
- Thin black or gray lines appear along UV chart edges in-engine (especially when zoomed out / mipmapped)
- Fine markings or procedural veins fail **SSIM** (`< 0.96`), **dE00** (`>= 1.5`), or **FLIP** (`>= 0.05`)

**Causes & Fixes:**
1. **Resolution or texel density too low for small hero details:**
   - Bump `--res 2048` (or `4096`) and increase `--texels-per-unit 1024` if the asset is large.
   - Keep `--ssaa 2` (default) or raise to `--ssaa 4` for thin procedural lines or high-frequency procedural noise.
2. **Inspect UV packing in `t2a-studio` → `UV Atlas & PBR` tab:**
   - Enable **`aBakeUv Wire`** and check the Atlas Stats HUD:
     - `OOB` must be **`0`**
     - **`JFA Dilated`** should be active in emerald (Three2Asset bakes with `msaa_samples = 0` and runs `RGBA32F` Jump-Flood dilation *before* linear SSAA downsampling specifically to prevent dark background bleed into mipmaps!)
     - If `Fill %` is very low due to huge flat parts stealing UV area from tiny detailed parts, split the detailed hero parts into a separate material slot so each material gets its own dedicated texture atlas.
3. **Noisy displaced meshes producing thousands of tiny UV islands:**
   - Switch to **`--clay-mode quad --quad-faces 12000`** (requires Blender 5.2) to produce a clean quad cage before unwrapping.

---

### 4. Inverted Normals, Inside-Out Lighting, or Flipped Green Channel

**Symptoms:**
- `World Normal Err` exceeds `2.0°` (often `10°–40°`)
- `parity-report.json` fails with **`inverted DirectX -Y green normal channel detected`**
- Bevels look sunken instead of raised in Unreal Engine 5, Unity, or Godot

**Causes & Fixes:**
1. **In Unreal Engine 5:**
   - `presets/ue5/textures/T_*_Normal_DX.png` is **already pre-flipped** to DirectX `-Y`. Make sure **Flip Green Channel** is **`false`** in UE5 Texture settings (running `ue5_interchange_import.py` sets this automatically).
   - Verify `sRGB = false` and `Compression Settings = Normalmap`.
2. **In Unity 6 or Godot 4:**
   - Both expect **OpenGL (`+Y`)** normals (`T_*_Normal_GL.png` or embedded GLB normals). Do **not** drop UE5's `T_*_Normal_DX.png` into Unity or Godot!
   - In Unity, ensure `Texture Type = Normal map` and `sRGB = false` (handled automatically by `Three2AssetImportPostprocessor.cs`).
3. **Sharp vs smooth edge mismatch on displaced meshes:**
   - Adjust **`--crease-angle`** (default `40.0°`): lower to `25°`–`30°` for crisp faceted mechanical bevels, or raise to `60°` for smooth organic surfaces.
4. **Custom hand-built `BufferGeometry` with CW triangles:**
   - Ensure custom index buffers wind counter-clockwise (CCW) when viewed from outside (and call `geometry.computeVertexNormals()`). Note that mirrored transforms (`scale: [-1, 1, 1]`) are already repaired automatically by `t2a-geom`.

---

### 5. `ShaderMaterial` / `RawShaderMaterial` Color-Space & Unlit Mismatches

**Symptoms:**
- Baked textures look washed out or darker than the live Three.js preview (`albedo dE00 >= 1.5`)
- Warning `T2A_CUSTOM_SHADER_UNLIT_BAKE` appears, and no `Normal` or `ORM` maps are emitted

**Causes & Fixes:**
1. **Why no Normal / ORM maps were baked:**
   - `THREE.ShaderMaterial`, `THREE.RawShaderMaterial`, and `THREE.MeshToonMaterial` bypass Three.js's standard PBR lighting pipeline, so Three2Asset faithfully bakes `gl_FragColor` into an unlit map (`KHR_materials_unlit`).
   - If you want real metallic/roughness/normal maps that react to Unreal/Unity/Godot lights, migrate the material to **`MeshStandardMaterial` + `onBeforeCompile`** / `three-custom-shader-material` or **`MeshStandardNodeMaterial` / `MeshPhysicalNodeMaterial` + TSL** (see [03 — Authoring](03-Authoring-Threejs-and-WebGPU-TSL.md)).
2. **Color shift (too bright or too dark) on `ShaderMaterial`:**
   - Three2Asset bakes linearly with `THREE.NoToneMapping` and encodes BaseColor/Unlit PNGs to sRGB at finalization.
   - If your fragment shader manually applies `pow(col, vec3(1.0 / 2.2))` or `#include <colorspace_fragment>` **twice** (or mixes sRGB hex colors without converting to linear), colors will double-gamma. Keep shader math in **linear RGB** and let Three.js / Three2Asset perform the final sRGB output transform once.
3. **View-dependent Fresnel looks baked into one side:**
   - Because `ShaderMaterial` with `cameraPosition` has no single camera direction in UV space (`T2A_UNBAKEABLE_VIEW_DEPENDENT`), remove manual Fresnel rim glow or move it into a PBR material (`clearcoat`, `sheen`, `iridescence`).

---

### 6. Sandbox Import Errors, Blocked Requests, or Timeouts

| Error Message | Cause | Fix |
|---|---|---|
| `remote URL import blocked by sandbox policy: https://...` | Remote CDN import (`esm.sh`, `unpkg`, etc.). | Import only pinned offline packages (`three`, `three/webgpu`, `three/tsl`, `react`, `@react-three/fiber`, `@react-three/drei`, `three-stdlib`, `three-custom-shader-material`, `three-mesh-bvh`, `simplex-noise`, `maath`, 22 `three/addons/*` modules) or local `./` / `../` files. |
| `unsupported bare module specifier in sandbox: <pkg>` | Unpinned third-party npm package (e.g. `lodash`, `gsap`). | Replace with Three.js/TSL/Drei/`maath` primitives or pre-bundle pure-JS helpers with `esbuild --jsx=preserve` (keeping pinned packages external; see [04 — R3F Guide](04-React-Three-Fiber-Guide.md#multi-file-tsx-projects)). |
| `Timed out waiting for R3F Canvas mount` | R3F component threw an exception on render or was not default-exported. | Export your component as `export default function ...`, remove uncaught errors, and check `consoleErrors` in the response. |
| `TypeError: Cannot read properties of undefined (reading 'replace')` in `WebGLRenderer.renderBufferDirect` | Custom `<Canvas gl={...}>` manually returned a `WebGLRenderer` while rendering a `three/webgpu` `NodeMaterial`. | Omit the custom `gl` prop (Three2Asset auto-initializes `WebGPURenderer` for both bare R3F and `<Canvas>` in TSL mode) or return an initialized `THREE.WebGPURenderer` from `gl` (see [04 — R3F Guide](04-React-Three-Fiber-Guide.md#r3f--webgpu--tsl-materials)). |
| `Sandbox did not produce or render a Three.js Scene` on a bundled R3F file | Multi-file TSX was pre-bundled with `esbuild --jsx=automatic` into `.mjs`, stripping JSX tags so `oxc` could not detect R3F. | Prefer native CLI multi-file imports (`three2asset convert`), or re-bundle with **`--jsx=preserve --outfile=dist/MyAsset.bundle.jsx`** (see [04 — R3F Guide](04-React-Three-Fiber-Guide.md#multi-file-tsx-projects)). |
| `Failed to buffer the request body: length limit exceeded` (`413`) from PowerShell | PowerShell 5.1 `Get-Content -Raw \| ConvertTo-Json` serialized >100 MB of `PSPath`/`PSDrive` metadata properties. | Read the file with `[System.IO.File]::ReadAllText((Resolve-Path ...))` before `ConvertTo-Json` (see [02 — CLI & REST API](02-CLI-and-REST-API-Reference.md#windows-powershell-invoke-restmethod)). |
| `no valid non-degenerate geometry parts remained` | Scene had zero visible meshes, every mesh was classified as a studio prop, or a Drei `<Environment preset="...">` CDN fetch blocked inside `<Suspense>` unmounted sibling `<Canvas>` children. | Ensure meshes have non-zero area and `visible = true`, tag kept meshes `mesh.userData.three2assetRole = "asset"`, and replace remote `<Environment preset="...">` with procedural `<Environment><Lightformer ... /></Environment>` or local lights. |
| `blockedRequests` non-empty in summary | Code called `fetch()` or `TextureLoader.load("https://...")`. | Replace external image URLs with procedural `CanvasTexture`, `simplex-noise`, or TSL/GLSL math. |

---

### 7. Missing Tools, Windows `MAX_PATH`, or Out-of-VRAM

- **Blender 5.2 or `gltfpack 1.3` not detected:**
  - Set `T2A_BLENDER_PATH` / `T2A_GLTFPACK_PATH` explicitly and re-run `three2asset probe` (or click **`Reprobe Hardware`** in Studio's Hardware & Toolchain Health popover), or pass `--no-blender` to skip Blender passes.
- **Deep output directory paths on Windows (`>260` characters):**
  - `t2a-export` automatically stages temp paths for `gltfpack` (`>= 180` chars) and Blender OpenUSD (`> 120` chars), but using a short output path like `--out C:\t2a-out\asset` avoids downstream engine importer limits too.
- **Out of GPU VRAM on 8K (`--res 8192`) or 4K `4x` SSAA bakes:**
  - Lower `--ssaa 2` (or `1`) locally, or burst the job to Google Colab **G4 Blackwell (96 GB VRAM)** via **`three2asset emit-colab-batch --gpu G4 --res 8192 --out .\colab-job`** or Studio's **`Colab G4/L4`** modal. Always verify `colab-guard status` shows `0` active sessions afterward.

---

[← 05 — Game Engine Import Guides](05-Game-Engine-Import-Guides.md) · [Wiki Home](README.md)
