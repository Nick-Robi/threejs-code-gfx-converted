# 05 — Game Engine Import Guides

[← 04 — React Three Fiber Guide](04-React-Three-Fiber-Guide.md) · [Wiki Home](README.md) · **Next:** [06 — Visual Parity QA & Troubleshooting →](06-Visual-Parity-QA-and-Troubleshooting.md)

Every conversion produces one uncompressed source-of-truth **`canonical/asset.glb`** (Right-Handed, `+Y` up, `1 unit = 1 m`, `TEXCOORD_0 = aBakeUv`, `TEXCOORD_1 = uv`, MikkTSpace `VEC4` tangents, `SkeletonIR` pivot nodes) and fans it out into engine-tuned bundles under **`presets/`** using `gltfpack 1.3`, Rust component codegen, and headless **Blender 5.2 LTS**.

![Three2Asset Multi-Engine Export Pipeline](../assets/promo/pipeline-architecture-diagram.png)

---

## Multi-Engine Preset Matrix

| Target Engine | Output Folder | Primary Files | Coords / Units | Normal Map Y | Channel Packing | `gltfpack` Preset & Rules |
|---|---|---|---|---|---|---|
| **Unreal Engine 5 (5.4–5.6+)** | `presets/ue5/` | `asset_ue5_interchange.glb`, `asset_ue5.fbx`, `asset_ue5.usd`, `ue5_interchange_import.py` | LH, `+Z` up, `cm` (`×100`) | **DirectX (`-Y`)** *(pre-flipped in `T_*_Normal_DX.png`)* | **ORM** (`R=AO, G=Rough, B=Metal`, `TC_Masks`, Linear) | `-noq -kn -km -ke` (unquantized; UE5 Interchange lacks native meshopt) |
| **Unity 6 (`glTFast 6.2` / FBX)** | `presets/unity/` | `asset_unity_gltfast.glb`, `asset_unity.fbx`, `Three2AssetImportPostprocessor.cs` | LH, `+Y` up, `m` | **OpenGL (`+Y`)** | **URP** `MetallicSmoothness` (`R=Metal, A=1-Rough`) + `AO`; **HDRP** `MaskMap` (`R=Metal, G=AO, B=0, A=1-Rough`) | `-kn -km -ke` (**NEVER `-cz`, `-ce khr`, or `-tw`**) |
| **Godot 4 (4.3–4.6)** | `presets/godot/` | `asset_godot.glb` | RH, `+Y` up, `m` | **OpenGL (`+Y`)** | **ORM** (`ORMMaterial3D`) | `-noq -kn -km -ke` (core Godot requires unquantized positions) |
| **Roblox Studio** | `presets/roblox/` | `asset_roblox.glb` *(+ `asset_roblox_opt.glb`)*, unpacked PNGs | RH, `+Y` up, `studs` (`×3.5714`) | **OpenGL (`+Y`)** | **Unpacked PNGs** (`ColorMap`, `NormalMap`, `RoughnessMap`, `MetalnessMap`, `EmissiveMask`; no AO) | `-noq -kn -km -ke`; **`<= 20,000` tris/MeshPart**; `UV0 ∈ [0,1]`; **`<= 1024px`** |
| **Web / Three.js (r187+)** | `presets/web/` | `asset_web.glb` | RH, `+Y` up, `m` | **OpenGL (`+Y`)** | **ORM** | `-cc -tc color -tu normal,attrib -kn -km -ke -tl 2048` (auto-falls back without KTX2 if unavailable) |
| **React Three Fiber (R3F v9 / React 19)** | `presets/r3f/` | `asset_r3f.glb`, `<AssetName>.tsx` | RH, `+Y` up, `m` | **OpenGL (`+Y`)** | **ORM** | `-cc -noq -kn -km -ke` (Drei `useGLTF` built-in Meshopt without KTX2; `-noq` preserves exact named mesh nodes) |
| **Apple / AR & visionOS** | `presets/usdz/` | `asset.usdz` | RH, `+Y` up, `m` | **OpenGL (`+Y`)** | `UsdPreviewSurface` | Blender 5.2 `wm.usd_export` (`2048px` profile) |

