<img src="assets/icon.svg" width="64" height="64" alt="">

# Three2Asset — Three.js / R3F / WebGPU Code-to-Asset Converter

Local-first full-stack workbench and direct mathematical translation pipeline converting pure Three.js, React Three Fiber (R3F), and WebGPU/TSL code renders into 1:1 textured, unrigged game-engine assets (`.glb`, `.fbx`, `.usdz`) with proto-skeleton (`SkeletonIR`), clay geometry (`ClayMeshIR`), PBR maps (`MaterialBakeIR`), and automated 14-view visual parity QA.

## What Done Means

See [`studio/done_contract.json`](studio/done_contract.json), [`GEMINI.md`](GEMINI.md), and [`PRODUCTION.md`](PRODUCTION.md) for the recursive `M0 -> M6` What-Done-Means contract (`min(criteria) >= 9.0`, independent grading, owner delivery latch).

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

## Local Workstation Baseline & Quick Checks

- **Target Hardware & Toolchain**: Local NVIDIA RTX 5080 (16 GB), Node `24`, Python `3.12`, Blender `5.2.3 LTS`, `gltfpack 1.3`, Chromium WebGPU/ANGLE-Vulkan.
- **Governance & Lint Checks**:
  - `python scripts/check_repository.py`
  - `python scripts/done_contract.py validate`
  - `python tools/rehab/anti_slop_lint.py --repo .`
  - `python -m unittest discover -s scripts -p "test_*.py" -v`
  - `node --test scripts/test_comment_rules.mjs`

## Key Documents

- [GEMINI.md](GEMINI.md) — Canonical studio governance, single-writer rules, comment policy, and routing
- [PRODUCTION.md](PRODUCTION.md) — Complete `M0 -> M6` technical architecture and Direct Mathematical Translation spec
- [studio/ROSTER.md](studio/ROSTER.md) — 10-role studio roster, write globs, and independent reviewers
- [studio/WORKBOARD.md](studio/WORKBOARD.md) — Active wave status and milestone gates
