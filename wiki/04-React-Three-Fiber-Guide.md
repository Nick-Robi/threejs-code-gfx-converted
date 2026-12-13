# 04 — React Three Fiber (R3F) Guide

[← 03 — Authoring Three.js & WebGPU/TSL](03-Authoring-Threejs-and-WebGPU-TSL.md) · [Wiki Home](README.md) · **Next:** [05 — Game Engine Import Guides →](05-Game-Engine-Import-Guides.md)

Three2Asset treats **React Three Fiber (R3F v9 / React 19)** as a first-class input **and** first-class output target. It compiles `.tsx` and `.jsx` directly in Rust via `oxc_transformer` (automatic JSX runtime) with zero Vite/Webpack/Next.js build step, natively resolves local `./` and `../` imports, bundles **`@react-three/drei`**, supports **bare R3F + WebGPU/TSL**, freezes `useFrame` animations deterministically, and exports strictly typed **React 19 / R3F v9 `useGLTF` `.tsx` components** via `--targets r3f` (or the **`R3F (.tsx)`** toggle in `t2a-studio`).

---

## `<Canvas>` Scenes vs Bare Components

Three2Asset automatically detects whether your file renders its own `<Canvas>` or exports a bare 3D component — and **both modes work with WebGL2 PBR and WebGPU / TSL (`three/webgpu` + `three/tsl`)**:

### Option A — Bare Component (`entryShape: "r3f-bare"`, Recommended)

Default-export a component returning `<group>`, `<mesh>`, `<primitive>`, or Drei elements like `<RoundedBox>`. Three2Asset detects `needsCanvasWrap: true` and automatically wraps your component in a managed `<Canvas shadows dpr={1} camera={{ position: [2.4, 1.8, 2.8], fov: 42 }}>` with neutral lighting — and automatically upgrades that `<Canvas>` to an initialized **`THREE.WebGPURenderer`** whenever `three/webgpu` or `three/tsl` is used anywhere in your entry file or its local imports!

```tsx
import { useMemo } from "react";
import { RoundedBox } from "@react-three/drei";
import * as THREE from "three";

export default function BrassLantern() {
  const handleGeo = useMemo(
    () => new THREE.TorusGeometry(0.14, 0.018, 14, 32, Math.PI),
    [],
  );

  return (
    <group name="lantern_root" position={[0, 0, 0]}>
      <RoundedBox name="lantern_base" args={[0.52, 0.12, 0.52]} radius={0.02} smoothness={3} position={[0, 0.06, 0]}>
        <meshStandardMaterial color="#23262c" metalness={0.86} roughness={0.42} />
      </RoundedBox>

      <mesh name="lantern_glass" position={[0, 0.44, 0]}>
        <cylinderGeometry args={[0.19, 0.16, 0.54, 24]} />
        <meshPhysicalMaterial
          color="#eef8ff"
          transmission={0.92}
          transparent
          ior={1.52}
          thickness={0.18}
          roughness={0.08}
        />
      </mesh>

      <mesh name="lantern_core" position={[0, 0.42, 0]}>
        <capsuleGeometry args={[0.045, 0.18, 12, 20]} />
        <meshStandardMaterial
          color="#fff4cc"
          emissive="#ff9c2a"
          emissiveIntensity={3.5}
        />
      </mesh>

      <mesh name="lantern_handle" geometry={handleGeo} position={[0, 0.78, 0]}>
        <meshStandardMaterial color="#8f6b32" metalness={0.9} roughness={0.3} />
      </mesh>
    </group>
  );
}
```

See `product/fixtures/06-bare-r3f-lantern.tsx` and the 8 bare R3F real-world flagship fixtures in `product/fixtures/real-world/*.tsx` (7 using `@react-three/drei` `RoundedBox` / `Instances`, `08-ibiza-cliff-beach-cove.tsx` also using `simplex-noise`, and all sharing `./rw_kit.js`).

### Option B — Full `<Canvas>` Scene (`entryShape: "r3f-canvas"`)

If your file already wraps the scene in `<Canvas>` alongside lights, `<OrbitControls />`, `<Environment />`, `<ContactShadows />`, a studio floor, and `<gridHelper>`, you do **not** need to strip them out. Three2Asset mounts your `<Canvas>` directly and its Studio Filter automatically excludes staging helpers while preserving your asset meshes:

