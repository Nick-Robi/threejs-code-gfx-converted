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
