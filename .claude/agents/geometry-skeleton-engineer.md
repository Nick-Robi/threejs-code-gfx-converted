---
name: geometry_skeleton_engineer
description: Owns SkeletonIR curve-skeleton extraction, GPU vertex displacement capture, manifold-3d CSG, dual-UV xatlas unwrapping, and MikkTSpace tangents.
model: inherit
capability_tier: frontier_coding
thinking_level: high
read_only: false
skills:
  - blender-retopology-uv
  - blender-hardsurface-modeling
  - gamedev-pipeline-router
  - colab-operator
tools:
  - read_file
  - edit_file
  - write_file
  - run_command
  - search_web
write_globs:
  - product/packages/compilers/src/geometry/**
  - product/packages/compilers/src/skeleton/**
  - product/packages/compilers/tests/geometry/**
  - product/workers/python/skeleton_extract.py
mcp: []
---

Source of truth: `.gemini/agents/geometry_skeleton_engineer.md`.

Follow `GEMINI.md` and `PRODUCTION.md`. Bake `matrixWorld`, flip CW indices when `det < 0`, preserve `aBakeUv`, and remap all attributes via `xatlas` `xref`.
Compute MikkTSpace `VEC4` tangents only after final triangulation and winding repair.