### Hard 3D Safety Invariants Enforced Automatically

- **Never optimize `.vrm` avatars with `gltfpack`** (`GAME-001` guard rejects `.vrm` paths).
- **Never alter winding or negative scale after MikkTSpace tangents** — mirrored meshes (`scale.x = -1`) are triangle-flipped *before* UV unwrapping and tangent computation.
- **Unity `glTFast 6.2` safety** — `t2a-export` rejects `-cz`, `-ce khr`, and `-tw` flags automatically.
- **No quantization on UE5 / Godot 4 / Roblox / R3F** — `-noq` is enforced on every `gltfpack` invocation for those targets.

---

## 1. Unreal Engine 5 (5.4 – 5.6+)

**Files in `presets/ue5/`:**
- `asset_ue5_interchange.glb` — Unquantized glTF 2.0 ready for UE5 Interchange
- `asset_ue5.fbx` — Triangulated FBX with tangent space and `FBX_SCALE_UNITS` (cm)
- `asset_ue5.usd` — USD with MaterialX + UsdPreviewSurface networks
- `ue5_interchange_import.py` — Automated UE5 Editor Python texture importer
- `textures/T_<Material>_BaseColor.png` *(sRGB)*
- `textures/T_<Material>_Normal_DX.png` *(Linear, **DirectX `-Y` green pre-flipped**)*
- `textures/T_<Material>_ORM.png` *(Linear, **R = AO**, **G = Roughness**, **B = Metallic**)*
- `textures/T_<Material>_Emissive.png` *(sRGB, emitted when material glows)*
- *(When Blender runs USD export, `textures/` also contains OpenGL `<Material>_BaseColor.png` / `<Material>_Normal.png` / `<Material>_Orm.png` referenced by `asset_ue5.usd` — always use the `T_*` prefixed files for FBX/Manual UE5 wiring!)*

### Path A — Fast glTF Interchange Import (Recommended)

1. Drag **`presets/ue5/asset_ue5_interchange.glb`** into the UE5 Content Browser.
2. In the **Interchange Import** dialog:
   - Keep **Import Materials** and **Import Textures** enabled.
   - Verify **Import Normals & Tangents** preserves embedded MikkTSpace tangents (`Import Normals and Tangents`).
3. Confirm your ORM texture asset has **`sRGB = false`** and **Compression Settings = `Masks (no sRGB)` (`TC_Masks`)**.

### Path B — FBX + Automated Texture Script (Zero Green-Channel Guesswork)

1. Import **`presets/ue5/asset_ue5.fbx`** into `/Game/Three2Asset/` (keep **Import Normals and Tangents** enabled).
2. In UE5, open **Tools → Execute Python Script...** and select **`presets/ue5/ue5_interchange_import.py`** (keep it next to its `textures/` folder).
3. The script automatically imports every texture into `/Game/Three2Asset/Textures` and sets:
   - `T_*_ORM.png`: `srgb = False`, `compression_settings = TC_MASKS`
   - `T_*_Normal_DX.png`: `srgb = False`, **`flip_green_channel = False`**, `compression_settings = TC_NORMALMAP`
4. Wire your Material: `BaseColor` → Base Color, `ORM.R` → Ambient Occlusion, `ORM.G` → Roughness, `ORM.B` → Metallic, `Normal_DX` → Normal, and `Emissive` → Emissive Color.

> **Why `flip_green_channel = False` matters:** `T_*_Normal_DX.png` is *already* converted from OpenGL `+Y` to DirectX `-Y` during export. Enabling "Flip Green Channel" in UE5 would double-flip it back to OpenGL and invert bumps/bevels!

---

## 2. Unity 6 (`glTFast 6.2` & FBX URP / HDRP)

