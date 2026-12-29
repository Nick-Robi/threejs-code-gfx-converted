<img src="assets/icon.svg" width="64" height="64" alt="">

# Three2Asset — Three.js / R3F / WebGPU Code-to-Asset Compiler

![Three2Asset Studio Workbench & Multi-Engine Compiler](assets/promo/hero-launch-visual.png)

**Three2Asset** is an MIT-licensed, local-first Rust & WebGPU workbench and direct mathematical translation compiler converting **Three.js**, **React Three Fiber (R3F)**, and **WebGPU / TSL** code directly into **1:1 textured, game-engine-ready 3D assets** (`.glb`, `.fbx`, `.usd`, `.usdz`, and typed React 19 / R3F v9 `.tsx` components) with automated **14-view visual parity QA**.

Instead of approximating textures with generative models, Three2Asset executes your scene code inside an offline headless Chromium sandbox, extracts exact surface geometry and a 3-tier proto-skeleton (`SkeletonIR`), bakes every shader channel linearly on your GPU (`MaterialBakeIR` with `RGBA32F` Jump-Flood dilation and linear SSAA), packages ready-to-import bundles for seven target presets, and verifies visual fidelity against NVIDIA FLIP, Silhouette IoU, CIEDE2000, SSIM, and world-normal error gates.

![Three2Asset Direct Compilation Pipeline](assets/promo/pipeline-architecture-diagram.png)

## What Done Means

See [`studio/done_contract.json`](studio/done_contract.json), [`GEMINI.md`](GEMINI.md), and [`PRODUCTION.md`](PRODUCTION.md) for the recursive `M0 -> M6` What-Done-Means contract (`min(criteria) >= 9.0`, independent grading, owner delivery latch).

## 5-Minute Quick Start

### Prerequisites

- **Rust toolchain** (`cargo`, Rust `1.85+`)
- **Hardware GPU** (Vulkan / DX12 / Metal for native `wgpu` AO, JFA dilation, SSAA, and `t2a-studio`)
- **Chromium, Google Chrome, or Microsoft Edge** (offline sandbox capture)
- **Optional (recommended):** `gltfpack` `1.3` (meshoptimizer) and **Blender 5.2 LTS** (`5.2.3 LTS`) for `.fbx`/`.usdz`/mesh audits (pass `--no-blender` anytime for pure-Rust + Chromium runs)

### Build, Probe & Convert

```powershell
cargo build --release -p t2a-cli -p t2a-studio
.\target\release\three2asset.exe probe
.\target\release\three2asset.exe convert product\fixtures\01-kitbash-turret.tsx --out .\out\turret
```

```bash
# macOS / Linux
cargo build --release -p t2a-cli -p t2a-studio
./target/release/three2asset probe
./target/release/three2asset convert product/fixtures/01-kitbash-turret.tsx --out ./out/turret
```

Open the native desktop DCC studio with live viewport, proto-skeleton X-Ray, and Magma FLIP diffing:

```powershell
.\target\release\t2a-studio.exe --job-dir .\out\turret --fixture 01-kitbash-turret
```

Run the built-in 8-fixture gold suite (`1024px`, `2x SSAA`):

```powershell
.\target\release\three2asset.exe gold-suite --out-dir .\out\gold-suite --res 1024
```

## Animated GLBs

The standard conversion pipeline records a factory's synchronous `update(timeSeconds, deltaSeconds)` or the first Three.js animation clip on its result or scene. A callback should set an absolute pose for any supplied time. The default callback recording covers one second in 24 intervals. A clip uses its own duration. To declare timing, return the following from the factory.

```js
return { scene, camera, update, animation: { name: 'Turn', duration: 4, keys: 96, loop: true } };
```

`keys` sets the number of intervals from 1 to 120. Loops require at least two intervals and close at the starting pose. The canonical GLB contains transform tracks and position or normal morph targets. The freeze time still controls its resting pose and baked materials. Play the clip with a glTF animation player. Engine presets may need a controller or omit motion.

Use `animation: false` for a still export. Sampling requires stable meshes and indices. Skinning, shader displacement, shear and manifold remeshing are unsupported during sampling. Camera moves and frame callbacks outside the factory are not recorded. Reduce the interval count or mesh density if morph samples exceed 384 MiB.

### Animated surface colors

Run `three2asset convert scene.js --out export --targets canonical-glb --surface-motion` or set `animation.surface` to `true` in a factory. This opt-in mode requires WebGPU and at least one `MeshBasicNodeMaterial` with a `colorNode`. Keep the graph and vertex layout stable and vary uniforms or attribute values in `update`. Other materials keep their ordinary bake.

