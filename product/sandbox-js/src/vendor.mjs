import * as THREE from "three";
import * as THREE_WEBGPU from "three/webgpu";
import * as THREE_TSL from "three/tsl";
import { InstancingGeometryLoader, InstancingObjectLoader } from "./instanced_loaders.mjs";
import * as ReactNS from "react";
import * as ReactDomNS from "react-dom";
import * as ReactDomClientNS from "react-dom/client";
import * as ReactJsxNS from "react/jsx-runtime";
import * as ReactJsxDevNS from "react/jsx-dev-runtime";
import * as R3F from "@react-three/fiber";
import * as DREI from "@react-three/drei";
import * as THREE_STDLIB from "three-stdlib";
import * as CSM from "three-custom-shader-material";
import * as CSM_VANILLA from "three-custom-shader-material/vanilla";
import * as MESH_BVH from "three-mesh-bvh";
import * as SIMPLEX_NOISE from "simplex-noise";
import * as MAATH from "maath";
import * as MAATH_BUFFER from "maath/buffer";
import * as MAATH_EASING from "maath/easing";
import * as MAATH_GEOMETRY from "maath/geometry";
import * as MAATH_MATRIX from "maath/matrix";
import * as MAATH_MISC from "maath/misc";
import * as MAATH_RANDOM from "maath/random";
import * as MAATH_THREE from "maath/three";
import * as MAATH_TRIANGLE from "maath/triangle";
import * as MAATH_VEC2 from "maath/vector2";
import * as MAATH_VEC3 from "maath/vector3";
import * as GLTFLoaderMod from "three/examples/jsm/loaders/GLTFLoader.js";
import * as DRACOLoaderMod from "three/examples/jsm/loaders/DRACOLoader.js";
import * as KTX2LoaderMod from "three/examples/jsm/loaders/KTX2Loader.js";
import * as RGBELoaderMod from "three/examples/jsm/loaders/RGBELoader.js";
import * as EXRLoaderMod from "three/examples/jsm/loaders/EXRLoader.js";
import * as OBJLoaderMod from "three/examples/jsm/loaders/OBJLoader.js";
import * as FBXLoaderMod from "three/examples/jsm/loaders/FBXLoader.js";
import * as STLLoaderMod from "three/examples/jsm/loaders/STLLoader.js";
import * as SVGLoaderMod from "three/examples/jsm/loaders/SVGLoader.js";
import * as FontLoaderMod from "three/examples/jsm/loaders/FontLoader.js";
import * as RoomEnvMod from "three/examples/jsm/environments/RoomEnvironment.js";
import * as BufferGeomUtilsMod from "three/examples/jsm/utils/BufferGeometryUtils.js";
import * as SkeletonUtilsMod from "three/examples/jsm/utils/SkeletonUtils.js";
import * as RoundedBoxMod from "three/examples/jsm/geometries/RoundedBoxGeometry.js";
import * as ParametricGeomMod from "three/examples/jsm/geometries/ParametricGeometry.js";
import * as TextGeomMod from "three/examples/jsm/geometries/TextGeometry.js";
import * as ConvexGeomMod from "three/examples/jsm/geometries/ConvexGeometry.js";
import * as DecalGeomMod from "three/examples/jsm/geometries/DecalGeometry.js";
import * as TeapotGeomMod from "three/examples/jsm/geometries/TeapotGeometry.js";
import * as OrbitControlsMod from "three/examples/jsm/controls/OrbitControls.js";
import * as CurveExtrasMod from "three/examples/jsm/curves/CurveExtras.js";
import * as SimplifyMod from "three/examples/jsm/modifiers/SimplifyModifier.js";
import * as MeshoptDecoderMod from "three/examples/jsm/libs/meshopt_decoder.module.js";

function normalizeCjs(defVal, ns) {
  const out = Object.assign({}, ns || {}, defVal && typeof defVal === "object" ? defVal : {});
  out.default = defVal !== undefined ? defVal : out;
  return out;
}

