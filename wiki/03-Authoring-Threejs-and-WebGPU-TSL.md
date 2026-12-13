# 03 — Authoring Three.js & WebGPU/TSL Scenes

[← 02 — CLI & REST API Reference](02-CLI-and-REST-API-Reference.md) · [Wiki Home](README.md) · **Next:** [04 — React Three Fiber Guide →](04-React-Three-Fiber-Guide.md)

Three2Asset compiles your Three.js and WebGPU/TSL code **as-is** with minimal boilerplate. Following a few simple authoring habits makes your exported meshes cleaner, your proto-skeletons smarter, and your 14-view visual parity scores effortless to pass.

---

## Supported Entry Shapes

Three2Asset parses your file with `oxc` (supporting `.js`, `.mjs`, `.ts`, `.mts`, `.jsx`, `.tsx`) and detects one of four entry shapes:

| Entry Shape | When It Applies | How Three2Asset Mounts It |
|---|---|---|
| **`factory`** *(recommended for vanilla JS/TS & WebGPU/TSL)* | Exports `default` or any named factory: `createScene`, `buildScene`, `createAsset`, `buildAsset`, `createModel`, `makeScene`, `initScene`, or `scene`. | Calls your factory (or reads the exported `THREE.Scene` / `THREE.Object3D`) inside a deterministic managed renderer. |
| **`vanilla-side-effect`** | No factory export and no R3F JSX; creates a `THREE.Scene` and calls `renderer.render(scene, camera)` at module level. | Intercepts `WebGLRenderer` / `WebGPURenderer` and captures the scene directly. |
| **`r3f-canvas`** | React Three Fiber component returning `<Canvas>...</Canvas>`. | Renders your component into the sandbox root (auto-configuring `WebGPURenderer` when TSL is present). See [04 — React Three Fiber Guide](04-React-Three-Fiber-Guide.md). |
| **`r3f-bare`** | Bare React Three Fiber component returning `<group>` / `<mesh>` / Drei elements without `<Canvas>`. | Automatically wraps your component in a managed `<Canvas>` (WebGL2 or WebGPU/TSL). See [04 — React Three Fiber Guide](04-React-Three-Fiber-Guide.md). |

### Minimal Factory Example (Recommended Pattern)

```js
import * as THREE from "three";

export function createScene() {
  const scene = new THREE.Scene();
  const root = new THREE.Group();
  root.name = "anvil_root";

  const iron = new THREE.MeshStandardMaterial({
    color: "#363b42",
    metalness: 0.88,
    roughness: 0.34,
  });

  const body = new THREE.Mesh(new THREE.BoxGeometry(0.9, 0.45, 0.42), iron);
  body.name = "anvil_body";
  body.position.y = 0.225;
  root.add(body);

  scene.add(root);
  return scene;
}

export default createScene;
```

> **Coordinate & Unit Tip:** Author your assets **Y-up** in **meters** (`1 unit = 1 m`) standing near `Y = 0`. Three2Asset automatically normalizes the final pivot to bottom-center (`minY = 0`), repairs any negative-scale winding (`scale.x = -1`), and scales accurately when exporting to Unreal Engine (`cm`, `×100`) or Roblox (`studs`, `×3.5714`).

---

## Offline Sandbox Imports (Pinned Packages & Local Modules)

Because Three2Asset executes code inside an **air-gapped offline sandbox** (all `http://`, `https://`, `ws://`, and `file://` fetches are blocked to prevent SSRF and ensure deterministic builds), **pinned vendor packages** and **local relative imports (`./` and `../`)** are resolved natively from `product/assets/sandbox/vendor.min.js` and the loopback module server:

| Category | Pinned Version | Supported Import Specifiers |
|---|---|---|
| **Three.js Core & WebGPU/TSL** | `three@0.187.0` | `three`, `three/webgpu`, `three/tsl` |
| **React & R3F** | `react@19.3.1`, `@react-three/fiber@9.8.2` | `react`, `react-dom`, `react-dom/client`, `react/jsx-runtime`, `react/jsx-dev-runtime`, `@react-three/fiber` |
| **React Three Drei** | `@react-three/drei@10.7.9` | `@react-three/drei` *(with automatic studio filtering & `TransformControls` child preservation)* |
| **Three Stdlib** | `three-stdlib@2.36.1` | `three-stdlib` |
| **Custom Shader Material** | `three-custom-shader-material@6.4.0` | `three-custom-shader-material`, `three-custom-shader-material/vanilla` |
| **BVH Raycasting** | `three-mesh-bvh@0.10.0` | `three-mesh-bvh` |
| **Procedural Noise** | `simplex-noise@4.0.3` | `simplex-noise` |
| **Math & Random Utilities** | `maath@0.10.8` | `maath`, `maath/buffer`, `maath/easing`, `maath/geometry`, `maath/matrix`, `maath/misc`, `maath/random`, `maath/three`, `maath/triangle`, `maath/vector2`, `maath/vector3` |
| **Three.js Addons — Loaders** *(both `three/addons/*` and `three/examples/jsm/*`)* | `three@0.187.0` | `loaders/GLTFLoader.js`, `loaders/DRACOLoader.js`, `loaders/KTX2Loader.js`, `loaders/OBJLoader.js`, `loaders/FBXLoader.js`, `loaders/STLLoader.js`, `loaders/SVGLoader.js`, `loaders/FontLoader.js`, `loaders/RGBELoader.js`, `loaders/EXRLoader.js` |
| **Three.js Addons — Geometries** *(both `three/addons/*` and `three/examples/jsm/*`)* | `three@0.187.0` | `geometries/RoundedBoxGeometry.js`, `geometries/TeapotGeometry.js`, `geometries/ParametricGeometry.js`, `geometries/TextGeometry.js`, `geometries/DecalGeometry.js`, `geometries/ConvexGeometry.js` |
| **Three.js Addons — Utils, Curves, Controls & Modifiers** *(both `three/addons/*` and `three/examples/jsm/*`)* | `three@0.187.0` | `environments/RoomEnvironment.js`, `utils/BufferGeometryUtils.js`, `utils/SkeletonUtils.js`, `controls/OrbitControls.js`, `curves/CurveExtras.js`, `modifiers/SimplifyModifier.js` |
| **Local Relative Modules** | Native `oxc` graph | Any `./...` or `../...` `.js`, `.mjs`, `.ts`, `.jsx`, `.tsx` module (up to 64 files via `three2asset convert` CLI or `POST /api/jobs` `extraFiles`). |

**Rules to keep in mind:**
- **Never import remote CDN URLs** (`https://unpkg.com/...`, `https://esm.sh/...`) — the transpiler rejects remote imports before launch.
- **Never fetch external texture images over the network** — generate procedural textures with **`THREE.CanvasTexture`**, TSL nodes, `simplex-noise`, or GLSL math instead.
- When creating `THREE.CanvasTexture`:
  - Set `tex.colorSpace = THREE.SRGBColorSpace` for **albedo / base color** and **emissive** maps.
  - Leave `tex.colorSpace` at default linear for **bump**, **normal**, **roughness**, **metalness**, and **alpha** maps.

---

## Authoring First-Class WebGPU + TSL Materials

Three2Asset treats **`three/webgpu`** and **`three/tsl`** as first-class citizens. Whenever your file (or any imported local helper module) imports `three/webgpu` or `three/tsl` — or constructs `MeshStandardNodeMaterial` / `MeshPhysicalNodeMaterial` — the compiler switches to **`webgpu-tsl`** mode:

- **Vertex displacement (`mat.positionNode`)** is evaluated on the GPU and read back before UV unwrapping, so your exported mesh has the exact displaced silhouette.
- **PBR material nodes** (`colorNode`, `roughnessNode`, `metalnessNode`, `emissiveNode`, `normalNode`) are evaluated directly in UV space via `material.mrtNode` into linear 32-bit float AOVs, dilated via `wgpu` JFA, and linearly SSAA-downsampled.

### Clean WebGPU + TSL Example

