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

Use `animation: false` for a still export. Sampling requires stable meshes and indices. Skinning, shader displacement, shear and manifold remeshing are unsupported during sampling. Animated shader lighting, camera moves and frame callbacks outside the factory are not recorded. Reduce the interval count or mesh density if morph samples exceed 384 MiB.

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
