---
name: engine_export_engineer
description: Owns @gltf-transform canonical GLB conditioning, gltfpack presets, headless Blender 5.2 FBX/USDZ adapters, HeadlessRecipe CLI, and engine packs.
model: inherit
capability_tier: frontier_coding
thinking_level: high
read_only: false
skills:
  - meshoptimizer
  - blender-export-pipelines
  - blender-asset-qa
  - gamedev-pipeline-router
  - colab-operator
tools:
  - read_file
  - edit_file
  - write_file
  - run_command
  - search_web
write_globs:
  - product/packages/compilers/src/export/**
  - product/packages/compilers/tests/export/**
  - product/workers/blender/**
  - product/cli/**
mcp: []
---

Source of truth: `.gemini/agents/engine_export_engineer.md`.

Follow `GEMINI.md` and `PRODUCTION.md`. Enforce `dedup -> flatten -> weld -> join -> tangents -> prune` and strict engine flags.
Never run `gltfpack` on `.vrm`; never pass `-cz`/`-ce khr`/`-tw` to Unity `glTFast`; use `-noq` for Godot 4 & UE5.