```js
import * as THREE from "three/webgpu";
import {
  abs, clamp, cos, float, mix, mx_fractal_noise_float,
  normalLocal, positionLocal, positionWorld, pow, sin, smoothstep, vec3,
} from "three/tsl";

export function createScene() {
  const scene = new THREE.Scene();

  const mat = new THREE.MeshPhysicalNodeMaterial({
    ior: 1.54,
    clearcoat: 0.85,
    clearcoatRoughness: 0.12,
  });

  // 1. GPU Vertex Displacement (read back into exact ClayMeshIR geometry)
  const ripple = sin(positionLocal.y.mul(10.0)).mul(cos(positionLocal.x.mul(8.0))).mul(0.02);
  mat.positionNode = positionLocal.add(normalLocal.mul(ripple));

  // 2. World-Space Procedural PBR (camera-independent = 1:1 bakeable!)
  const grain = mx_fractal_noise_float(positionWorld.mul(3.5)).mul(0.5).add(0.5);
  const heightGrad = clamp(positionWorld.y.div(1.4), 0.0, 1.0);

  mat.colorNode = mix(vec3(0.12, 0.16, 0.28), vec3(0.32, 0.78, 0.92), smoothstep(0.2, 0.85, grain));
  mat.roughnessNode = clamp(float(0.15).add(grain.mul(0.35)), 0.08, 0.85);
  mat.metalnessNode = smoothstep(0.6, 0.9, heightGrad).mul(0.4);

  // 3. HDR Emissive (>1.0 automatically exports KHR_materials_emissive_strength)
  const veins = pow(abs(sin(positionWorld.y.mul(12.0).add(grain.mul(3.0)))), float(6.0));
  mat.emissiveNode = vec3(0.2, 0.9, 1.0).mul(veins.mul(2.2));

  const mesh = new THREE.Mesh(new THREE.CylinderGeometry(0.24, 0.34, 1.3, 24, 24), mat);
  mesh.name = "tsl_crystal_pillar";
  mesh.position.y = 0.65;
  scene.add(mesh);

  return scene;
}

export default createScene;
```

### TSL Best Practices

1. **Use `positionLocal`, `positionWorld`, `normalLocal`, `normalWorld`, or `uv()`** for procedural detail. Avoid `screenUV`, `viewportUV`, or `positionViewDirection` (which depend on a single camera angle).
2. **Use `MeshStandardNodeMaterial` or `MeshPhysicalNodeMaterial`** rather than `MeshBasicNodeMaterial` if you want metallic, roughness, normal, and AO maps.
3. **Keep HDR emissive math above `1.0` when glowing** — Three2Asset preserves the peak HDR scale in glTF `KHR_materials_emissive_strength` while normalizing the PNG to `[0, 1]` without clipping.
4. **Reference-Photo Pure-Math Pattern:** For realistic props, animals, vehicles, or architecture inspired by reference photos, pair analytical silhouettes (`LatheGeometry`, `TubeGeometry`, `ExtrudeGeometry`, `RoundedBoxGeometry`) with layered TSL procedural materials (see all 16 verified examples in `product/fixtures/real-world/` and their shared `./rw_kit.js` helper).

![Real-World Reference Photo to Pure-Math 3D Workflow](../assets/promo/real-world-photo-to-3d.png)

---

## Authoring WebGL2 PBR, `onBeforeCompile`, CSM, Instancing & Skinned Meshes

### `MeshStandardMaterial` / `MeshPhysicalMaterial` + `onBeforeCompile` (or `three-custom-shader-material`)

Three2Asset supports both standard `onBeforeCompile` hooks and `three-custom-shader-material` (`CustomShaderMaterial` / `three-custom-shader-material/vanilla`). It patches your material automatically right before `#include <lights_physical_fragment>` so every procedural tweak you make to `diffuseColor`, `roughnessFactor`, `metalnessFactor`, `totalEmissiveRadiance`, and vertex `transformed` bakes cleanly into 5-attachment MRT AOVs:

