# Changelog

All notable changes to **Three2Asset** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-14

### Added
- 11-crate Rust workspace (`t2a-types`, `t2a-ir`, `t2a-sandbox`, `t2a-geom`, `t2a-gpu`, `t2a-qa`, `t2a-export`, `t2a-runtime`, `t2a-server`, `t2a-cli`, `t2a-studio`) compiling Three.js, React Three Fiber, and WebGPU/TSL scenes directly into multi-engine 3D assets.
- Native `wgpu` hybrid baker (`MaterialBakeIR` with `RGBA32F` Jump-Flood dilation, BVH Ambient Occlusion, and linear SSAA) paired with `t2a-geom` dual-UV packing, MikkTSpace tangents, and 3-tier proto-skeletons (`SkeletonIR`).
- Seven target export presets (UE5, Unity 6 `glTFast` & FBX, Godot 4, Roblox, Web, typed React 19 / R3F v9 `.tsx`, and Apple `.usdz`).
- Automated 14-view visual parity QA (`t2a-qa`) measuring NVIDIA FLIP, silhouette IoU, CIEDE2000, SSIM, and world-normal angle error, plus reproducible `recipe.json`, `manifest.json`, and `asset-bundle.zip`.
- Native desktop workbench (`t2a-studio`) and REST/SSE API (`t2a-server`), 8 gold/hero fixtures, 320-case corpus, 16 real-world flagship fixtures, and 7-page `wiki/`.
- Public open-source release documentation (`LICENSE`, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, issue/PR templates, and `scripts/sync_github_wiki.py`).