```tsx
import { Canvas } from "@react-three/fiber";
import { ContactShadows, Environment, Lightformer, OrbitControls, RoundedBox } from "@react-three/drei";

export default function TurretDemo() {
  return (
    <Canvas shadows camera={{ position: [2.8, 2.0, 3.2], fov: 42 }}>
      <ambientLight intensity={0.45} />
      <directionalLight position={[4, 6, 4]} intensity={2.2} castShadow />

      <group name="turret_root">
        <RoundedBox name="pedestal" args={[0.9, 0.4, 0.9]} radius={0.04} position={[0, 0.2, 0]}>
          <meshStandardMaterial color="#3c4450" metalness={0.78} roughness={0.38} />
        </RoundedBox>
      </group>

      {/* Automatically excluded by Three2Asset's Drei Studio Filter */}
      <OrbitControls />
      <Environment resolution={64}>
        <Lightformer intensity={2} position={[0, 5, 2]} scale={[6, 6, 1]} />
      </Environment>
      <ContactShadows position={[0, 0, 0]} opacity={0.4} />
      <gridHelper args={[20, 20]} />
    </Canvas>
  );
}
```

> **Offline `<Environment>` tip:** Do **not** use `<Environment preset="studio" />` (or other Drei CDN presets) inside the air-gapped offline sandbox — remote `.hdr` downloads are blocked and will keep React `<Suspense>` suspended (unmounting sibling `<Canvas>` children). Use procedural `<Environment><Lightformer ... /></Environment>` or standard lights instead.

See `product/fixtures/01-kitbash-turret.tsx` for a full articulated R3F `<Canvas>` fixture.

> **Export Tip:** Export your root component as `export default function MyAsset()` (or as the first exported function in the module) so the sandbox mounts it unambiguously.

---

## First-Class `@react-three/drei` Support & Automatic Studio Filtering

**`@react-three/drei@10.7.9`** is pinned and bundled natively inside Three2Asset's offline sandbox (`product/assets/sandbox/vendor.min.js`) alongside **`three-stdlib@2.36.1`**, **`three-custom-shader-material@6.4.0`**, **`simplex-noise@4.0.3`**, **`maath@0.10.8`**, and **`three-mesh-bvh@0.10.0`**.

You can import directly from `@react-three/drei` in your `.tsx` files:

### What Exports as Real Asset Geometry
Geometry, layout, and instancing helpers render straight into your converted mesh:
- `<RoundedBox>`, `<Box>`, `<Sphere>`, `<Cylinder>`, `<Torus>`, `<Cone>`, `<Capsule>`, `<Plane>`, `<Extrude>`, `<Lathe>`, `<Tube>`
- `<Instances>` / `<Instance>`, `<Merged>`
- `<Center>`, `<Bounds>`, `<Float>` *(frozen at `--freeze-time`)*

### What Is Automatically Filtered Out as Studio Chrome
Three2Asset wraps 14 Drei staging, lighting, camera, and UI helpers inside `vendor.min.js` and tags their subtrees `userData.three2assetStudio = "studio"`, so they never pollute your exported `.glb` or `.tsx`:
- `Environment`, `Lightformer`, `ContactShadows`, `AccumulativeShadows`, `Shadow`
- `Sky`, `Stars`, `Sparkles`, `Backdrop`, `Grid`
- `OrbitControls`, `CameraControls`, `GizmoHelper`, `Html`

*(Additional non-asset Three.js/staging object types such as `CSS2DObject`, `CSS3DObject`, `Stage`, `Stats`, `PerformanceMonitor`, and `EffectComposer` are also excluded deterministically by `object.type` in the Studio Filter.)*

### Special Case — `<TransformControls>` Child Preservation
If your scene wraps a prop inside **`<TransformControls>`**, Three2Asset strips the transform gizmo handles and arrows (`three2assetStudio = "studio"`) while **explicitly preserving all child asset meshes** (`three2assetStudio = "asset"`), so your model exports cleanly even if you forget to unwrap `<TransformControls>`!

---

## R3F + WebGPU / TSL Materials

Both **bare R3F components** (`r3f-bare`) and **`<Canvas>` scenes** (`r3f-canvas`) support `three/webgpu` and `three/tsl` `NodeMaterial`s automatically!