const React = normalizeCjs(ReactNS.default, ReactNS);
const ReactDOM = normalizeCjs(ReactDomNS.default, ReactDomNS);
const ReactDOMClient = normalizeCjs(ReactDomClientNS.default, ReactDomClientNS);
const ReactJsx = normalizeCjs(ReactJsxNS.default, ReactJsxNS);
const ReactJsxDev = normalizeCjs(ReactJsxDevNS.default, ReactJsxDevNS);
if (typeof ReactJsxDev.jsxDEV !== "function") {
  ReactJsxDev.jsxDEV = (type, props, key, isStaticChildren) =>
    (isStaticChildren ? ReactJsx.jsxs : ReactJsx.jsx)(type, props, key);
  ReactJsxDev.default = { ...ReactJsxDev.default, jsxDEV: ReactJsxDev.jsxDEV };
}

class WrappedLoadingManager extends THREE.LoadingManager {
  constructor(onLoad, onProgress, onError) {
    super(onLoad, onProgress, onError);
    if (globalThis.__T2A_HARNESS__) {
      globalThis.__T2A_HARNESS__.attachLoadingManager(this);
    }
  }
}

class WrappedWebGLRenderer extends THREE.WebGLRenderer {
  constructor(params) {
    super(Object.assign({ preserveDrawingBuffer: true }, params || {}));
    if (globalThis.__T2A_HARNESS__) {
      globalThis.__T2A_HARNESS__.attachWebGLRenderer(this);
    }
  }
}

class WrappedWebGpuLoadingManager extends THREE_WEBGPU.LoadingManager {
  constructor(onLoad, onProgress, onError) {
    super(onLoad, onProgress, onError);
    if (globalThis.__T2A_HARNESS__) {
      globalThis.__T2A_HARNESS__.attachLoadingManager(this);
    }
  }
}

function SuspenseTracker() {
  React.useEffect(() => {
    const h = globalThis.__T2A_HARNESS__;
    if (h) h.suspensePendingCount += 1;
    return () => {
      if (h) h.suspensePendingCount = Math.max(0, h.suspensePendingCount - 1);
    };
  }, []);
  return null;
}

let webgpuCatalogExtended = false;

function ensureWebGpuCatalogExtended() {
  if (webgpuCatalogExtended || typeof R3F.extend !== "function") return;
  webgpuCatalogExtended = true;
  R3F.extend(THREE_WEBGPU);
}

function WrappedCanvas(props) {
  const { onCreated, gl, children, ...rest } = props || {};
  const harness = globalThis.__T2A_HARNESS__;
  const wantsWebGpu =
    harness &&
    (harness.config?.preferredBackend === "webgpu-tsl" || harness.config?.usesWebgpuTsl === true);
  if (wantsWebGpu) ensureWebGpuCatalogExtended();
  let effectiveGl;
  if (typeof gl === "function" || typeof gl?.render === "function") {
    effectiveGl = gl;
  } else if (wantsWebGpu && typeof THREE_WEBGPU.WebGPURenderer === "function") {
    const extraGl = gl && typeof gl === "object" ? gl : {};
    effectiveGl = async (canvasOrProps) => {
      const canvas = canvasOrProps?.canvas ?? canvasOrProps;
      const renderer = new THREE_WEBGPU.WebGPURenderer(
        Object.assign({ canvas, antialias: false, alpha: true }, extraGl),
      );
      await renderer.init();
      return renderer;
    };
  } else {
    effectiveGl = Object.assign({ antialias: true, preserveDrawingBuffer: true }, gl || {});
  }
  const handleCreated = (state) => {
    if (globalThis.__T2A_HARNESS__) {
      globalThis.__T2A_HARNESS__.registerR3fState(state);
    }
    if (typeof onCreated === "function") onCreated(state);
  };
  const wrappedChildren = React.createElement(
    React.Suspense,
    { fallback: React.createElement(SuspenseTracker, null) },
    children,
  );
  return React.createElement(
    R3F.Canvas,
    Object.assign({}, rest, { frameloop: "never", gl: effectiveGl, onCreated: handleCreated }),
    wrappedChildren,
  );
}