Three2Asset evaluates linear RGB at each vertex and sample time. It divides the color trajectory by its per-channel range and compensates the frozen texture, preserving texture detail and encoding changes as glTF `COLOR_0` morph targets. The range accounts for extrema between keys. Nearly binary, depth-writing transparent surfaces can use a 0.5 cutout to avoid blend ordering errors. Smooth transparency remains baked. Saturated highlights, spatial detail smaller than a triangle, and changing opacity can differ from the source.

Color morphs require importer support. Check the actual engine with a playing clip. An importer that only reads base vertex colors displays the frozen tint. The GLB contains the sampled appearance for the authored camera and lighting. It does not execute the source shader, relight the unlit materials, or include camera postprocessing.

## Compiling native materials

Use a WebGPU-capable Chrome or Chromium and a Three.js factory. Choose a new output directory. If your source uses local files, add `--assets path/to/public`.

```sh
three2asset convert scene.js --out build --targets canonical-glb --native-materials
three2asset compile-materials scene.js --out raw
```

The first command creates the usual portable model and a separate `build/native` folder. Its `asset.glb` and `asset.gltf` plus `asset.bin` pair preserve the baked fallback for ordinary loaders. They also contain an optional `T2A_native_materials` extension. Native output stays outside the conventional engine ZIP. Use `--surface-motion` as well for compatible animated unlit color bakes.

The second command skips conditioning, retopology, atlas generation and baking. Its standard glTF geometry exposes the first pose with one node per captured component. The original shader channels are mapped in primitive extras. Native playback retains the sampled animation. To include a previously baked fallback, supply `--glb build/canonical/asset.glb` **from the same scene and pose**. The command checks the container and trusts you to pair the correct scene.

- **WebGPU** â€” Open `player.html` locally and select the GLB or both split files. Scrub, orbit, isolate or explode parts. Run `node pack.mjs` with Node 24 in that folder to make a self-contained HTML preview.
- **Unity** â€” Copy the contents of `Unity/` to `Assets/` and copy `material.json`, `unity.json` and `data/` into `Assets/StreamingAssets/Three2Asset/`. Attach `Three2Asset.T2ANativePlayer` to the camera. Use Linear color, the Built-in Render Pipeline and Direct3D 11. Match the authored aspect ratio. Use `Sample(seconds)` and `SetComponentVisible(id, visible)` for playback. Enable `useUnityCamera` to override recognized camera uniforms.
- **Vulkan** â€” `Vulkan/` holds SPIR-V stages. `vulkan.json` maps draw IDs to entry points. Bind the vertex locations, descriptor sets and bindings in `material.json`. Supply your own renderer.

The compiler captures submitted triangle draws, vertex streams, uniforms, samplers, static 2D RGBA8 or RG/RGBA16F textures, pipeline state and WGSL. Naga validates the programs and lowers them to HLSL and SPIR-V. The GLB extension stores the manifest and a map from content-addressed files to buffer views. Frame tracks store one shared value or one per key. Native players use the nearest sampled pass order. Size scales with the number of changing streams and keys.

Use stable non-instanced, unskinned meshes, fixed topology and synchronous absolute-time animation. The direct path needs a position attribute and transforms without shear. It preserves non-unit normals and HDR vertex colors as custom data. Custom WebGL GLSL, animated textures, arbitrary render passes, lens effects, scene scripts and game-engine rigging are outside this compiler. Shading can retain source-specific lighting and view assumptions. Standard glTF importers ignore the optional extension. Only open trusted shader packages.

## Workspace Architecture & Target Presets

### 11-Crate Rust Workspace (`product/crates/`)

| Crate | Role |
|---|---|
| `t2a-types` | Shared schemas, errors, and configuration types |
| `t2a-ir` | Canonical `AssetIR` (`SkeletonIR`, `ClayMeshIR`, `MaterialBakeIR`, `StudioFilterSummary`) |
| `t2a-sandbox` | Offline `127.0.0.1` headless Chromium sandbox (`oxc` AST transpiler, network-blocked) |
| `t2a-geom` | Winding repair, dual-UV (`aBakeUv` + `uv`) atlas packing, MikkTSpace tangents, `SkeletonIR` |
| `t2a-gpu` | Hybrid GPU baker (shader AOVs, `wgpu` BVH AO, `RGBA32F` JFA dilation, linear SSAA) |
| `t2a-export` | Canonical glTF 2.0 writer plus target packers and import scripts |
| `t2a-qa` | 14-view render capture and NVIDIA FLIP / IoU / dE00 / SSIM / normal parity gates |
| `t2a-runtime` | End-to-end conversion orchestrator, deterministic recipe/bundle packager, batch runners |
| `t2a-server` | HTTP REST + SSE API server |
| `t2a-cli` | `three2asset` CLI (`convert`, `probe`, `gold-suite`, `serve`, `emit-colab-batch`) |
| `t2a-studio` | Native `egui` + `wgpu` desktop workbench |