When Three2Asset's `oxc` analyzer detects `three/webgpu` or `three/tsl` in your entry file **or any imported local helper module**, the sandbox:
1. Calls `R3F.extend(THREE_WEBGPU)` so `<meshStandardNodeMaterial>` / `<meshPhysicalNodeMaterial>` JSX tags work automatically.
2. Wraps `<Canvas>` with an async `THREE.WebGPURenderer` initializer (unless you already supplied a custom `gl={async (...) => ...}` function).

### Bare R3F + WebGPU/TSL Example (Zero `<Canvas>` Boilerplate)

```tsx
import { useMemo } from "react";
import * as THREE from "three/webgpu";
import { clamp, float, mix, positionWorld, sin, vec3 } from "three/tsl";

export default function TslPillar() {
  const pillarMat = useMemo(() => {
    const mat = new THREE.MeshPhysicalNodeMaterial({
      clearcoat: 0.8,
      clearcoatRoughness: 0.15,
    });
    const band = sin(positionWorld.y.mul(10.0)).mul(0.5).add(0.5);
    mat.colorNode = mix(vec3(0.14, 0.22, 0.36), vec3(0.75, 0.58, 0.22), band);
    mat.roughnessNode = clamp(float(0.22).add(band.mul(0.25)), 0.1, 0.7);
    mat.metalnessNode = float(0.82);
    return mat;
  }, []);

  return (
    <group name="pillar_root">
      <mesh name="tsl_pillar" material={pillarMat} position={[0, 0.6, 0]}>
        <cylinderGeometry args={[0.32, 0.38, 1.2, 32]} />
      </mesh>
    </group>
  );
}
```

