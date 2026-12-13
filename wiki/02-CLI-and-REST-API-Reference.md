# 02 — CLI & REST API Reference

[← 01 — Studio Workbench Guide](01-Studio-Workbench-Guide.md) · [Wiki Home](README.md) · **Next:** [03 — Authoring Three.js & WebGPU/TSL →](03-Authoring-Threejs-and-WebGPU-TSL.md)

This page documents every subcommand and flag of the **`three2asset`** CLI (`product/crates/t2a-cli`) and every HTTP/SSE endpoint exposed by **`t2a-server`** (`product/crates/t2a-server`).

---

## CLI Overview (`three2asset`)

```text
three2asset <COMMAND> [OPTIONS]

Commands:
  convert           Convert a Three.js / R3F / WebGPU+TSL file (and local imports) into engine-ready assets
  probe             Detect local wgpu GPU, Chromium WebGPU/WebGL2, gltfpack, and Blender 5.2
  gold-suite        Run automated parity QA + Blender mesh audit across built-in fixtures
  serve             Start the local Axum REST + SSE conversion server
  emit-colab-batch  Generate guarded Google Colab ephemeral batch offload scripts
  help              Print help for any subcommand
```

**Logging & Output Streams:**
- Progress updates and tracing logs go to **`stderr`**. Structured output (JSON summary or Markdown table) goes cleanly to **`stdout`**, so you can pipe `three2asset convert ... | jq` or `ConvertFrom-Json` safely.
- Set `RUST_LOG=info` or `RUST_LOG=debug` to view detailed internal logs (default is `warn`).

---

## Subcommand 1: `three2asset convert`

Compiles a Three.js, React Three Fiber, or WebGPU/TSL entry file — **automatically walking and bundling its local `./` and `../` relative import graph** — into a canonical GLB, multi-engine packs (including optional typed R3F `.tsx` components), baked PBR textures, `SkeletonIR`, `HeadlessRecipe`, deterministic ZIP bundle, and 14-view visual parity QA report.

```powershell
three2asset convert <INPUT> --out <DIR> [OPTIONS]
```

### Automatic Multi-File Local Import Resolution

You do not need an external bundler for local project modules:
- `three2asset convert` parses `<INPUT>` with `oxc` and recursively walks only the actual `./` and `../` import graph (up to **64 local files**).
- Supported extensions: `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs` (including extensionless imports and `index.*` directory modules).
- Unrelated sibling files in the directory are ignored so scratch files never break transpilation.
- If any imported local helper uses `three/webgpu` or `three/tsl`, the pipeline automatically promotes `rendererMode` to `webgpu-tsl` (even for bare R3F components!).

### Flags

