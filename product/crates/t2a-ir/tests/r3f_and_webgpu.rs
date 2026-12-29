use t2a_ir::{
    analyze_code_capabilities, build_recommended_options, classify_scene_nodes,
    engine_target_profile, is_pinned_vendor_specifier, transpile_to_browser_esm, TranspileOptions,
};
use t2a_types::{
    Box3Bounds, ClayTopologyMode, EngineTarget, MaterialSide, RendererMode, SceneNodeSnapshot,
    StudioFilterOverrides,
};

#[test]
fn r3f_plus_webgpu_tsl_are_orthogonal_and_wrap_canvas() {
    let code = r##"
import * as THREE from "three/webgpu";
import { color, sin, positionWorld } from "three/tsl";

export default function CrystalProp() {
  return (
    <group name="crystal_root">
      <mesh name="crystal_core">
        <icosahedronGeometry args={[0.8, 3]} />
        <meshPhysicalNodeMaterial colorNode={color("#38bdf8").mul(sin(positionWorld.y).mul(0.2).add(0.8))} transmission={0.85} />
      </mesh>
    </group>
  );
}
"##;
    let analysis = analyze_code_capabilities(code, "CrystalProp.tsx").expect("analyze r3f+webgpu");
    assert!(analysis.features.has_r3f);
    assert!(analysis.features.has_web_gpu_tsl);
    assert_eq!(analysis.renderer_mode, RendererMode::WebgpuTsl);
    assert!(analysis.needs_canvas_wrap);

    let recommended = build_recommended_options(&analysis);
    assert_eq!(recommended.clay_mode, ClayTopologyMode::HardSurface);

    let transpiled = transpile_to_browser_esm(
        code,
        &TranspileOptions {
            entry_file: "CrystalProp.tsx".to_string(),
            allow_unpinned_imports: false,
        },
    )
    .expect("transpile r3f+webgpu");
    assert!(transpiled.code.contains("meshPhysicalNodeMaterial"));
}

#[test]
fn r3f_extended_jsx_and_vendor_imports_pass_policy() {
    let code = r##"
import { Environment, ContactShadows, Instances } from "@react-three/drei";
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js";
import { mergeGeometries } from "three-stdlib";
import CustomShaderMaterial from "three-custom-shader-material";
import { createNoise3D } from "simplex-noise";
import { inSphere } from "maath/random";

function CustomProp() {
  return (
    <group>
      <skinnedMesh />
      <points />
      <line />
      <Instances />
    </group>
  );
}

export default function Scene() {
  void RoundedBoxGeometry;
  void mergeGeometries;
  void CustomShaderMaterial;
  void createNoise3D;
  void inSphere;
  return (
    <>
      <Environment resolution={64} />
      <ContactShadows />
      <CustomProp />
    </>
  );
}
"##;
    let analysis = analyze_code_capabilities(code, "Scene.js").expect("analyze jsx in .js");
    assert!(analysis.features.has_r3f);
    assert!(analysis.features.has_skinned_mesh);

    let transpiled = transpile_to_browser_esm(
        code,
        &TranspileOptions {
            entry_file: "Scene.js".to_string(),
            allow_unpinned_imports: false,
        },
    )
    .expect("transpile extended r3f");
    assert!(transpiled.resolved_imports.len() >= 6);

    for spec in [
        "@react-three/drei",
        "three/addons/geometries/RoundedBoxGeometry.js",
        "three/addons/loaders/STLLoader.js",
        "three/addons/loaders/DRACOLoader.js",
        "three/addons/loaders/KTX2Loader.js",
        "three/addons/curves/CurveExtras.js",
        "three/addons/modifiers/SimplifyModifier.js",
        "three-stdlib",
        "three-custom-shader-material",
        "simplex-noise",
        "maath/random",
    ] {
        assert!(is_pinned_vendor_specifier(spec), "expected pinned: {spec}");
    }

    let web_profile = engine_target_profile(EngineTarget::Web);
    assert!(!web_profile.gltfpack_args.iter().any(|a| a == "-tc" || a == "-tw"));
    assert!(web_profile.gltfpack_args.iter().any(|a| a == "-noq"));
    assert!(web_profile.gltfpack_args.windows(2).any(|w| w == ["-tu", "normal,attrib"]));

    let profile = engine_target_profile(EngineTarget::R3f);
    assert_eq!(profile.target, EngineTarget::R3f);
    assert!(profile.gltfpack_args.contains(&"-cc".to_string()));
    assert!(profile.gltfpack_args.contains(&"-noq".to_string()));
    assert!(!profile.gltfpack_args.contains(&"-tc".to_string()));
    assert!(!profile.gltfpack_args.contains(&"-tl".to_string()));
}