- Modify vertex displacement inside **`#include <begin_vertex>`** (`transformed += normal * ...`).
- Compute world-space varyings inside **`#include <worldpos_vertex>`**.
- Modify albedo inside **`#include <color_fragment>`** (`diffuseColor.rgb = ...`).
- Modify roughness/metalness inside **`#include <roughnessmap_fragment>`** and **`#include <metalnessmap_fragment>`**.
- Modify glow inside **`#include <emissivemap_fragment>`** (`totalEmissiveRadiance *= ...`).
- Set **`material.customProgramCacheKey = () => "my-unique-shader-v1"`** so Three.js does not collide compiled programs across materials.

See `product/fixtures/02-procedural-relic.js` for a complete reference implementation.

### Physical Material Properties Preserved in glTF

| Three.js Property / Material | glTF 2.0 Output |
|---|---|
| `ShaderMaterial`, `RawShaderMaterial`, `MeshToonMaterial` | `KHR_materials_unlit` |
| `emissiveIntensity > 1.0` / HDR `emissiveNode` | `KHR_materials_emissive_strength` |
| `ior` *(when != 1.5)* | `KHR_materials_ior` |
| `transmission`, `thickness`, `attenuationColor`, `attenuationDistance` | `KHR_materials_transmission` + `KHR_materials_volume` |
| `clearcoat`, `clearcoatRoughness` (+ baked clearcoat/normal maps) | `KHR_materials_clearcoat` |
| `iridescence`, `iridescenceIOR` | `KHR_materials_iridescence` |
| `sheen`, `sheenColor`, `sheenRoughness` | `KHR_materials_sheen` |
| `anisotropy`, `anisotropyRotation` | `KHR_materials_anisotropy` |
| `dispersion` | `KHR_materials_dispersion` |
| `specularIntensity`, `specularColor` | `KHR_materials_specular` |
| `alphaTest` (e.g. `0.5`) | `alphaMode: "MASK"` + `alphaCutoff` |
| `transparent: true` | `alphaMode: "BLEND"` |
| `side: THREE.DoubleSide` | `doubleSided: true` |

### `InstancedMesh`, `BatchedMesh`, `SkinnedMesh` & Non-Mesh Primitives

- **`THREE.InstancedMesh` & `THREE.BatchedMesh`:** Remember to set `instancedMesh.instanceMatrix.needsUpdate = true` and (if colored) `instancedMesh.instanceColor.needsUpdate = true`. Three2Asset automatically unpacks instances whenever per-instance colors, custom instanced attributes, world-space procedural shaders, or engine presets (FBX / Roblox) require explicit baked geometry.
- **`THREE.SkinnedMesh`:** Skin joint indices (`skinIndex`), weights (`skinWeight`), and bone node hierarchies are extracted into `SkeletonIR`, preserved in `canonical/asset.glb`, and emitted as `<skinnedMesh>` elements in `--targets r3f` `.tsx` components.
- **`Line`, `LineSegments`, `Points`, and `Sprite`:** Converted into bakeable ribbon, marker, and plane triangle proxies with unlit proxy materials alongside standard triangle meshes.

### Choosing a Clay Topology Mode (`--clay-mode`)

| Mode | Best For | What It Does |
|---|---|---|
| **`hard-surface`** *(default)* | Mechanical props, buildings, vehicles, furniture, kitbashed assets | Preserves crisp separate submeshes with a unified `aBakeUv` atlas and MikkTSpace tangents. Zero boolean slivers. |
| **`manifold`** | Glass, crystal, liquids, transmissive or refractive assets | Runs watertight 2-manifold topology conditioning. Pass `--clay-mode manifold` explicitly (or select `Manifold` in Studio) for refractive assets. |
| **`quad`** | Dense organic sculpts or displaced meshes needing clean quad flow | Runs headless Blender 5.2 **Quadriflow** remeshing (`--quad-faces`, default `10000`) + high-to-low Cycles cage bake. Requires Blender 5.2. |

---

## Structuring Clean Proto-Skeletons (`SkeletonIR`)

Even for unskinned procedural assets (ready for rigging in Blender/UE5/Unity/Mixamo), Three2Asset extracts a **3-tier `SkeletonIR`** (`canonical/skeleton-ir.json` + empty pivot nodes inside `canonical/asset.glb`):

