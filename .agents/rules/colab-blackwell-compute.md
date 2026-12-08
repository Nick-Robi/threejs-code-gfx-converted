---
trigger: always_on
---

# Compute Escalation: RTX 5080 -> Colab (`G4` 96 GB / `L4` / `T4` / `cpu`)

1. **Tier 1 — Local RTX 5080 (`sm_120`, `16 GB`, `0 CU`) Default**: Interactive Studio UI/API, single-asset 2K-4K WebGPU/TSL/WebGL2 MRT bakes, local `xatlas`, `gltfpack 1.3`, Blender `5.2.3 LTS` FBX/USDZ, single-asset 14-view QA.
2. **Tier 2 — Colab Ephemeral Compute Offload (`colab-operator` / `colab-safe-run`)**:
   - `cpu` (`~0.1 CU/hr`) / `T4` (`16 GB`, `~1.5 CU/hr`): Linux headless smoke tests, `xatlas`/Python CI benchmarks, data prep.
   - `L4` (`24 GB`, `~4 CU/hr`): Linux headless Chromium ANGLE-Vulkan/WebGPU container tests, `5-15` fixture 14-view FLIP/LPIPS sweeps, medium Cycles AO/cage bakes.
   - `G4` Blackwell (`RTX PRO 6000`, `96 GB` VRAM, `~176 GB` RAM, `sm_120`, `~8-9 CU/hr`): `>16 GB` VRAM jobs (8K `RGBA32F` multi-attachment SSAA+JFA bakes, dense `500k-5M` tri Laplacian curve-skeleton / `Quadriflow` remeshes, `5-20+` asset batch Blender Cycles OptiX bakes & gold-set FLIP/LPIPS sweeps, and v2 `SkinTokens`/`UniRig`). If CLI `G4` hits HTTP 503 (`L4` auto-fallback), use browser-connected `--attach` when 96 GB is required.
   - `A100`/`H100`: blocked unless owner creates an approval file.
3. **Invocation & Mandatory Guards**:
   - Ephemeral runs: `colab-safe-run -Gpu cpu|T4|L4|G4 -Timeout 1800 <script.py> [args]` (no `--keep`, set `COLAB_PROJECT=threejs-code-gfx-converted`, shared workspace `G:\T3Projects\_colab-shared\{inbox,outbox\threejs-code-gfx-converted,scripts,logs}\`).
   - Warm batch: `scp -r` to `colab-g4:/content/work/threejs-code-gfx-converted/`, then `colab stop -s <name>` and verify `colab-guard status` / `colab sessions` (`0` active).
   - Never bypass `colab_guard.py` (exit `42`, `80 CU/day`, `>=200 CU` floor, max 2 VMs, 10-min reaper), never run interactive `colab drivemount`/`auth`/`repl`, and **never host live Studio APIs, web apps, or tunnels on Colab (ToS)**.