function tagStudioSubtree(root) {
  if (!root) return;
  const walk = (obj) => {
    if (!obj) return;
    if (!obj.userData) obj.userData = {};
    if (obj.userData.three2assetStudio === "asset" || obj.userData.three2assetRole === "asset") return;
    obj.userData.three2assetStudio = "studio";
    const ch = obj.children || [];
    for (let i = 0; i < ch.length; i += 1) walk(ch[i]);
  };
  walk(root);
}

function wrapDreiStudioComponent(name, Comp, preserveChildren = false) {
  if (!Comp) return Comp;
  const Wrapped = React.forwardRef((props, ref) => {
    const groupRef = React.useRef(null);
    React.useLayoutEffect(() => {
      tagStudioSubtree(groupRef.current);
    });
    React.useEffect(() => {
      tagStudioSubtree(groupRef.current);
    });
    if (preserveChildren && props && props.children !== undefined && props.children !== null) {
      const { children, ...rest } = props;
      // WHY(invariant): Keep user asset children inside TransformControls marked via `three2assetStudio` while excluding gizmos.
      const assetWrap = React.createElement(
        "group",
        { name: "t2a_asset_children_" + name, userData: { three2assetStudio: "asset" } },
        children,
      );
      return React.createElement(
        "group",
        { ref: groupRef, name: "drei_studio_" + name, userData: { three2assetStudio: "studio" } },
        React.createElement(Comp, Object.assign({}, rest, ref ? { ref } : null), assetWrap),
      );
    }
    return React.createElement(
      "group",
      { ref: groupRef, name: "drei_studio_" + name, userData: { three2assetStudio: "studio" } },
      React.createElement(Comp, Object.assign({}, props, ref ? { ref } : null)),
    );
  });
  Wrapped.displayName = "T2aStudio_" + name;
  return Wrapped;
}

const DREI_STUDIO_HELPERS = [
  "Environment",
  "ContactShadows",
  "AccumulativeShadows",
  "Lightformer",
  "Sky",
  "Stars",
  "Sparkles",
  "Backdrop",
  "Grid",
  "OrbitControls",
  "CameraControls",
  "GizmoHelper",
  "Html",
  "Shadow",
];

const DREI_CHILD_PRESERVING_HELPERS = ["TransformControls"];

const WrappedDrei = Object.assign({}, DREI);
for (const [helpers, preserveChildren] of [[DREI_STUDIO_HELPERS, false], [DREI_CHILD_PRESERVING_HELPERS, true]]) {
  for (const name of helpers) {
    if (DREI[name]) WrappedDrei[name] = wrapDreiStudioComponent(name, DREI[name], preserveChildren);
  }
}

const WrappedThree = Object.assign({}, THREE, {
  BufferGeometryLoader: InstancingGeometryLoader,
  ObjectLoader: InstancingObjectLoader,
  LoadingManager: WrappedLoadingManager,
  WebGLRenderer: WrappedWebGLRenderer,
});

const WrappedThreeWebGpu = Object.assign({}, THREE_WEBGPU, {
  BufferGeometryLoader: InstancingGeometryLoader,
  ObjectLoader: InstancingObjectLoader,
  LoadingManager: WrappedWebGpuLoadingManager,
});

const WrappedR3f = Object.assign({}, R3F, {
  Canvas: WrappedCanvas,
});

const ADDON_MODULES = [
  ["loaders/GLTFLoader.js", GLTFLoaderMod],
  ["loaders/DRACOLoader.js", DRACOLoaderMod],
  ["loaders/KTX2Loader.js", KTX2LoaderMod],
  ["loaders/RGBELoader.js", RGBELoaderMod],
  ["loaders/EXRLoader.js", EXRLoaderMod],
  ["loaders/OBJLoader.js", OBJLoaderMod],
  ["loaders/FBXLoader.js", FBXLoaderMod],
  ["loaders/STLLoader.js", STLLoaderMod],
  ["loaders/SVGLoader.js", SVGLoaderMod],
  ["loaders/FontLoader.js", FontLoaderMod],
  ["environments/RoomEnvironment.js", RoomEnvMod],
  ["utils/BufferGeometryUtils.js", BufferGeomUtilsMod],
  ["utils/SkeletonUtils.js", SkeletonUtilsMod],
  ["geometries/RoundedBoxGeometry.js", RoundedBoxMod],
  ["geometries/ParametricGeometry.js", ParametricGeomMod],
  ["geometries/TextGeometry.js", TextGeomMod],
  ["geometries/ConvexGeometry.js", ConvexGeomMod],
  ["geometries/DecalGeometry.js", DecalGeomMod],
  ["geometries/TeapotGeometry.js", TeapotGeomMod],
  ["controls/OrbitControls.js", OrbitControlsMod],
  ["curves/CurveExtras.js", Object.assign({ Curves: CurveExtrasMod }, CurveExtrasMod)],
  ["modifiers/SimplifyModifier.js", SimplifyMod],
  ["libs/meshopt_decoder.module.js", MeshoptDecoderMod],
];