### Seven Engine Target Presets (`presets/`)

- **Unreal Engine 5** (`asset_ue5_interchange.glb`, `.fbx`, `.usd`, `ue5_interchange_import.py`, DirectX normals + ORM)
- **Unity 6** (`asset_unity_gltfast.glb`, `.fbx`, `Three2AssetImportPostprocessor.cs`, URP MetallicSmoothness & HDRP MaskMap)
- **Godot 4** (`asset_godot.glb` with `-noq -kn -km -ke`)
- **Roblox Studio** (`asset_roblox.glb` / `asset_roblox_opt.glb`, `<= 20k` tris/part, unpacked `SurfaceAppearance` PNGs)
- **Web / Three.js** (`asset_web.glb` with `meshopt` + KTX2)
- **React Three Fiber** (`asset_r3f.glb` + typed React 19 / R3F v9 `<AssetName>.tsx` `useGLTF` component)
- **Apple USDZ** (`asset.usdz` via Blender 5.2 `UsdPreviewSurface`)

![Three2Asset 8-Category Pure-Math Asset Showcase](assets/promo/category-showcase-grid.png)

## Wiki & Documentation

Full user and architecture guides live in [`wiki/`](wiki/README.md) (publishable to the GitHub Wiki via [`scripts/sync_github_wiki.py`](scripts/sync_github_wiki.py)):

| Guide | Topic |
|---|---|
| [Quick Start & Fixture Catalog](wiki/README.md) | Prerequisites, CLI quickstart, output folder anatomy, gold fixtures, 320-case corpus, and 16 real-world flagships |
| [01 — Studio Workbench Guide](wiki/01-Studio-Workbench-Guide.md) | `t2a-studio` UI, Proto-Skeleton X-Ray, FLIP diff, UV swatches, and batch offload |
| [02 — CLI & REST API Reference](wiki/02-CLI-and-REST-API-Reference.md) | All `three2asset` subcommands, flags, multi-file imports, and `/api/*` REST + SSE endpoints |
| [03 — Authoring Three.js & WebGPU/TSL](wiki/03-Authoring-Threejs-and-WebGPU-TSL.md) | Entry shapes, offline package catalog, TSL PBR nodes, `onBeforeCompile`, and diagnostics |
| [04 — React Three Fiber Guide](wiki/04-React-Three-Fiber-Guide.md) | Bare components vs. `<Canvas>`, `@react-three/drei`, `useFrame` freezing, and `.tsx` export |
| [05 — Game Engine Import Guides](wiki/05-Game-Engine-Import-Guides.md) | Step-by-step import guides for UE5, Unity 6, Godot 4, Roblox, Web, R3F, and USDZ |
| [06 — Visual Parity QA & Troubleshooting](wiki/06-Visual-Parity-QA-and-Troubleshooting.md) | 14-view FLIP / IoU / CIEDE2000 / SSIM / normal thresholds and GPU/UV troubleshooting |

Additional governance & architecture docs: [GEMINI.md](GEMINI.md) · [PRODUCTION.md](PRODUCTION.md) · [studio/ROSTER.md](studio/ROSTER.md) · [studio/WORKBOARD.md](studio/WORKBOARD.md) · [studio/done_contract.json](studio/done_contract.json).

## Governance & Verification Checks

```sh
python scripts/check_repository.py
python scripts/done_contract.py validate
python tools/rehab/anti_slop_lint.py --repo .
python -m unittest discover -s scripts -p "test_*.py" -v
node --test scripts/test_comment_rules.mjs
```

## Contributing, Security & Notices

- **Contributing:** See [CONTRIBUTING.md](CONTRIBUTING.md) for local test suites, Rust builds, and strict `WHY(<kind>):` comment rules.
- **Security:** See [SECURITY.md](SECURITY.md) for the offline Chromium sandbox model and private advisory reporting.
- **Code of Conduct:** Participation is governed by [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- **Third-Party Notices:** Bundled font attributions (`OFL-1.1`) are recorded in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## License

Three2Asset is licensed under the [MIT License](LICENSE).
