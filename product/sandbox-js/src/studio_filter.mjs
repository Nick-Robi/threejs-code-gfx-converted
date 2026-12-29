const LIGHT_TYPES = new Set([
  "Light", "AmbientLight", "DirectionalLight", "PointLight",
  "SpotLight", "HemisphereLight", "RectAreaLight", "LightProbe",
]);
const CAMERA_TYPES = new Set([
  "Camera", "PerspectiveCamera", "OrthographicCamera",
  "CubeCamera", "ArrayCamera", "StereoCamera",
]);
const HELPER_TYPES = new Set([
  "GridHelper", "AxesHelper", "PolarGridHelper", "BoxHelper", "Box3Helper",
  "PlaneHelper", "ArrowHelper", "CameraHelper", "DirectionalLightHelper",
  "HemisphereLightHelper", "PointLightHelper", "SpotLightHelper", "SkeletonHelper",
  "LightProbeHelper", "VertexNormalsHelper", "VertexTangentsHelper", "RectAreaLightHelper",
]);
const STUDIO_ENV_TYPES = new Set([
  "Html", "CSS2DObject", "CSS3DObject", "OrbitControls", "TransformControls",
  "GizmoHelper", "Environment", "ContactShadows", "Lightformer", "Sky", "Stars",
  "Sparkles", "Backdrop", "Stage", "Stats", "PerformanceMonitor", "EffectComposer",
]);
const FLOOR_GEOMS = new Set([
  "PlaneGeometry", "PlaneBufferGeometry", "CircleGeometry",
  "CircleBufferGeometry", "RingGeometry", "RingBufferGeometry",
]);
const FLOOR_RE = /(?:^|[\s_-])(?:studio|floor|ground|backdrop|cyclorama|shadow[_\s-]?catcher|stage[_\s-]?plane)(?:$|[\s_-])/i;
const SKY_RE = /(?:^|[\s_-])(?:sky|skybox|skydome|env[_\s-]?sphere|backdrop[_\s-]?dome)(?:$|[\s_-])/i;

function dims(b) {
  return [
    Math.max(0, b.max[0] - b.min[0]),
    Math.max(0, b.max[1] - b.min[1]),
    Math.max(0, b.max[2] - b.min[2]),
  ];
}

function horizExtent(b) {
  const [x, , z] = dims(b);
  return Math.max(x, z);
}

function maxExtent(b) {
  const [x, y, z] = dims(b);
  return Math.max(x, y, z);
}

function unionBounds(list) {
  if (list.length === 0) return null;
  let minX = Infinity, minY = Infinity, minZ = Infinity;
  let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
  for (const b of list) {
    if (b.min[0] < minX) minX = b.min[0];
    if (b.min[1] < minY) minY = b.min[1];
    if (b.min[2] < minZ) minZ = b.min[2];
    if (b.max[0] > maxX) maxX = b.max[0];
    if (b.max[1] > maxY) maxY = b.max[1];
    if (b.max[2] > maxZ) maxZ = b.max[2];
  }
  return { min: [minX, minY, minZ], max: [maxX, maxY, maxZ] };
}

function deterministicExcludeReason(node, includeInvisible) {
  if (node.isLight || LIGHT_TYPES.has(node.objectType)) return "light:" + node.objectType;
  if (node.isCamera || CAMERA_TYPES.has(node.objectType)) return "camera:" + node.objectType;
  if (node.isHelper || HELPER_TYPES.has(node.objectType)) return "helper:" + node.objectType;
  if (STUDIO_ENV_TYPES.has(node.objectType)) return "studio-ui-or-env:" + node.objectType;
  if (!includeInvisible && !node.visible) return "invisible-node";
  return null;
}

function isFlatFloorLike(node) {
  if (!node.worldBounds) return false;
  const [x, y, z] = dims(node.worldBounds);
  const horiz = Math.max(x, z);
  if (horiz <= 1e-4) return false;
  if (node.geometryType && FLOOR_GEOMS.has(node.geometryType)) {
    return y <= Math.max(0.05, horiz * 0.02);
  }
  return y <= Math.max(0.04, horiz * 0.015) && FLOOR_RE.test(node.name);
}

function isBacksideSky(node) {
  if (node.materialSide !== "BackSide") return false;
  if (SKY_RE.test(node.name)) return true;
  return node.worldBounds ? maxExtent(node.worldBounds) >= 20 : false;
}

function contributesCoreBounds(node) {
  return !(
    node.isMesh === false ||
    !node.worldBounds ||
    node.materialType === "ShadowMaterial" ||
    isBacksideSky(node) ||
    (isFlatFloorLike(node) && (horizExtent(node.worldBounds) >= 12 || FLOOR_RE.test(node.name)))
  );
}