const VENDOR = {
  three: WrappedThree,
  "three/raw": THREE,
  "three/webgpu": WrappedThreeWebGpu,
  "three/webgpu/raw": THREE_WEBGPU,
  "three/tsl": THREE_TSL,
  react: React,
  "react-dom": ReactDOM,
  "react-dom/client": ReactDOMClient,
  "react/jsx-runtime": ReactJsx,
  "react/jsx-dev-runtime": ReactJsxDev,
  "@react-three/fiber": WrappedR3f,
  "@react-three/fiber/raw": R3F,
  "@react-three/drei": WrappedDrei,
  "three-stdlib": THREE_STDLIB,
  "three-custom-shader-material": normalizeCjs(CSM.default, CSM),
  "three-custom-shader-material/vanilla": normalizeCjs(CSM_VANILLA.default, CSM_VANILLA),
  "three-mesh-bvh": MESH_BVH,
  "simplex-noise": SIMPLEX_NOISE,
  maath: MAATH,
  "maath/buffer": MAATH_BUFFER,
  "maath/easing": MAATH_EASING,
  "maath/geometry": MAATH_GEOMETRY,
  "maath/matrix": MAATH_MATRIX,
  "maath/misc": MAATH_MISC,
  "maath/random": MAATH_RANDOM,
  "maath/three": MAATH_THREE,
  "maath/triangle": MAATH_TRIANGLE,
  "maath/vector2": MAATH_VEC2,
  "maath/vector3": MAATH_VEC3,
};

for (const [subpath, mod] of ADDON_MODULES) {
  VENDOR["three/examples/jsm/" + subpath] = mod;
  VENDOR["three/addons/" + subpath] = mod;
}

const VALID_IDENT = /^[A-Za-z_$][A-Za-z0-9_$]*$/;
const RESERVED = new Set([
  "default", "__esModule", "class", "const", "delete", "export", "extends", "function",
  "import", "in", "instanceof", "new", "return", "super", "this", "typeof", "var",
  "void", "let", "yield", "await", "enum", "implements", "interface", "package",
  "private", "protected", "public", "static", "break", "case", "catch", "continue",
  "debugger", "do", "else", "finally", "for", "if", "switch", "throw", "try", "while",
  "with", "true", "false", "null",
]);

let cachedBlobMap = null;

export function getVendorBlobMap() {
  if (cachedBlobMap) return cachedBlobMap;
  const map = {};
  for (const [spec, mod] of Object.entries(VENDOR)) {
    if (spec.endsWith("/raw")) continue;
    const keys = Object.keys(mod).filter((k) => VALID_IDENT.test(k) && !RESERVED.has(k));
    const lines = [
      "const _m = globalThis.__T2A_VENDOR__[" + JSON.stringify(spec) + "];",
      'export default ("default" in _m ? _m.default : _m);',
    ];
    if (keys.length > 0) lines.push("export const { " + keys.join(", ") + " } = _m;");
    const blob = new Blob([lines.join("\n")], { type: "application/javascript" });
    map[spec] = URL.createObjectURL(blob);
  }
  cachedBlobMap = map;
  return map;
}

globalThis.__T2A_VENDOR__ = VENDOR;
globalThis.__T2A_VENDOR_GET_BLOB_MAP__ = getVendorBlobMap;

export { VENDOR };
export default VENDOR;