| Flag | Alias(es) | Type | Default | Description |
|---|---|---|---|---|
| `<INPUT>` | — | Path *(required)* | — | Input `.js`, `.mjs`, `.jsx`, `.ts`, `.mts`, or `.tsx` entry file. |
| `--out <DIR>` | `--out-dir` | Path *(required)* | — | Output directory where `canonical/`, `textures/`, `presets/`, `parity-report.json`, and `asset-bundle.zip` are written. |
| `--res <PX>` | `--resolution` | `512\|1024\|2048\|4096\|8192` | `2048` | Final baked texture resolution in pixels. |
| `--ssaa <N>` | — | `1\|2\|4` | `2` | Supersampling multiplier before linear GPU downsampling. |
| `--targets <CSV>` | — | Comma list | `canonical-glb,ue5,unity,godot,roblox,web,usdz` | Engine targets to build. Accepted values (case-insensitive): `canonical-glb` (`canonical`, `glb`), `ue5` (`unreal`), `unity`, `godot`, `roblox`, `web`, `usdz` (`usd`), **`r3f` (`tsx`)**. |
| `--bake-ao` | — | Flag | *(AO is ON by default)* | Explicitly enable native `wgpu` BVH Ambient Occlusion baking (conflicts with `--no-ao`). |
| `--no-ao` | — | Flag | `false` | Disable GPU BVH Ambient Occlusion baking. |
| `--ao-rays <N>` | — | `u32` | `64` | Hemisphere AO ray count per texel when AO baking is active. |
| `--clay-mode <MODE>` | — | `hard-surface\|manifold\|quad` | `hard-surface` | Geometry topology mode (`hardsurface` alias accepted). See [03 — Authoring](03-Authoring-Threejs-and-WebGPU-TSL.md#choosing-a-clay-topology-mode---clay-mode). |
| `--quad-faces <N>` | — | `u32` *(optional)* | *(10,000 when `quad`)* | Target quad face count for Blender 5.2 Quadriflow remeshing when `--clay-mode quad` is selected. |
| `--texels-per-unit <F>` | — | `f32` | `512.0` | Target UV atlas density in texels per meter. |
| `--crease-angle <DEG>` | — | `f32` | `40.0` | Dihedral crease threshold (degrees) used when recomputing normals on displaced or welded meshes. |
| `--seed <INT>` | — | `i64` | `1337` | Deterministic PRNG seed injected into the sandbox and AO sampler. |
| `--freeze-time <SEC>` | — | `f64` | `0.0` | Virtual elapsed clock time (seconds) where time-varying shaders and `useFrame` freeze. |
| `--freeze-frame <N>` | — | `u32` | `0` | Virtual frame index before capture freeze. |
| `--roblox-stud-scale <F>` | — | `f32` | `3.5714` | Scale multiplier for Roblox studs (`1 / 0.28` m/stud). Values within `0.05` of `1.0` keep meters. |
| `--max-tris-per-part <N>` | — | `u32` | `20000` | Maximum triangle budget per MeshPart recorded in `ConversionOptions`/`HeadlessRecipe` (must be `> 0`; Blender's Roblox decimation worker enforces Roblox's `20,000`-tri platform cap). |
| `--no-blender` | — | Flag | `false` | Skip Blender 5.2 export passes (`.fbx`, `.usd`, `.usdz`, Roblox decimation, `quad` remesh, and `blender-audit.json`). |
| `--no-qa` | — | Flag | `false` | Skip 14-view reference/candidate capture and FLIP Parity QA (faster draft bakes). |

> **Note on AO default:** In `three2asset convert`, GPU BVH AO is **enabled by default** (`--ao-rays 64`), matching `ConversionOptions::default()`. Pass `--no-ao` to turn it off. *(By contrast, `gold-suite` and `emit-colab-batch` default AO to off unless `--bake-ao` is passed.)*

### Examples

```powershell
# Fast 1K draft bake for Web + Godot without Blender or QA
three2asset convert scene.js --out .\out\draft --res 1024 --ssaa 1 --targets web,godot --no-ao --no-blender --no-qa

# Multi-file R3F + Drei real-world fixture emitting canonical GLB + typed React 19 / R3F v9 .tsx + Unity 6
three2asset convert product\fixtures\real-world\02-apollo-astronaut-suit.tsx `
  --out .\out\apollo-suit --res 1024 --targets canonical-glb,r3f,unity

# Production 4K hero bake frozen at 2.5 seconds with 128 AO rays across all 8 targets (including R3F .tsx)
three2asset convert hero-turret.tsx --out .\out\hero --res 4096 --ssaa 2 --ao-rays 128 --freeze-time 2.5 `
  --targets canonical-glb,ue5,unity,godot,roblox,web,r3f,usdz

# Watertight manifold glass lantern for UE5 and Unity
three2asset convert product\fixtures\06-bare-r3f-lantern.tsx --out .\out\lantern --clay-mode manifold --targets ue5,unity
```

### Stdout JSON Summary

```json
{
  "assetId": "01-kitbash-turret-ef5f4f024316",
  "assetName": "01-kitbash-turret",
  "bundleZip": "./out/turret/asset-bundle.zip",
  "bundleZipSha256": "...",
  "canonicalGlb": "./out/turret/canonical/asset.glb",
  "durationMs": 27409.3,
  "flipMean": 0.0176,
  "materials": 10,
  "parityPassed": true,
  "rendererMode": "r3f",
  "silhouetteIoUMin": 0.99998,
  "triangles": 908,
  "warnings": [],
  "worldNormalMeanDeg": 0.39
}
```

---

## Subcommand 2: `three2asset probe`

Inspects your workstation's local conversion readiness: native `wgpu` GPU adapter, headless Chromium WebGPU/WebGL2 adapter, `gltfpack 1.3`, Blender 5.2 LTS, and pure-Rust QA/Laplacian modules.

```powershell
three2asset probe [--json] [--timeout-ms 20000]
```

| Flag | Default | Description |
|---|---|---|
| `--json` | `false` | Emit machine-readable `EnvironmentProbeReport` JSON instead of human-readable text. |
| `--timeout-ms <MS>` | `20000` | Maximum time to wait for the headless Chromium GPU probe. |

---

## Subcommand 3: `three2asset gold-suite`

Runs the automated verification suite over built-in (or custom) fixtures in `product/fixtures/`, running 14-view Parity QA and (when Blender 5.2 is detected) `asset_audit.py` on every exported canonical GLB.

```powershell
three2asset gold-suite --out-dir <DIR> [OPTIONS]
```

| Flag | Alias | Default | Description |
|---|---|---|---|
| `--out-dir <DIR>` | `--out` | *(required)* | Directory for `gold-suite-report.json`, `<id>.glb`, `<id>-contact-sheet.png`, `<id>-blender-audit.json`, and `runs/<id>/`. |
| `--res <PX>` | `--resolution` | `1024` | Bake resolution (`512\|1024\|2048\|4096\|8192`). |
| `--ssaa <N>` | — | `2` | Supersampling factor (`1\|2\|4`). |
| `--fixtures <CSV>` | — | *(all 8 built-in gold fixtures)* | Subset of fixture IDs, e.g. `01-kitbash-turret,07-abyssal-sunken-galleon,08-wasteland-war-interceptor`. |
| `--bake-ao` | — | `false` | Enable GPU BVH AO during the suite run. |
| `--no-blender` | — | `false` | Skip the Blender `asset_audit.py` mesh check. |
| `--strict` | — | `false` | Exit non-zero if any fixture fails conversion, 14-view Parity QA, or Blender mesh audit (ideal for CI). |

Prints a Markdown summary table to `stdout` and writes `gold-suite-report.json`.

---

## Subcommand 4: `three2asset serve`

Starts the local Axum HTTP + Server-Sent Events (SSE) backend server backed by SQLite job state and a local disk artifact store.

```powershell
three2asset serve [--host 127.0.0.1] [--port 4170] [--data-dir .t2a-data] [--no-blender]
```

| Flag | Default | Description |
|---|---|---|
| `--host <ADDR>` | `127.0.0.1` | Bind interface. Keep `127.0.0.1` for local-only workstation use. |
| `--port <PORT>` | `4170` | TCP listening port. |
| `--data-dir <DIR>` | `.t2a-data` | Stores `t2a-jobs.sqlite3` and `artifacts/<jobId>/`. |
| `--no-blender` | `false` | Disable Blender 5.2 engine passes for jobs queued via the API. |

---

## Subcommand 5: `three2asset emit-colab-batch`

Generates guarded Google Colab ephemeral offload scripts (`run_colab_batch.ps1` + `colab_batch_job.py`) using `colab-safe-run`.

```powershell
three2asset emit-colab-batch --out <DIR> [OPTIONS]
```

| Flag | Alias | Default | Description |
|---|---|---|---|
| `--out <DIR>` | `--out-dir` | *(required)* | Folder where `run_colab_batch.ps1` and `colab_batch_job.py` are written. |
| `--gpu <TIER>` | — | `G4` | Allowed tiers: `cpu` (~0.1 CU/hr), `T4` (~1.5 CU/hr), `L4` (~4.0 CU/hr), `G4` (~8.5 CU/hr). `A100` and `H100` are rejected by policy. |
| `--fixtures <CSV>` | — | *(all 8 gold fixtures)* | Comma-separated fixture IDs to run on Colab. |
| `--res <PX>` | — | `2048` | Bake resolution (`512\|1024\|2048\|4096\|8192`). |
| `--ssaa <N>` | — | `2` | Supersampling factor (`1\|2\|4`). |
| `--bake-ao` | — | `false` | Pass `--bake-ao` to the remote `gold-suite` command. |
| `--timeout <SEC>` | — | `1800` | Ephemeral job timeout in seconds (clamped to `60..=3600`). |

---

## Environment Variables

| Variable | Used By | Purpose |
|---|---|---|
| `T2A_CHROME_PATH` | `t2a-sandbox` | Explicit path to Chromium / Chrome / Edge executable (checked first). |
| `CHROME_PATH` | `t2a-sandbox` | Fallback explicit path to Chromium / Chrome / Edge executable. |
| `T2A_WGPU_BACKEND` | `t2a-gpu` | Force a specific native `wgpu` backend (`vulkan`, `dx12`, `metal`, or `gl`) instead of auto-ranking Vulkan / DX12 / Metal. |
| `T2A_BLENDER_PATH` | `t2a-export` | Explicit path to Blender 5.2 binary (`blender.exe` / `blender`). |
| `T2A_BLENDER_WORKERS_DIR` | `t2a-export` | Custom folder containing `convert_engines.py`, `quad_clay_bake.py`, and `asset_audit.py`. |
| `T2A_GLTFPACK_PATH` | `t2a-export` | Explicit path to `gltfpack` 1.3 binary. |
| `T2A_SANDBOX_ASSETS_DIR` | `t2a-sandbox` | Custom folder containing `vendor.min.js` and `runtime.min.js`. |
| `THREE2ASSET_FIXTURES_DIR` | `t2a-ir` | Custom fixtures directory scanned by `gold-suite` and `/api/fixtures`. |
| `T2A_COLAB_SAFE_RUN` | `t2a-runtime` | Explicit path to `colab-safe-run` script/binary. |
| `RUST_LOG` | `three2asset` / `t2a-studio` | Tracing filter (`error`, `warn`, `info`, `debug`, `trace`). Default: `warn`. |

---

## REST & SSE API Reference (`t2a-server`)

Start the server with `three2asset serve` (default base URL: `http://127.0.0.1:4170`). CORS is enabled for local tooling, and all JSON bodies use **`camelCase`** keys.

### Endpoint Summary

| Method | Path | Success Status | Purpose |
|---|---|---|---|
| `GET` | `/api/health` | `200 OK` | Returns service version and cached `EnvironmentProbeReport`. Pass `?refresh=true` to force a fresh probe. |
| `GET` | `/api/fixtures` | `200 OK` | Lists all discovered fixtures in `product/fixtures/` including full `sourceCode` and metadata. |
| `POST` | `/api/analyze` | `200 OK` | Fast static `oxc` AST analysis: returns `entryFile`, `sourceHash`, `analysis` (renderer mode, entry shape, features, unbakeable diagnostics), and `recommendedOptions`. |
| `POST` | `/api/jobs` | `201 Created` | Enqueues an asynchronous conversion job (single file or multi-file with `extraFiles`) and returns `jobId`, `status`, `stage`, and `createdAtIso`. |
| `GET` | `/api/jobs` | `200 OK` | Lists recent `JobSummary` entries from SQLite. Optional `?limit=N`. |
| `GET` | `/api/jobs/{id}` | `200 OK` | Returns full `EnrichedJobRecord` (status, options, `manifest`, `parityReport`, typed `artifacts` URLs, `artifactFiles`, and `events`). |
| `GET` | `/api/jobs/{id}/events` | `200 OK` (`text/event-stream`) | Streams stored + live `JobEvent` progress via Server-Sent Events (`event: job-event`, `id: <seq>`). Auto-closes on terminal status. |
| `GET` | `/api/jobs/{id}/artifacts/{*path}` | `200 OK` | Downloads any artifact file under a job (e.g. `canonical/asset.glb`, `asset-bundle.zip`, `qa-contact-sheet.png`, `presets/ue5/asset_ue5.fbx`, `presets/r3f/asset_r3f.glb`). Includes `X-Content-Type-Options: nosniff`; blocks path traversal (`..`, `%2e%2e`, `\`) with `403`. |
| `POST` | `/api/jobs/{id}/cancel` | `200 OK` | Requests cooperative cancellation of a queued or running job. Returns `{ "jobId": "...", "cancelled": true\|false }`. |
| `POST` | `/api/colab/batch-script` | `200 OK` | Generates `ColabBatchScriptOutput` (`command`, `powershellScript`, `pythonScript`, `outboxPath`, `estimatedCuPerHour`). |

### Error Responses & Envelope Format

Application errors returned by route handlers use a consistent JSON envelope:

```json
{
  "error": {
    "code": "BAD_REQUEST",
    "message": "sourceCode must not be empty"
  }
}
```

| HTTP Status | `error.code` / Body Type | When It Occurs |
|---|---|---|
| `400` | `BAD_REQUEST` *(JSON envelope)* | Empty `sourceCode`, syntax/transpile error, invalid options, or blocked Colab GPU tier (`A100`/`H100`). *(Malformed JSON syntax returns a plain-text Axum `400` rejection.)* |
| `403` | `FORBIDDEN` *(JSON envelope)* | Path traversal attempt (`..`, `%2e%2e`, `\`, NUL) or symlink escape on `/api/jobs/{id}/artifacts/*` or fallback route. |
| `404` | `NOT_FOUND` *(JSON envelope)* | Unknown route, missing job ID, or missing artifact file. |
| `409` | `CANCELLED` *(JSON envelope)* | Operation rejected because the target job was cancelled. |
| `413` | *Plain-text Axum rejection* | Request body exceeds Axum's default 2 MB JSON buffer limit (for example, accidentally serializing PowerShell `Get-Content -Raw` metadata objects). |
| `422` | *Plain-text Axum rejection* | Valid JSON that fails schema deserialization — most commonly sending a **partial `options` object** to `POST /api/jobs` instead of omitting `options` or providing all 16 required fields. |
| `500` | `INTERNAL_ERROR` *(JSON envelope)* | Unexpected I/O, GPU, or sandbox runtime failure. |

---

### Request & Response Payloads

#### `POST /api/analyze`

Request:
```json
{
  "sourceCode": "import * as THREE from 'three'; export function createScene() { ... }",
  "fileName": "my-prop.js"
}
```
*(You may pass either `fileName` or `entryFile`; defaults to `entry.tsx`.)*

Response highlights:
- `analysis.rendererMode`: `"webgpu-tsl" | "webgl2" | "r3f"`
- `analysis.sourceKind`: `"three-js" | "three-ts" | "r3f-tsx" | "r3f-jsx" | "webgpu-tsl-js" | "webgpu-tsl-ts"`
- `analysis.entryShape`: `"vanilla-side-effect" | "r3f-canvas" | "r3f-bare" | "factory"`
- `analysis.needsCanvasWrap`: `true` when bare R3F component needs automatic `<Canvas>` wrapping
- `analysis.diagnostics`: array of `{ code, severity, kind, message, symbol, line, remediation }`
- `recommendedOptions`: auto-tuned `ConversionOptions` (starts from defaults and sets `bakeAo: false` automatically when `ShaderMaterial` or `RawShaderMaterial` is detected)

#### `POST /api/jobs`

> **Important (`options` object rules):** Either **omit `options` completely** (uses `ConversionOptions::default()`), start from `POST /api/analyze`'s `recommendedOptions` and edit fields on it, or send **all 16 required fields** shown below. Sending a partial `options` object (such as `{ "resolution": 1024 }`) is rejected with **`422 Unprocessable Entity`**.

Request (showing both `options` and optional multi-file `extraFiles`):

```json
{
  "sourceCode": "import { RoundedBox } from '@react-three/drei'; import { metalMat } from './lib/mats.ts'; export default function Crate() { return <RoundedBox name='crate' args={[1,1,1]} radius={0.05} material={metalMat()} />; }",
  "entryFile": "scenes/Crate.tsx",
  "extraFiles": {
    "scenes/lib/mats.ts": "import * as THREE from 'three'; export const metalMat = () => new THREE.MeshStandardMaterial({ color: '#4f9dff', roughness: 0.35, metalness: 0.7 });"
  },
  "options": {
    "targets": ["canonical-glb", "ue5", "unity", "godot", "roblox", "web", "r3f", "usdz"],
    "clayMode": "hard-surface",
    "resolution": 2048,
    "ssaaFactor": 2,
    "texelsPerUnit": 512.0,
    "creaseAngleDeg": 40.0,
    "bakeAo": true,
    "aoRayCount": 64,
    "freezeTimeSec": 0.0,
    "freezeFrameIndex": 0,
    "seed": 1337,
    "robloxStudScale": 3.5714,
    "maxTrianglesPerPart": 20000,
    "includeHeadlessRecipe": true,
    "runParityQa": true,
    "computeTier": "local"
  }
}
```

Notes on `POST /api/jobs` fields:
- `fileName` or `entryFile` *(optional, defaults to `"entry.tsx"`)*: sanitized to a safe relative POSIX path (`sanitize_entry_rel_path`), allowing nested paths like `"scenes/Crate.tsx"` to import `"../lib/mats.ts"` from `extraFiles`.
- `extraFiles` *(optional, defaults to `{}`)*: map of relative POSIX paths (`"lib/mats.ts"`, `"parts/Wheel.tsx"`) to source text. Include **all transitive local `./` and `../` imports** preserving their relative directory layout (unlike `three2asset convert`, the HTTP endpoint does not read your disk). Each module is transpiled by `oxc` and served on the offline loopback sandbox; if any module in `extraFiles` imports `three/webgpu` or `three/tsl`, `rendererMode` automatically upgrades to `"webgpu-tsl"`.
- Optional `options` fields:
  - `"quadTargetFaces": 10000` (when `clayMode` is `"quad"`, allowed range `256..=500000`)
  - `"studioFilterOverrides": { "forceIncludeNodeIds": [], "forceExcludeNodeIds": [], "includeInvisibleNodes": false }`

#### `POST /api/colab/batch-script`

Request (`gpu` is required; all other fields are optional and fall back to defaults):

```json
{
  "gpu": "G4",
  "fixtures": ["01-kitbash-turret", "03-tsl-webgpu-crystal"],
  "resolution": 4096,
  "ssaaFactor": 2,
  "bakeAo": true,
  "timeoutSec": 1800
}
```

- Valid `gpu` values: `"cpu"`, `"T4"`, `"L4"`, `"G4"`. Passing `"A100"` or `"H100"` returns `400 BAD_REQUEST`.
- Response (`200 OK`): `{ gpu, tier, timeoutSec, fixtures, command, powershellScript, pythonScript, outboxPath, estimatedCuPerHour }`.

#### Job Lifecycle Stages (SSE & Polling)

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> analyzing
  analyzing --> executing_sandbox : Chromium launch & 14-view ref capture
  executing_sandbox --> extracting_skeleton
  extracting_skeleton --> conditioning_clay : Winding + Dual-UV + Tangents + SkeletonIR
  conditioning_clay --> baking_materials : Streaming AOVs -> wgpu BVH AO
  baking_materials --> dilating_jfa : RGBA32F JFA + Linear SSAA
  dilating_jfa --> assembling_glb : Canonical GLB + Engine presets
  assembling_glb --> running_parity_qa : 14-view candidate capture & FLIP QA
  assembling_glb --> exporting_engines : when runParityQa=false (--no-qa)
  running_parity_qa --> exporting_engines : Recipe + Manifest + Deterministic ZIP
  exporting_engines --> completed
  analyzing --> failed
  executing_sandbox --> cancelled
```

*(Note: JSON enum values use kebab-case, e.g. `"executing-sandbox"`, `"conditioning-clay"`, `"baking-materials"`, `"dilating-jfa"`, `"assembling-glb"`, `"running-parity-qa"`, `"exporting-engines"`. SSE frames use `id: <seq>`, `event: job-event`, and `data: <JobEvent JSON>`.)*

---

### End-to-End API Examples

#### Bash / `curl`

```bash
# 1. Check server health
curl -s http://127.0.0.1:4170/api/health | jq '.status, .environment.readyForLocalConversion'

# 2. Submit a conversion job from a local fixture file
SRC=$(jq -Rs . product/fixtures/03-tsl-webgpu-crystal.js)
JOB_ID=$(curl -s -X POST http://127.0.0.1:4170/api/jobs \
  -H "Content-Type: application/json" \
  -d "{\"fileName\":\"03-tsl-webgpu-crystal.js\",\"sourceCode\":$SRC}" | jq -r '.jobId')
echo "Job ID: $JOB_ID"

# 3. Stream live SSE progress until completion
curl -N "http://127.0.0.1:4170/api/jobs/$JOB_ID/events"

# 4. Inspect full enriched record and parity verdict
curl -s "http://127.0.0.1:4170/api/jobs/$JOB_ID" | jq '.parityReport.passed, .parityReport.aggregate, .artifacts.canonicalGlbUrl'

# 5. Download canonical GLB and full deterministic ZIP bundle
curl -o crystal.glb "http://127.0.0.1:4170/api/jobs/$JOB_ID/artifacts/canonical/asset.glb"
curl -o crystal-bundle.zip "http://127.0.0.1:4170/api/jobs/$JOB_ID/artifacts/asset-bundle.zip"
```

#### Windows PowerShell (`Invoke-RestMethod`)

> **Windows PowerShell 5.1 tip:** Always read files with `[System.IO.File]::ReadAllText(...)` rather than `Get-Content -Raw` before `ConvertTo-Json`. In PowerShell 5.1, `Get-Content -Raw` attaches hidden `PSPath`/`PSDrive` properties that make `ConvertTo-Json -Depth 6` expand a 7 KB file into >100 MB and fail with `413 Payload Too Large`!

```powershell
# 1. Read the entry module and its transitive local imports (02 -> ./rw_kit.js -> ../corpus/lib/geom_kit.js)
$src = [System.IO.File]::ReadAllText((Resolve-Path "product\fixtures\real-world\02-apollo-astronaut-suit.tsx"))
$kit = [System.IO.File]::ReadAllText((Resolve-Path "product\fixtures\real-world\rw_kit.js"))
$geomKit = [System.IO.File]::ReadAllText((Resolve-Path "product\fixtures\corpus\lib\geom_kit.js"))
$analyzeBody = @{ fileName = "02-apollo-astronaut-suit.tsx"; sourceCode = $src } | ConvertTo-Json -Depth 6
$analysis = Invoke-RestMethod -Method Post `
  -Uri "http://127.0.0.1:4170/api/analyze" `
  -ContentType "application/json; charset=utf-8" `
  -Body ([System.Text.Encoding]::UTF8.GetBytes($analyzeBody))
$analysis.analysis.rendererMode, $analysis.analysis.entryShape

# 2. Enqueue multi-file job preserving relative paths + r3f target
$opts = $analysis.recommendedOptions
$opts.resolution = 1024
$opts.targets = @("canonical-glb", "r3f", "unity", "web")
$jobBody = @{
  entryFile  = "real-world/02-apollo-astronaut-suit.tsx"
  sourceCode = $src
  extraFiles = @{
    "real-world/rw_kit.js"   = $kit
    "corpus/lib/geom_kit.js" = $geomKit
  }
  options    = $opts
} | ConvertTo-Json -Depth 8
$created = Invoke-RestMethod -Method Post `
  -Uri "http://127.0.0.1:4170/api/jobs" `
  -ContentType "application/json; charset=utf-8" `
  -Body ([System.Text.Encoding]::UTF8.GetBytes($jobBody))
$jobId = $created.jobId

# 3. Poll until terminal status
do {
  Start-Sleep -Seconds 2
  $job = Invoke-RestMethod -Uri "http://127.0.0.1:4170/api/jobs/$jobId"
  Write-Host "[$($job.progressPct)%] $($job.stage) ($($job.status))"
} while ($job.status -in @("queued", "running"))

# 4. Download the finished ZIP bundle
Invoke-WebRequest -Uri "http://127.0.0.1:4170$($job.artifacts.bundleZipUrl)" -OutFile ".\apollo-bundle.zip" -UseBasicParsing
```

---

[← 01 — Studio Workbench Guide](01-Studio-Workbench-Guide.md) · [Wiki Home](README.md) · **Next:** [03 — Authoring Three.js & WebGPU/TSL →](03-Authoring-Threejs-and-WebGPU-TSL.md)
