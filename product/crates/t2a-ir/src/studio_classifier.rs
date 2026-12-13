use std::collections::{BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use t2a_types::{
    Box3Bounds, MaterialSide, SceneNodeSnapshot, StudioFilterOverrides, StudioFilterSummary,
    StudioNodeClass, StudioNodeClassification, StudioRuleKind,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StudioClassificationResult {
    pub summary: StudioFilterSummary,
    pub asset_node_ids: Vec<String>,
    pub excluded_node_ids: Vec<String>,
}

const LIGHT_TYPES: &[&str] = &[
    "Light", "AmbientLight", "DirectionalLight", "PointLight", "SpotLight", "HemisphereLight",
    "RectAreaLight", "LightProbe",
];

const CAMERA_TYPES: &[&str] = &[
    "Camera", "PerspectiveCamera", "OrthographicCamera", "CubeCamera", "ArrayCamera",
    "StereoCamera",
];

const HELPER_TYPES: &[&str] = &[
    "GridHelper", "AxesHelper", "PolarGridHelper", "BoxHelper", "Box3Helper", "PlaneHelper",
    "ArrowHelper", "CameraHelper", "DirectionalLightHelper", "HemisphereLightHelper",
    "PointLightHelper", "SpotLightHelper", "SkeletonHelper", "LightProbeHelper",
    "VertexNormalsHelper", "VertexTangentsHelper", "RectAreaLightHelper",
];

const UI_ENV_TYPES: &[&str] = &[
    "Html", "CSS2DObject", "CSS3DObject", "OrbitControls", "TransformControls", "GizmoHelper",
    "Environment", "ContactShadows", "Lightformer", "Sky", "Stars", "Sparkles", "Backdrop",
    "Stage", "Stats", "PerformanceMonitor", "EffectComposer",
];

const PLANAR_GEO_TYPES: &[&str] = &[
    "PlaneGeometry", "PlaneBufferGeometry", "CircleGeometry", "CircleBufferGeometry",
    "RingGeometry", "RingBufferGeometry",
];

fn matches_name_tokens(name: &str, tokens: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    let parts: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    for tok in tokens {
        if tok.contains('_') {
            if parts.join("_").contains(tok) {
                return true;
            }
        } else if parts.contains(tok) {
            return true;
        }
    }
    false
}

fn is_studio_floor_name(name: &str) -> bool {
    matches_name_tokens(
        name,
        &[
            "studio", "floor", "ground", "backdrop", "cyclorama", "shadow_catcher",
            "shadowcatcher", "stage_plane", "stageplane",
        ],
    )
}

fn is_studio_skybox_name(name: &str) -> bool {
    matches_name_tokens(
        name,
        &[
            "sky", "skybox", "skydome", "env_sphere", "envsphere", "backdrop_dome",
            "backdropdome",
        ],
    )
}

fn horizontal_span(b: &Box3Bounds) -> f32 {
    let s = b.size();
    s[0].max(s[2])
}

fn max_extent(b: &Box3Bounds) -> f32 {
    let s = b.size();
    s[0].max(s[1]).max(s[2])
}

fn union_bounds(list: &[Box3Bounds]) -> Option<Box3Bounds> {
    if list.is_empty() {
        return None;
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for b in list {
        for axis in 0..3 {
            min[axis] = min[axis].min(b.min[axis]);
            max[axis] = max[axis].max(b.max[axis]);
        }
    }
    Some(Box3Bounds { min, max })
}

fn deterministic_exclusion_reason(
    node: &SceneNodeSnapshot,
    include_invisible: bool,
) -> Option<String> {
    if node.is_light || LIGHT_TYPES.contains(&node.object_type.as_str()) {
        return Some(format!("light:{}", node.object_type));
    }
    if node.is_camera || CAMERA_TYPES.contains(&node.object_type.as_str()) {
        return Some(format!("camera:{}", node.object_type));
    }
    if node.is_helper || HELPER_TYPES.contains(&node.object_type.as_str()) {
        return Some(format!("helper:{}", node.object_type));
    }
    if UI_ENV_TYPES.contains(&node.object_type.as_str()) {
        return Some(format!("studio-ui-or-env:{}", node.object_type));
    }
    if !include_invisible && !node.visible {
        return Some("invisible-node".to_string());
    }
    None
}

fn is_flat_floor_candidate(node: &SceneNodeSnapshot) -> bool {
    let Some(bounds) = &node.world_bounds else {
        return false;
    };
    let s = bounds.size();
    let horiz = s[0].max(s[2]);
    if horiz <= 1e-4 {
        return false;
    }
    if let Some(gt) = &node.geometry_type {
        if PLANAR_GEO_TYPES.contains(&gt.as_str()) {
            return s[1] <= 0.05_f32.max(horiz * 0.02);
        }
    }
    s[1] <= 0.04_f32.max(horiz * 0.015) && is_studio_floor_name(&node.name)
}

fn is_backside_skybox_candidate(node: &SceneNodeSnapshot) -> bool {
    if node.material_side != Some(MaterialSide::BackSide) {
        return false;
    }
    if is_studio_skybox_name(&node.name) {
        return true;
    }
    node.world_bounds.as_ref().is_some_and(|b| max_extent(b) >= 20.0)
}

fn is_likely_core_asset_mesh(node: &SceneNodeSnapshot) -> bool {
    if !node.is_mesh {
        return false;
    }
    let Some(bounds) = &node.world_bounds else {
        return false;
    };
    if node.material_type.as_deref() == Some("ShadowMaterial")
        || is_backside_skybox_candidate(node)
    {
        return false;
    }
    if is_flat_floor_candidate(node)
        && (horizontal_span(bounds) >= 12.0 || is_studio_floor_name(&node.name))
    {
        return false;
    }
    true
}

fn heuristic_exclusion_reason(
    node: &SceneNodeSnapshot,
    core_bounds: Option<&Box3Bounds>,
) -> Option<&'static str> {
    if node.material_type.as_deref() == Some("ShadowMaterial") {
        return Some("shadow-catcher-material");
    }
    if node.material_side == Some(MaterialSide::BackSide) {
        if let Some(bounds) = &node.world_bounds {
            let extent = max_extent(bounds);
            let core_extent = core_bounds.map_or(0.0, max_extent);
            if is_studio_skybox_name(&node.name)
                || extent >= 25.0
                || (core_extent > 0.0 && extent >= core_extent * 3.0)
            {
                return Some("backside-skybox");
            }
        }
    }
    if is_flat_floor_candidate(node) {
        if let Some(bounds) = &node.world_bounds {
            let floor_span = horizontal_span(bounds);
            let floor_top_y = bounds.max[1];
            if let Some(core) = core_bounds {
                let core_height = (core.max[1] - core.min[1]).max(0.1);
                let core_span = horizontal_span(core).max(0.1);
                let near_min_y =
                    (floor_top_y - core.min[1]).abs() <= 0.15_f32.max(core_height * 0.08);
                if near_min_y
                    && (floor_span >= core_span * 3.5
                        || (is_studio_floor_name(&node.name) && floor_span >= core_span * 2.0))
                {
                    return Some("oversized-studio-floor");
                }
            } else if is_studio_floor_name(&node.name) && floor_span >= 10.0 {
                return Some("oversized-studio-floor");
            }
        }
    }
    None
}

fn resolve_inherited_studio_tag<'a>(
    node_id: &'a str,
    by_id: &HashMap<&'a str, &'a SceneNodeSnapshot>,
) -> Option<&'a str> {
    let mut cur = Some(node_id);
    let mut depth = 0usize;
    while let Some(id) = cur {
        depth += 1;
        if depth > by_id.len() + 1 {
            break;
        }
        let node = by_id.get(id)?;
        if let Some(tag) = node.user_data_studio_tag.as_deref() {
            if tag == "asset" || tag == "studio" {
                return Some(tag);
            }
        }
        cur = node.parent_id.as_deref();
    }
    None
}