function heuristicReason(node, coreBounds) {
  if (node.materialType === "ShadowMaterial") return "shadow-catcher-material";
  if (node.materialSide === "BackSide" && node.worldBounds) {
    const ext = maxExtent(node.worldBounds);
    const core = coreBounds ? maxExtent(coreBounds) : 0;
    if (SKY_RE.test(node.name) || ext >= 25 || (core > 0 && ext >= core * 3)) {
      return "backside-skybox";
    }
  }
  if (isFlatFloorLike(node) && node.worldBounds) {
    const ext = horizExtent(node.worldBounds);
    const maxY = node.worldBounds.max[1];
    if (coreBounds) {
      const coreH = Math.max(0.1, coreBounds.max[1] - coreBounds.min[1]);
      const coreHoriz = Math.max(0.1, horizExtent(coreBounds));
      if (
        Math.abs(maxY - coreBounds.min[1]) <= Math.max(0.15, coreH * 0.08) &&
        (ext >= coreHoriz * 3.5 || (FLOOR_RE.test(node.name) && ext >= coreHoriz * 2))
      ) {
        return "oversized-studio-floor";
      }
    } else if (FLOOR_RE.test(node.name) && ext >= 10) {
      return "oversized-studio-floor";
    }
  }
  return null;
}

function resolveInheritedStudioTag(node, byId) {
  if (node.userDataStudioTag === "asset" || node.userDataStudioTag === "studio") {
    return node.userDataStudioTag;
  }
  let curId = node.parentId;
  let guard = 0;
  while (curId && guard < 128) {
    const parent = byId.get(curId);
    if (!parent) break;
    if (parent.userDataStudioTag === "studio") return "studio";
    if (parent.userDataStudioTag === "asset") return null;
    curId = parent.parentId;
    guard += 1;
  }
  return null;
}

export function classifyStudioNodes(nodes, overrides) {
  const forceInclude = new Set(overrides?.forceIncludeNodeIds ?? []);
  const forceExclude = new Set(overrides?.forceExcludeNodeIds ?? []);
  const includeInvisible = overrides?.includeInvisibleNodes === true;
  const byId = new Map();
  for (const n of nodes) byId.set(n.id, n);

  const coreBoundsList = [];
  for (const n of nodes) {
    const inheritedTag = resolveInheritedStudioTag(n, byId);
    const included = forceInclude.has(n.id) || inheritedTag === "asset";
    if (!included && (forceExclude.has(n.id) || inheritedTag === "studio")) continue;
    if (n.worldBounds && (included || (deterministicExcludeReason(n, includeInvisible) === null && contributesCoreBounds(n)))) {
      coreBoundsList.push(n.worldBounds);
    }
  }
  const coreBounds = unionBounds(coreBoundsList);
  const decisions = [];
  const assetNodeIds = [];
  const excludedNodeIds = [];

  for (const n of nodes) {
    const inheritedTag = resolveInheritedStudioTag(n, byId);
    let decision;
    if (forceInclude.has(n.id) || inheritedTag === "asset") {
      decision = {
        nodeId: n.id, name: n.name, objectType: n.objectType,
        classification: "asset",
        reason: forceInclude.has(n.id) ? "override-force-include" : "userdata-asset-tag",
        ruleKind: "override",
      };
    } else if (forceExclude.has(n.id) || inheritedTag === "studio") {
      decision = {
        nodeId: n.id, name: n.name, objectType: n.objectType,
        classification: "studio-excluded",
        reason: forceExclude.has(n.id) ? "override-force-exclude" : "userdata-studio-tag",
        ruleKind: "override",
      };
    } else {
      const det = deterministicExcludeReason(n, includeInvisible);
      if (det !== null) {
        decision = {
          nodeId: n.id, name: n.name, objectType: n.objectType,
          classification: "studio-excluded", reason: det, ruleKind: "deterministic",
        };
      } else {
        const heur = heuristicReason(n, coreBounds);
        decision = heur !== null
          ? {
              nodeId: n.id, name: n.name, objectType: n.objectType,
              classification: "studio-excluded", reason: heur, ruleKind: "heuristic",
            }
          : {
              nodeId: n.id, name: n.name, objectType: n.objectType,
              classification: "asset", reason: "asset-geometry-or-hierarchy", ruleKind: "deterministic",
            };
      }
    }
    decisions.push(decision);
    if (decision.classification === "asset") assetNodeIds.push(n.id);
    else excludedNodeIds.push(n.id);
  }
  return {
    summary: {
      totalNodes: nodes.length,
      assetNodeCount: assetNodeIds.length,
      excludedNodeCount: excludedNodeIds.length,
      decisions,
    },
    assetNodeIds,
    excludedNodeIds,
  };
}