If you prefer an explicit `<Canvas>` wrapper (for example, to share the exact same file with a Vite dev server), you can either omit `gl` (Three2Asset's wrapped `<Canvas>` initializes `WebGPURenderer` automatically in TSL mode) or pass your own async `gl` factory:

```tsx
<Canvas
  camera={{ position: [2.4, 1.8, 2.8], fov: 42 }}
  gl={async (props) => {
    const renderer = new THREE.WebGPURenderer({ ...(props as any), antialias: true });
    await renderer.init();
    return renderer;
  }}
>
  <TslPillar />
</Canvas>
```

> **Note:** If you provide a custom `gl={{ ... }}` object or function that returns a `WebGLRenderer`, do not pass `three/webgpu` `NodeMaterial`s into it — let Three2Asset auto-init `WebGPURenderer` or return an initialized `THREE.WebGPURenderer` from `gl`.

---

## Multi-File TSX Projects

Three2Asset supports **native multi-file local import resolution** out of the box across both the CLI and REST API:

### 1. CLI (`three2asset convert`) — Automatic Import Graph Resolution

Just point `three2asset convert` at your entry `.tsx` file. It uses `oxc` to walk only the actual `./` and `../` import graph (up to **64 local files**, supporting `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`, extensionless imports, and `index.*` directory modules) and mounts them automatically on the offline loopback server:

```powershell
# Automatically pulls in ./rw_kit.js and transitively ../corpus/lib/geom_kit.js alongside @react-three/drei!
three2asset convert product\fixtures\real-world\02-apollo-astronaut-suit.tsx --out .\out\apollo-suit --targets canonical-glb,r3f

# Works with ../ parent imports too (automatically pulls ../lib/builders_vehicles.js + ../lib/tsl_textures.js)!
three2asset convert product\fixtures\corpus\vehicles\39-emerald-rally-sedan-r3f-webgpu.tsx --out .\out\rally-sedan --targets canonical-glb,r3f
```

### 2. REST API (`POST /api/jobs`) — `extraFiles` Map

Pass relative POSIX paths in `entryFile` and `extraFiles` (`Record<string, string>`):

```json
{
  "entryFile": "assets/ApolloSuit.tsx",
  "sourceCode": "import { latheGeo } from './rw_kit.js'; ...",
  "extraFiles": {
    "assets/rw_kit.js": "import * as THREE from 'three'; export function latheGeo(...) { ... }"
  }
}
```

### 3. Desktop Studio (`t2a-studio`) or Unpinned Third-Party npm Libraries

Because `t2a-studio`'s inline editor holds a single source buffer (and the offline sandbox blocks unpinned third-party npm packages), you can pre-bundle pure-JS npm dependencies or multi-file projects into a single `.jsx` file with `esbuild` using **`--jsx=preserve`** while keeping Three2Asset's pinned vendor packages external:

> **Important (`--jsx=preserve` + `.jsx`):** Always pass **`--jsx=preserve`** and write a **`.jsx`** output file — do **not** use `--jsx=automatic` into `.mjs`. If `esbuild` compiles away JSX tags (`<Canvas>`, `<group>`, `<mesh>`), Three2Asset's `oxc` analyzer can no longer detect `r3f-bare` vs `r3f-canvas`.

```bash
npx esbuild src/assets/HeroMech.tsx \
  --bundle \
  --format=esm \
  --jsx=preserve \
  --outfile=dist/HeroMech.bundle.jsx \
  --external:react \
  --external:react-dom \
  --external:react-dom/client \
  --external:react/jsx-runtime \
  --external:react/jsx-dev-runtime \
  --external:three \
  --external:three/webgpu \
  --external:three/tsl \
  '--external:three/addons/*' \
  '--external:three/examples/jsm/*' \
  --external:@react-three/fiber \
  --external:@react-three/drei \
  --external:three-stdlib \
  --external:three-custom-shader-material \
  '--external:three-custom-shader-material/*' \
  --external:three-mesh-bvh \
  --external:simplex-noise \
  --external:maath \
  '--external:maath/*'

three2asset convert dist/HeroMech.bundle.jsx --out ./out/hero-mech --targets canonical-glb,r3f
```

---

## Freezing `useFrame` Animations (`--freeze-time` & `--freeze-frame`)

Because game-engine static asset conversion captures a single deterministic pose, any call to `useFrame(...)` emits a `T2A_UNBAKEABLE_TIME_VARYING` warning reminding you that motion is frozen at capture time.

### How to Capture an Exact Hero Frame

Use **`--freeze-time <seconds>`** (and optionally **`--freeze-frame <index>`** and **`--seed <int>`**) from the CLI, or adjust **Freeze Time** in Studio's right pane:

```powershell
# Freeze an animated R3F scene at t = 2.5 seconds
three2asset convert animated-drone.tsx --out .\out\drone --freeze-time 2.5

# Advance both virtual clock and frame counter deterministically
three2asset convert animated-drone.tsx --out .\out\drone --freeze-time 1.25 --freeze-frame 75 --seed 42
```

### Authoring `useFrame` for 100% Determinism

```tsx
import { useRef } from "react";
import { useFrame } from "@react-three/fiber";
import * as THREE from "three";

export default function HoverDrone() {
  const rotorRef = useRef<THREE.Group>(null);

  useFrame((state) => {
    const t = state.clock.elapsedTime;
    if (rotorRef.current) {
      // Deterministic: derived directly from virtual elapsedTime
      rotorRef.current.rotation.y = t * 4.0;
      rotorRef.current.position.y = 0.8 + Math.sin(t * 2.0) * 0.08;
    }
  });

  return (
    <group name="drone_root">
      <group ref={rotorRef} name="rotor_pivot" position={[0, 0.8, 0]}>
        <mesh name="rotor_blade">
          <boxGeometry args={[0.9, 0.02, 0.08]} />
          <meshStandardMaterial color="#1f252d" metalness={0.85} roughness={0.25} />
        </mesh>
      </group>
    </group>
  );
}
```

**Deterministic `useFrame` rules:**
- **Do** drive transforms from `state.clock.elapsedTime` (or deterministic math) rather than `Date.now()` or wall-clock timers.
- **Avoid** calling React `setState` inside `useFrame` — mutate Three.js refs directly (`ref.current.rotation.y = ...`) so React settles cleanly.

---

## Exporting Typed R3F Components (`--targets r3f`)

When you include **`r3f`** (or alias **`tsx`**) in `--targets` — or click **`R3F (.tsx)`** under **Export Targets** in `t2a-studio` — Three2Asset generates a ready-to-drop **`presets/r3f/`** bundle:

```powershell
three2asset convert product\fixtures\real-world\01-medieval-plate-knight.js `
  --out .\out\knight --res 1024 --targets canonical-glb,r3f
```

**Generated files under `presets/r3f/`:**
- **`asset_r3f.glb`** — Meshopt-compressed with **`gltfpack -cc -noq -kn -km -ke`** (no KTX2 `-tc`, so `@react-three/drei`'s `useGLTF` loads it immediately with zero Basis transcoder boilerplate, and `-noq` preserves exact named mesh nodes without synthetic dequantization wrappers).
- **`<AssetName>.tsx`** — Strictly typed **React 19 / R3F v9** component (verified `tsc --strict` clean across 24/24 gold + real-world fixtures):
  - Uses `ThreeElements["group"] & { modelUrl?: string }` props (R3F v9 standard)
  - Types every node (`THREE.Mesh`, `THREE.SkinnedMesh`, `THREE.Object3D`) matching `THREE.PropertyBinding.sanitizeNodeName`
  - Uniquely disambiguates glTF material names and infers exact Three.js material classes (`THREE.MeshStandardMaterial`, `THREE.MeshPhysicalMaterial`, `THREE.MeshBasicMaterial` for unlit) from glTF extensions
  - Preserves `<group name="...">` `SkeletonIR` pivot hierarchies, `<skinnedMesh>` skeleton bindings, `castShadow receiveShadow`, `dispose={null}`, and `useGLTF.preload(DEFAULT_MODEL_URL)`

### Example Generated Component (`Asset01MedievalPlateKnight.tsx`)

Running the command above emits the following exact, strictly typed React 19 / R3F v9 component:

```tsx
import React from "react";
import * as THREE from "three";
import type { ThreeElements } from "@react-three/fiber";
import { useGLTF } from "@react-three/drei";
import type { GLTF } from "three-stdlib";

type Asset01MedievalPlateKnightGLTFResult = GLTF & {
  nodes: {
    T2A_SkeletonRoot: THREE.Object3D;
    arming_doublet_pelvis_mesh: THREE.Mesh;
    armor_brass_rivets_mesh: THREE.Mesh;
    crimson_buckled_straps_mesh: THREE.Mesh;
    knight_armet_helmet_mesh: THREE.Mesh;
    knight_plate_armor_mesh: THREE.Mesh;
    museum_plinth_mesh: THREE.Mesh;
  };
  materials: {
    charcoal_arming_doublet: THREE.MeshStandardMaterial;
    cream_museum_plinth: THREE.MeshStandardMaterial;
    crimson_leather_straps: THREE.MeshPhysicalMaterial;
    etched_gothic_steel: THREE.MeshPhysicalMaterial;
    gilt_rivet_brass: THREE.MeshPhysicalMaterial;
  };
};

export const DEFAULT_MODEL_URL = "./asset_r3f.glb";

export type Asset01MedievalPlateKnightProps = ThreeElements["group"] & { modelUrl?: string };

export function Asset01MedievalPlateKnight({ modelUrl = DEFAULT_MODEL_URL, ...props }: Asset01MedievalPlateKnightProps) {
  const { nodes, materials } = useGLTF(modelUrl) as unknown as Asset01MedievalPlateKnightGLTFResult;
  return (
    <group {...props} dispose={null}>
      <group name="01-medieval-plate-knight">
        <group name="T2A_SkeletonRoot">
          <group name="real_world_medieval_plate_knight">
            <group name="medieval_plate_knight_root">
              <group name="museum_plinth" position={[0, 0.03, 0]}>
                <mesh name="museum_plinth_mesh" geometry={nodes.museum_plinth_mesh.geometry} material={materials.cream_museum_plinth} castShadow receiveShadow />
              </group>
              <group name="knight_plate_armor">
                <mesh name="knight_plate_armor_mesh" geometry={nodes.knight_plate_armor_mesh.geometry} material={materials.etched_gothic_steel} castShadow receiveShadow />
              </group>
              <group name="knight_armet_helmet" position={[0, 1.58, 0.01]} quaternion={[0.029941527, 0.05993703, 0.0017986505, 0.9977514]}>
                <mesh name="knight_armet_helmet_mesh" geometry={nodes.knight_armet_helmet_mesh.geometry} material={materials.etched_gothic_steel} castShadow receiveShadow />
              </group>
              <group name="arming_doublet_pelvis" position={[0, 0.86, -0.01]}>
                <mesh name="arming_doublet_pelvis_mesh" geometry={nodes.arming_doublet_pelvis_mesh.geometry} material={materials.charcoal_arming_doublet} castShadow receiveShadow />
              </group>
              <group name="crimson_buckled_straps">
                <mesh name="crimson_buckled_straps_mesh" geometry={nodes.crimson_buckled_straps_mesh.geometry} material={materials.crimson_leather_straps} castShadow receiveShadow />
              </group>
              <group name="armor_brass_rivets">
                <mesh name="armor_brass_rivets_mesh" geometry={nodes.armor_brass_rivets_mesh.geometry} material={materials.gilt_rivet_brass} castShadow receiveShadow />
              </group>
            </group>
          </group>
        </group>
      </group>
    </group>
  );
}

useGLTF.preload(DEFAULT_MODEL_URL);

export default Asset01MedievalPlateKnight;
```

### Dropping the Exported Component Into Your R3F App

Copy `asset_r3f.glb` into `public/models/knight.glb`, drop `Asset01MedievalPlateKnight.tsx` into `src/components/`, and render it directly:

```tsx
import { Suspense } from "react";
import { Canvas } from "@react-three/fiber";
import * as THREE from "three";
import Asset01MedievalPlateKnight from "./components/Asset01MedievalPlateKnight";

export function App() {
  return (
    <Canvas
      shadows
      gl={{ toneMapping: THREE.NeutralToneMapping, toneMappingExposure: 1.0 }}
      camera={{ position: [2.4, 1.6, 2.8], fov: 42 }}
    >
      <ambientLight intensity={0.45} />
      <directionalLight position={[4, 6, 4]} intensity={2.2} castShadow />
      <Suspense fallback={null}>
        <Asset01MedievalPlateKnight modelUrl="/models/knight.glb" position={[0, 0, 0]} />
      </Suspense>
    </Canvas>
  );
}
```

---

## Alternative Web GLB Loading Recipes

If you prefer raw `useGLTF` scene primitives instead of the generated `.tsx` wrapper:

### Loading `canonical/asset.glb` (Zero Decoders, Pivot Animation)

```tsx
import { useRef } from "react";
import { useFrame } from "@react-three/fiber";
import { useGLTF } from "@react-three/drei";
import * as THREE from "three";

export function BakedTurret() {
  const { scene, nodes } = useGLTF("/assets/asset.glb");
  const yawPivot = useRef<THREE.Object3D | null>(null);

  useFrame((_, delta) => {
    // SkeletonIR pivot nodes from your original code are preserved by name!
    const pivot = yawPivot.current ?? (nodes.yaw_ring_pivot as THREE.Object3D | undefined);
    if (pivot) {
      yawPivot.current = pivot;
      pivot.rotation.y += delta * 0.6;
    }
  });

  return <primitive object={scene} />;
}
```

### Loading Compressed `presets/web/asset_web.glb` (Meshopt + KTX2)

For maximum bandwidth savings (`gltfpack -cc -tc color -tu normal,attrib -tl 2048`), copy `basis_transcoder.js` and `basis_transcoder.wasm` from `node_modules/three/examples/jsm/libs/basis/` into `public/basis/` and pass a loader callback to `useGLTF`:

```tsx
import { useThree } from "@react-three/fiber";
import { useGLTF } from "@react-three/drei";
import { KTX2Loader } from "three/examples/jsm/loaders/KTX2Loader.js";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";

export function OptimizedWebAsset() {
  const { gl } = useThree();
  const { scene } = useGLTF("/assets/asset_web.glb", false, false, (loader) => {
    loader.setMeshoptDecoder(MeshoptDecoder);
    const ktx2 = new KTX2Loader()
      .setTranscoderPath("/basis/")
      .detectSupport(gl);
    loader.setKTX2Loader(ktx2);
  });

  return <primitive object={scene} />;
}
```

> **1:1 Color Parity Tip:** Configure your R3F `<Canvas gl={{ toneMapping: THREE.NeutralToneMapping }}>` (Khronos PBR Neutral) to match the exact tone mapper used by Three2Asset's 14-view visual parity harness.

---

[← 03 — Authoring Three.js & WebGPU/TSL](03-Authoring-Threejs-and-WebGPU-TSL.md) · [Wiki Home](README.md) · **Next:** [05 — Game Engine Import Guides →](05-Game-Engine-Import-Guides.md)