pub fn classify_scene_nodes(
    nodes: &[SceneNodeSnapshot],
    overrides: Option<&StudioFilterOverrides>,
) -> StudioClassificationResult {
    let force_include: BTreeSet<&str> = overrides
        .map(|o| o.force_include_node_ids.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let force_exclude: BTreeSet<&str> = overrides
        .map(|o| o.force_exclude_node_ids.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let include_invisible = overrides.and_then(|o| o.include_invisible_nodes).unwrap_or(false);
    let by_id: HashMap<&str, &SceneNodeSnapshot> =
        nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let mut core_boxes = Vec::new();
    for node in nodes {
        let inherited_tag = resolve_inherited_studio_tag(&node.id, &by_id);
        let forced_in = force_include.contains(node.id.as_str()) || inherited_tag == Some("asset");
        let forced_out =
            force_exclude.contains(node.id.as_str()) || inherited_tag == Some("studio");
        if forced_out && !forced_in {
            continue;
        }
        if !forced_in && deterministic_exclusion_reason(node, include_invisible).is_some() {
            continue;
        }
        if forced_in || is_likely_core_asset_mesh(node) {
            if let Some(b) = node.world_bounds {
                core_boxes.push(b);
            }
        }
    }
    let core_bounds = union_bounds(&core_boxes);

    let mut decisions = Vec::with_capacity(nodes.len());
    let mut asset_node_ids = Vec::new();
    let mut excluded_node_ids = Vec::new();

    for node in nodes {
        let inherited_tag = resolve_inherited_studio_tag(&node.id, &by_id);
        let (classification, reason, rule_kind) = if force_include.contains(node.id.as_str())
            || inherited_tag == Some("asset")
        {
            let r = if force_include.contains(node.id.as_str()) {
                "override-force-include"
            } else {
                "userdata-asset-tag"
            };
            (StudioNodeClass::Asset, r.to_string(), StudioRuleKind::Override)
        } else if force_exclude.contains(node.id.as_str()) || inherited_tag == Some("studio") {
            let r = if force_exclude.contains(node.id.as_str()) {
                "override-force-exclude"
            } else {
                "userdata-studio-tag"
            };
            (StudioNodeClass::StudioExcluded, r.to_string(), StudioRuleKind::Override)
        } else if let Some(det) = deterministic_exclusion_reason(node, include_invisible) {
            (StudioNodeClass::StudioExcluded, det, StudioRuleKind::Deterministic)
        } else if let Some(heur) = heuristic_exclusion_reason(node, core_bounds.as_ref()) {
            (StudioNodeClass::StudioExcluded, heur.to_string(), StudioRuleKind::Heuristic)
        } else {
            (
                StudioNodeClass::Asset,
                "asset-geometry-or-hierarchy".to_string(),
                StudioRuleKind::Deterministic,
            )
        };

        if classification == StudioNodeClass::Asset {
            asset_node_ids.push(node.id.clone());
        } else {
            excluded_node_ids.push(node.id.clone());
        }
        decisions.push(StudioNodeClassification {
            node_id: node.id.clone(),
            name: node.name.clone(),
            object_type: node.object_type.clone(),
            classification,
            reason,
            rule_kind,
        });
    }

    StudioClassificationResult {
        summary: StudioFilterSummary {
            total_nodes: nodes.len() as u32,
            asset_node_count: asset_node_ids.len() as u32,
            excluded_node_count: excluded_node_ids.len() as u32,
            decisions,
        },
        asset_node_ids,
        excluded_node_ids,
    }
}