1. **Tier 1 — Transform Hierarchy:** Name your `THREE.Group` pivots cleanly (e.g. `turret_root`, `yaw_ring_pivot`, `elevation_cradle_pivot`, `wheel_front_left`). Every named group becomes an articulated pivot node.
2. **Tier 2 — Analytical Primitive Spines:** Do not prematurely merge simple primitives if you want exact centerlines! Three2Asset reads live geometry parameters from:
   - `TubeGeometry` (exact `CatmullRomCurve3` Frenet frames + radii)
   - `LatheGeometry` (axis of revolution + profile radii)
   - `CylinderGeometry`, `CapsuleGeometry`, `ConeGeometry` (principal axis + radii)
   - `ExtrudeGeometry` (extrusion axis + depth)
3. **Tier 3 — Laplacian Curve-Skeleton Fallback:** Any merged, sculpted, or displaced mesh not covered by Tier 2 automatically gets deterministic cotangent-Laplacian curve-skeleton contraction (`t2a-geom`).
4. **Automatic X-Symmetry Pairing:** Mirrored left/right groups (including `scale.set(-1, 1, 1)`) are automatically repaired for CCW triangle winding and recorded in `skeleton.symmetryPairs`.

---

## Controlling the Studio Filter (Asset vs Stage Props)

Scenes pasted from demos or CodePen often include lights, cameras, grid helpers, Drei stage props, studio floor planes, shadow catchers, and skyboxes. Three2Asset automatically classifies every node into **`Asset`** vs **`StudioExcluded`**:

### What Is Automatically Excluded

- **Deterministic Exclusions:**
  - All Lights (`AmbientLight`, `DirectionalLight`, `PointLight`, `SpotLight`, `HemisphereLight`, `RectAreaLight`, `LightProbe`)
  - All Cameras (`PerspectiveCamera`, `OrthographicCamera`, `CubeCamera`, etc.)
  - All Helpers (`GridHelper`, `AxesHelper`, `BoxHelper`, `ArrowHelper`, `SkeletonHelper`, `CameraHelper`, etc.)
  - UI, Drei & Staging objects (`Html`, `CSS2DObject`, `CSS3DObject`, `OrbitControls`, `CameraControls`, `TransformControls` gizmos — *preserving user asset children inside `TransformControls`*, `GizmoHelper`, `Environment`, `ContactShadows`, `AccumulativeShadows`, `Lightformer`, `Sky`, `Stars`, `Sparkles`, `Backdrop`, `Grid`, `Shadow`, `Stage`, `Stats`, `PerformanceMonitor`, `EffectComposer`)
  - Invisible nodes (`obj.visible = false`, unless overridden)
- **Heuristic Exclusions:**
  - Any mesh using `THREE.ShadowMaterial`
  - Large `THREE.BackSide` skybox / skydome spheres (`>= 25 m`, `>= 3×` core asset extent, or named `sky`, `skybox`, `skydome`, `env_sphere`, `backdrop_dome`)
  - Oversized flat planes near `minY` (`>= 3.5×` asset footprint, or `>= 2×` when named `studio`, `floor`, `ground`, `backdrop`, `cyclorama`, `shadow_catcher`, `stage_plane`)

### Explicit Tagging in Code (`userData`)

If a heuristic ever guesses wrong — for example, you are converting an **architectural floor tile** or a **custom stone base** that should stay in the asset, or a **turntable plinth** that should be excluded — tag it explicitly via `userData` (any of `three2assetRole`, `three2assetStudio`, or `studioTag` is recognized):

```js
// Force-include a flat floor mesh directly on the mesh so floor heuristics keep it
courtyardTile.userData.three2assetRole = "asset";

// Force-exclude a custom showcase pedestal or entire stage Group (inherits to children)
turntableStand.userData.three2assetRole = "studio";

// Equivalent aliases also supported:
turntableStand.userData.three2assetStudio = "studio";
turntableStand.userData.studioTag = "studio";
```