#[test]
fn pinned_vendor_specifiers_stay_synced_with_sandbox_vendor_mjs() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let vendor_mjs = manifest_dir
        .ancestors()
        .nth(2)
        .expect("product dir")
        .join("sandbox-js")
        .join("src")
        .join("vendor.mjs");
    let src = std::fs::read_to_string(&vendor_mjs).expect("read product/sandbox-js/src/vendor.mjs");
    let mut addons_in_js = Vec::new();
    let mut in_addons = false;
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("const ADDON_MODULES") {
            in_addons = true;
            continue;
        }
        if in_addons {
            if trimmed == "];" {
                break;
            }
            if let Some(rest) = trimmed.strip_prefix("[\"") {
                if let Some(subpath) = rest.split('"').next() {
                    addons_in_js.push(subpath.to_string());
                }
            }
        }
    }
    assert!(!addons_in_js.is_empty(), "failed to parse ADDON_MODULES from vendor.mjs");
    for subpath in &addons_in_js {
        let jsm = format!("three/examples/jsm/{subpath}");
        let addon = format!("three/addons/{subpath}");
        assert!(is_pinned_vendor_specifier(&jsm), "vendor.mjs addon missing from PINNED_VENDOR_SPECIFIERS: {jsm}");
        assert!(is_pinned_vendor_specifier(&addon), "vendor.mjs addon missing from PINNED_VENDOR_SPECIFIERS: {addon}");
    }
    for &spec in t2a_ir::PINNED_VENDOR_SPECIFIERS {
        if let Some(sub) = spec
            .strip_prefix("three/examples/jsm/")
            .or_else(|| spec.strip_prefix("three/addons/"))
        {
            assert!(
                addons_in_js.iter().any(|a| a == sub),
                "PINNED_VENDOR_SPECIFIERS entry missing from vendor.mjs ADDON_MODULES: {spec}"
            );
        } else {
            let quoted = format!("\"{spec}\":");
            let bare = format!("{spec}:");
            assert!(
                src.contains(&quoted) || src.contains(&bare),
                "PINNED_VENDOR_SPECIFIERS entry missing from vendor.mjs VENDOR map: {spec}"
            );
        }
    }
}

#[test]
fn studio_classifier_propagates_studio_tag_with_asset_override() {
    let nodes = vec![
        SceneNodeSnapshot {
            id: "root".into(),
            name: "scene".into(),
            object_type: "Scene".into(),
            parent_id: None,
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: false,
            is_mesh: false,
            material_type: None,
            material_side: None,
            geometry_type: None,
            world_bounds: None,
            triangle_count: 0,
            user_data_studio_tag: None,
        },
        SceneNodeSnapshot {
            id: "root/drei_env".into(),
            name: "drei_contact_shadows".into(),
            object_type: "Group".into(),
            parent_id: Some("root".into()),
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: false,
            is_mesh: false,
            material_type: None,
            material_side: None,
            geometry_type: None,
            world_bounds: None,
            triangle_count: 0,
            user_data_studio_tag: Some("studio".into()),
        },
        SceneNodeSnapshot {
            id: "root/drei_env/plane".into(),
            name: "shadow_quad".into(),
            object_type: "Mesh".into(),
            parent_id: Some("root/drei_env".into()),
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: false,
            is_mesh: true,
            material_type: Some("MeshBasicMaterial".into()),
            material_side: Some(MaterialSide::FrontSide),
            geometry_type: Some("PlaneGeometry".into()),
            world_bounds: Some(Box3Bounds { min: [-1.0, 0.0, -1.0], max: [1.0, 0.0, 1.0] }),
            triangle_count: 2,
            user_data_studio_tag: None,
        },
        SceneNodeSnapshot {
            id: "root/drei_env/hero_override".into(),
            name: "hero_override".into(),
            object_type: "Mesh".into(),
            parent_id: Some("root/drei_env".into()),
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: false,
            is_mesh: true,
            material_type: Some("MeshStandardMaterial".into()),
            material_side: Some(MaterialSide::FrontSide),
            geometry_type: Some("BoxGeometry".into()),
            world_bounds: Some(Box3Bounds { min: [-0.2, 0.0, -0.2], max: [0.2, 0.4, 0.2] }),
            triangle_count: 12,
            user_data_studio_tag: Some("asset".into()),
        },
    ];

    let report = classify_scene_nodes(&nodes, Some(&StudioFilterOverrides::default()));
    assert!(report.excluded_node_ids.contains(&"root/drei_env/plane".to_string()));
    assert!(!report.asset_node_ids.contains(&"root/drei_env/plane".to_string()));
    assert!(report.asset_node_ids.contains(&"root/drei_env/hero_override".to_string()));
    assert!(!report.excluded_node_ids.contains(&"root/drei_env/hero_override".to_string()));
}
