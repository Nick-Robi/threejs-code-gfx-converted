---
trigger: glob
globs: "**/*.ts, **/*.tsx, **/*.mts, **/*.cts, **/*.js, **/*.jsx, **/*.mjs, **/*.cjs, **/*.css, **/*.scss, **/*.less, **/*.glsl, **/*.wgsl, **/*.swift, **/*.kt, **/*.kts, **/*.dart, **/*.m, **/*.mm, **/*.java, **/*.c, **/*.h, **/*.cpp, **/*.hpp, **/*.cs, **/*.py, **/*.pyi, **/*.sh, **/*.ps1"
---

# Three2Asset Code Comment Rules (`scripts/comment_rules.ts`)

Code says *what*; a comment may only explain why the obvious alternative is wrong here — equally across TypeScript/TSL (`Three.js`, `WebGPU`, `WGSL`, `GLSL`), Python (`Blender bpy`), and scripts.

- **Format**: One-line `WHY(<kind>): <fact>` (`<= 160` chars) where `<kind>` is `spec`, `platform`, `perf`, `invariant`, or `compat`:
  - `spec`: names the external standard (e.g., `glTF 2.0`, `MikkTSpace`, `Khronos PBR Neutral`, `OpenGL +Y`, `DirectX -Y`, `SurfaceAppearance`, `WCAG`, `CWV`).
  - `platform`: names the OS, browser/engine, or runtime (e.g., `WebGPU`, `WebGL2`, `Chromium`, `RTX 5080`, `Blender 5.2`, `UE5`, `Unity 6`, `Godot 4`, `Roblox`).
  - `perf`: gives a measured number with unit and target (e.g., `18 ms INP on Pixel 8`, `14 KB gzip on Edge`).
  - `invariant` / `compat`: names in backticks the symbol, schema, API contract, or file outside this comment that depends on it.
- **Forbidden**: Block comments, JSDoc, docstrings, narration comments, ticket/PR/issue explanations (put in commits/PRs/issues), excuses, workarounds, deferrals, hedging (`probably`, `seems`, `for now`, `TODO`), and lint suppressions (`eslint-disable`, `biome-ignore`, `swiftlint:disable`, `@SuppressLint`, `ktlint`, `// ignore:`, `# noqa`, `@ts-ignore` — fix the finding instead).
- **Respect existing reasons**: Before removing code under a `WHY`, prove the constraint no longer holds and record one `WHY-Removed: <reason>` commit trailer per removed rationale.
- **Allowed exemptions**: Shebangs, type directives (`@ts-check`, `@ts-expect-error`, `/// <reference`, `pyright:`, `type: ignore`), narrative signals (`NARRATIVE:`, `SIGNAL:`, `BEAT:`, `CUE:`), generated-file banners (`@generated`, `DO NOT EDIT`), `.gitignore` rules, and legal notices (`SPDX-License-Identifier`, `Copyright`).
- **Enforcement**: `node scripts/comment_rules.ts --staged`, `--diff <ref>`, `--strict`, or `--diff <target> --why-only` (CI enforces `--why-only` on PRs; excludes Markdown, JSON, vendored UI skills, and `tools/web-ecosystem/`).