**Inheritance rules:** Tagging a parent `THREE.Group` with `userData.three2assetRole = "studio"` automatically excludes all of its child meshes too, while tagging a child group or mesh with `"asset"` stops ancestor `"studio"` exclusion. To override a floor/skybox heuristic on a specific mesh, place `"asset"` directly on that mesh.

In `t2a-studio`, you can also toggle individual nodes interactively in **`Scene Filter`** (left pane), or pass `studioFilterOverrides` via the REST API.

---

## Fixing Unbakeable Shader Diagnostics

Before baking, Three2Asset scans both your JS/TS AST and embedded GLSL template strings for shader features that cannot be represented losslessly as static UV textures.

| Diagnostic Code | Severity | Triggering Symbols / Patterns | What Happens on Bake | How to Fix It |
|---|---|---|---|---|
| `T2A_UNBAKEABLE_VIEW_DEPENDENT` | Warning | `cameraPosition`, `viewDir`, `vViewPosition`, `cameraViewMatrix`, `positionViewDirection`, `normalView`, `viewDirection` | Bakes a single frozen view angle; live Fresnel/rim parallax is lost. | Replace manual Fresnel with physical PBR properties (`ior`, `clearcoat`, `sheen`, `iridescence`, `roughness`) so the target game engine computes view-dependent reflections dynamically. |
| `T2A_UNBAKEABLE_SCREEN_SPACE` | Warning | `gl_FragCoord`, `screenUV`, `viewportUV`, `viewportCoordinate`, `viewportResolution` | UV-space baking has no camera pixel coordinate; screen patterns distort or drop out. | Rewrite procedural patterns using object space (`positionLocal`), world space (`positionWorld`), or explicit `uv` coordinates. |
| `T2A_UNBAKEABLE_RAYMARCH_SDF` | **Error** | `raymarch`, `sdSphere`, `sdBox`, `sdTorus`, `sdCapsule`, `sdOctahedron`, `marchSteps`, or `ro + rd * ...` / `rayOrigin + rayDir * ...` | Volumetric raymarching has no real triangle surface to unwrap or texture-bake. | Polygonize the SDF into explicit triangle geometry (e.g., Marching Cubes / procedural `BufferGeometry` / primitives) before baking. |
| `T2A_UNBAKEABLE_TIME_VARYING` | Warning | `uTime`, `u_time`, `iTime`, `elapsedTime`, `getElapsedTime`, `timerLocal`, `timerGlobal`, TSL `time`, `useFrame` | Freezes animation at `--freeze-time` / `--freeze-frame` (`0.0 s` by default). | Set `--freeze-time <seconds>` (or Studio's **Freeze Time** control) to pick the exact hero pose you want captured. |
| `T2A_CUSTOM_SHADER_UNLIT_BAKE` | Warning | `ShaderMaterial`, `RawShaderMaterial`, `MeshToonMaterial` | Bypasses standard PBR channels and bakes `gl_FragColor` into **`KHR_materials_unlit`** (no normal/roughness/metalness maps). | Intentional for stylized/toon/hologram looks! If you actually want full PBR lighting in Unreal/Unity/Godot, switch to `MeshStandardMaterial` + `onBeforeCompile` / `CustomShaderMaterial`, or `MeshStandardNodeMaterial` + TSL. |
| `T2A_UNBAKEABLE_POSTPROCESSING` | Warning | Schema diagnostic for post-processing passes (`EffectComposer` is also excluded by the Studio Filter) | Screen-space bloom/DOF/chromatic aberration passes are ignored during surface baking. | Drive glow via HDR `emissiveIntensity > 1.0` / `emissiveNode` so target engine bloom reproduces the look naturally. |
| `T2A_UNBAKEABLE_DYNAMIC_ENV` | Warning | Schema diagnostic for dynamic environment probes | Reflections depend on the target engine's skybox/IBL probe. | Bake clean `roughness` and `metalness` maps so the target engine reflects its own environment accurately. |

---

[← 02 — CLI & REST API Reference](02-CLI-and-REST-API-Reference.md) · [Wiki Home](README.md) · **Next:** [04 — React Three Fiber Guide →](04-React-Three-Fiber-Guide.md)