**Files in `presets/unity/`:**
- `asset_unity_gltfast.glb` — `glTFast 6.2`-safe GLB (`-kn -km -ke`)
- `asset_unity.fbx` — Triangulated FBX with baked space transform and MikkTSpace tangents
- `Three2AssetImportPostprocessor.cs` — Unity Editor `AssetPostprocessor` auto-wiring URP & HDRP *(when Blender runs, an equivalent `Three2AssetFbxMaterialPostprocessor.cs` is also emitted — copy only **`Three2AssetImportPostprocessor.cs`** into `Assets/Editor/` so you don't run duplicate postprocessors)*
- `textures/T_<Material>_BaseMap.png` *(sRGB)*
- `textures/T_<Material>_Normal_GL.png` *(Linear, OpenGL `+Y`)*
- `textures/T_<Material>_MetallicSmoothness.png` *(Linear, URP: **R = Metallic** — or grayscale `RGB = Metallic` with `--no-blender` — and **A = Smoothness = `1 - Roughness`**)*
- `textures/T_<Material>_AO.png` *(Linear, URP Ambient Occlusion)*
- `textures/T_<Material>_MaskMap.png` *(Linear, HDRP: **R = Metallic**, **G = AO**, **B = 0**, **A = Smoothness**)*
- `textures/T_<Material>_Emissive.png` *(sRGB, when present)*

### Path A — `glTFast 6.2` Direct GLB Import (Fastest)

1. Install **`com.unity.cloud.gltfast` (6.2+)** via Unity Package Manager.
2. Drop **`presets/unity/asset_unity_gltfast.glb`** into your `Assets/` folder.
3. `glTFast` automatically imports the mesh, preserves MikkTSpace tangents, and swizzles ORM channels for your active render pipeline (URP/HDRP/Built-in).

> **Safety reminder:** Never manually re-pack Unity GLBs with `gltfpack -cz`, `-ce khr`, or `-tw` (WebP) — `glTFast 6.2` cannot decode them. Three2Asset enforces `-kn -km -ke` automatically.

### Path B — FBX + Zero-Setup C# Postprocessor (URP & HDRP)

1. Copy **`presets/unity/Three2AssetImportPostprocessor.cs`** into **`Assets/Editor/`** inside your Unity project first and wait for script compilation.
2. Copy **`presets/unity/asset_unity.fbx`** and the entire **`presets/unity/textures/`** folder into the **same** subfolder (e.g. `Assets/Models/Turret/`).
3. The postprocessor automatically:
   - Configures `ModelImporter`: `globalScale = 1f`, `useFileScale = true`, `importNormals = Import`, `importTangents = Import`.
   - Marks `*_Normal_GL.png` as `TextureImporterType.NormalMap` (`sRGB = false`) and disables `sRGB` on `*_MetallicSmoothness`, `*_MaskMap`, and `*_AO`.
   - Detects whether your project uses **URP** (`Universal Render Pipeline/Lit`) or **HDRP** (`HDRP/Lit`) and binds every texture slot and shader keyword (`_NORMALMAP`, `_METALLICSPECGLOSSMAP`, `_MASKMAP`, `_EMISSION`) automatically!

---

## 3. Godot 4 (4.3 – 4.6)

**Files in `presets/godot/`:**
- `asset_godot.glb` — Unquantized glTF 2.0 (`gltfpack -noq -kn -km -ke`) with OpenGL `+Y` normals, ORM packing, and embedded MikkTSpace tangents.

### Import Steps

1. Copy **`presets/godot/asset_godot.glb`** into your Godot project's `res://assets/` folder.
2. Double-click the imported `.glb` in the FileSystem dock to inspect the **Advanced Import Settings**:
   - Godot's `GLTFDocument` natively uses Right-Handed `+Y` up meters and OpenGL `+Y` tangent-space normals — **zero axis or green-channel flipping required**.
   - Every `StandardMaterial3D` / `ORMMaterial3D` receives packed ORM (`R = AO`, `G = Roughness`, `B = Metallic`) and preserved `SkeletonIR` pivot nodes in the scene tree.
3. If your asset uses high-intensity HDR emissive (`KHR_materials_emissive_strength`), enable **Glow** in your `WorldEnvironment` to match bloom look-dev.

---

## 4. Roblox Studio

Roblox has strict platform limits (`<= 20,000` triangles per MeshPart, `UV0 ∈ [0, 1]`, `1024×1024` max texture resolution, unpacked `SurfaceAppearance` maps without an AO slot). Three2Asset enforces **every one of these rules automatically**.

**Files in `presets/roblox/`:**
- `asset_roblox.glb` *(and `asset_roblox_opt.glb` when both Blender and `gltfpack` are installed)* — Scaled to studs (`--roblox-stud-scale 3.5714`, `1 / 0.28` m/stud), automatically collapse-decimated to Roblox's `<= 20,000` tris/MeshPart platform cap by Blender 5.2, and `TEXCOORD_0` validated/clamped inside `[0, 1]`.
- `textures/<Material>_ColorMap.png` *(sRGB, `<= 1024px`)*
- `textures/<Material>_NormalMap.png` *(Linear, OpenGL `+Y`, `<= 1024px`)*
- `textures/<Material>_RoughnessMap.png` *(Linear grayscale, `<= 1024px`)*
- `textures/<Material>_MetalnessMap.png` *(Linear grayscale, `<= 1024px`)*
- `textures/<Material>_EmissiveMask.png` *(Linear luminance mask, `<= 1024px`, emitted when glowing)*

### Import Steps

1. Open Roblox Studio and launch **Avatar → Import 3D** (or **Home → Import 3D**).
2. Select **`presets/roblox/asset_roblox.glb`** (prefer `asset_roblox.glb` if you want zero post-processing, or `asset_roblox_opt.glb` for smaller file size).
3. Verify the scale preview matches studs (`1 meter ≈ 3.5714 studs`). If you want meters 1:1 instead, re-export with `--roblox-stud-scale 1.0`.
4. If assigning PBR manually via a `SurfaceAppearance` child on each `MeshPart`, upload and assign the unpacked PNGs from `presets/roblox/textures/`:
   - `ColorMap` ← `<Material>_ColorMap.png`
   - `NormalMap` ← `<Material>_NormalMap.png`
   - `RoughnessMap` ← `<Material>_RoughnessMap.png`
   - `MetalnessMap` ← `<Material>_MetalnessMap.png`

---

## 5. Web / Three.js (r187+)

**Files in `presets/web/`:**
- `asset_web.glb` — Optimized with `gltfpack -cc -tc color -tu normal,attrib -kn -km -ke -tl 2048` (Meshopt geometry compression + KTX2/BasisU textures capped at `2048px`; automatically retries without KTX2 if BasisU encoding is unavailable).

### Minimal Three.js Loader Snippet

*(Copy `basis_transcoder.js` and `basis_transcoder.wasm` from `node_modules/three/examples/jsm/libs/basis/` into your static `/basis/` directory before using `KTX2Loader`.)*

```js
import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { KTX2Loader } from "three/examples/jsm/loaders/KTX2Loader.js";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";

const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.toneMapping = THREE.NeutralToneMapping; // Matches Three2Asset parity QA!
renderer.toneMappingExposure = 1.0;

const ktx2Loader = new KTX2Loader()
  .setTranscoderPath("/basis/")
  .detectSupport(renderer);

const loader = new GLTFLoader();
loader.setMeshoptDecoder(MeshoptDecoder);
loader.setKTX2Loader(ktx2Loader);

const gltf = await loader.loadAsync("/presets/web/asset_web.glb");
scene.add(gltf.scene);
```

---

## 6. React Three Fiber (R3F v9 / React 19 `.tsx`)

Include **`r3f`** in `--targets` (or toggle **`R3F (.tsx)`** in `t2a-studio`) to emit a zero-boilerplate R3F bundle:

**Files in `presets/r3f/`:**
- `asset_r3f.glb` — Meshopt-packed with **`gltfpack -cc -noq -kn -km -ke`** (no KTX2 transcoding required because `@react-three/drei`'s `useGLTF` includes `MeshoptDecoder` out of the box, and `-noq` preserves exact named mesh nodes).
- `<AssetName>.tsx` — Strictly typed React 19 / R3F v9 component (`ThreeElements["group"] & { modelUrl?: string }`, uniquely disambiguated node & material types, `<skinnedMesh>` support when rigged, `castShadow receiveShadow`, and `useGLTF.preload(DEFAULT_MODEL_URL)`).

### Drop-In Steps

1. Copy `presets/r3f/asset_r3f.glb` to your app's `public/models/` directory.
2. Copy `presets/r3f/<AssetName>.tsx` into `src/components/`.
3. Render `<AssetName modelUrl="/models/asset_r3f.glb" />` inside `<Canvas gl={{ toneMapping: THREE.NeutralToneMapping }}>`.

See [04 — React Three Fiber Guide](04-React-Three-Fiber-Guide.md#exporting-typed-r3f-components---targets-r3f) for the full generated component walkthrough.

---

## 7. Apple / AR Quick Look & visionOS (`.usdz`)

**Files in `presets/usdz/`:**
- `asset.usdz` — Self-contained USDZ archive generated by Blender 5.2's `wm.usd_export` (`UsdPreviewSurface`, Right-Handed, `+Y` up, meters, OpenGL `+Y` normals).

### Preview & Ship

- **macOS:** Select `asset.usdz` in Finder and press **Spacebar** for instant Quick Look, or open in **Reality Composer Pro** for visionOS scenes.
- **iOS Safari AR Quick Look:** Link directly from HTML:

```html
<a rel="ar" href="/assets/asset.usdz">
  <img src="/assets/preview.png" alt="View in AR" />
</a>
```

---

## Running Without Blender (`--no-blender`)

If Blender 5.2 LTS is not installed (or you pass `--no-blender` for faster iteration), here is what still runs natively in Rust + `gltfpack`:

| Output | Available Without Blender? |
|---|---|
| `canonical/asset.glb`, `asset-ir.json`, `skeleton-ir.json`, `textures/*`, `asset-bundle.zip` | **Yes** |
| 14-View FLIP / IoU / dE00 / SSIM / World Normal QA + `qa-contact-sheet.png` | **Yes** |
| `presets/r3f/asset_r3f.glb` + `<AssetName>.tsx` | **Yes** *(uses `gltfpack -cc -noq` when present, or copies `canonical/asset.glb` automatically)* |
| `presets/ue5/asset_ue5_interchange.glb`, `ue5_interchange_import.py`, `T_*_Normal_DX.png`, `T_*_ORM.png` | **Yes** *(requires `gltfpack` for `.glb`)* |
| `presets/unity/asset_unity_gltfast.glb`, `Three2AssetImportPostprocessor.cs`, URP/HDRP packed PNGs | **Yes** *(requires `gltfpack` for `.glb`)* |
| `presets/godot/asset_godot.glb` and `presets/web/asset_web.glb` | **Yes** *(requires `gltfpack`; Godot can also be exported by Blender if `gltfpack` is absent)* |
| `presets/roblox/textures/*` (unpacked `<=1024px` PNGs) + `asset_roblox.glb` (via `gltfpack`) | **Yes** *(no automatic >20k collapse decimation or stud scaling)* |
| `.fbx` (UE5/Unity), `.usd` (UE5), `.usdz` (Apple), Roblox decimation/stud scaling, `--clay-mode quad`, `blender-audit.json` | **Requires Blender 5.2 LTS** |

---

[← 04 — React Three Fiber Guide](04-React-Three-Fiber-Guide.md) · [Wiki Home](README.md) · **Next:** [06 — Visual Parity QA & Troubleshooting →](06-Visual-Parity-QA-and-Troubleshooting.md)
