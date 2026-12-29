use std::path::Path;

use t2a_types::{
    ChannelPackingScheme, ConversionOptions, CoordinateHandedness, EngineTarget,
    EngineTargetProfile, NormalConvention, ParityComparisonMode, ParityThresholds,
    TextureResolution, UpAxis,
};

use crate::analyzer::StaticCodeAnalysisResult;

pub const PINNED_VENDOR_SPECIFIERS: &[&str] = &[
    "three",
    "three/webgpu",
    "three/tsl",
    "react",
    "react-dom",
    "react-dom/client",
    "react/jsx-runtime",
    "react/jsx-dev-runtime",
    "@react-three/fiber",
    "@react-three/drei",
    "three-stdlib",
    "three-custom-shader-material",
    "three-custom-shader-material/vanilla",
    "three-mesh-bvh",
    "simplex-noise",
    "maath",
    "maath/buffer",
    "maath/easing",
    "maath/geometry",
    "maath/matrix",
    "maath/misc",
    "maath/random",
    "maath/three",
    "maath/triangle",
    "maath/vector2",
    "maath/vector3",
    "three/examples/jsm/loaders/GLTFLoader.js",
    "three/addons/loaders/GLTFLoader.js",
    "three/examples/jsm/loaders/DRACOLoader.js",
    "three/addons/loaders/DRACOLoader.js",
    "three/examples/jsm/loaders/KTX2Loader.js",
    "three/addons/loaders/KTX2Loader.js",
    "three/examples/jsm/loaders/OBJLoader.js",
    "three/addons/loaders/OBJLoader.js",
    "three/examples/jsm/loaders/FBXLoader.js",
    "three/addons/loaders/FBXLoader.js",
    "three/examples/jsm/loaders/STLLoader.js",
    "three/addons/loaders/STLLoader.js",
    "three/examples/jsm/loaders/SVGLoader.js",
    "three/addons/loaders/SVGLoader.js",
    "three/examples/jsm/loaders/FontLoader.js",
    "three/addons/loaders/FontLoader.js",
    "three/examples/jsm/loaders/RGBELoader.js",
    "three/addons/loaders/RGBELoader.js",
    "three/examples/jsm/loaders/EXRLoader.js",
    "three/addons/loaders/EXRLoader.js",
    "three/examples/jsm/environments/RoomEnvironment.js",
    "three/addons/environments/RoomEnvironment.js",
    "three/examples/jsm/utils/BufferGeometryUtils.js",
    "three/addons/utils/BufferGeometryUtils.js",
    "three/examples/jsm/utils/SkeletonUtils.js",
    "three/addons/utils/SkeletonUtils.js",
    "three/examples/jsm/geometries/RoundedBoxGeometry.js",
    "three/addons/geometries/RoundedBoxGeometry.js",
    "three/examples/jsm/geometries/TeapotGeometry.js",
    "three/addons/geometries/TeapotGeometry.js",
    "three/examples/jsm/geometries/ParametricGeometry.js",
    "three/addons/geometries/ParametricGeometry.js",
    "three/examples/jsm/geometries/TextGeometry.js",
    "three/addons/geometries/TextGeometry.js",
    "three/examples/jsm/geometries/DecalGeometry.js",
    "three/addons/geometries/DecalGeometry.js",
    "three/examples/jsm/geometries/ConvexGeometry.js",
    "three/addons/geometries/ConvexGeometry.js",
    "three/examples/jsm/controls/OrbitControls.js",
    "three/addons/controls/OrbitControls.js",
    "three/examples/jsm/curves/CurveExtras.js",
    "three/addons/curves/CurveExtras.js",
    "three/examples/jsm/modifiers/SimplifyModifier.js",
    "three/addons/modifiers/SimplifyModifier.js",
    "three/examples/jsm/libs/meshopt_decoder.module.js",
    "three/addons/libs/meshopt_decoder.module.js",
];

pub fn is_pinned_vendor_specifier(specifier: &str) -> bool {
    PINNED_VENDOR_SPECIFIERS.contains(&specifier)
}

pub fn default_conversion_options() -> ConversionOptions {
    ConversionOptions::default()
}

pub fn default_parity_thresholds(mode: ParityComparisonMode) -> ParityThresholds {
    ParityThresholds::for_mode(mode)
}

pub fn build_recommended_options(analysis: &StaticCodeAnalysisResult) -> ConversionOptions {
    let mut opts = ConversionOptions::default();
    if analysis.features.has_shader_material || analysis.features.has_raw_shader_material {
        opts.bake_ao = false;
    }
    opts
}

fn s_vec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

pub fn engine_target_profile(target: EngineTarget) -> EngineTargetProfile {
    let mut base = EngineTargetProfile {
        target,
        formats: s_vec(&[".glb"]),
        handedness: CoordinateHandedness::RightHanded,
        up_axis: UpAxis::PlusY,
        unit_scale_from_meters: 1.0,
        unit_label: "m".to_string(),
        normal_convention: NormalConvention::OpenglPlusY,
        channel_packing: ChannelPackingScheme::Orm,
        max_triangles_per_part: None,
        max_texture_resolution: TextureResolution::Res4096,
        supports_meshopt: false,
        requires_unquantized_positions: true,
        gltfpack_args: Vec::new(),
    };
    match target {
        EngineTarget::CanonicalGlb => base,
        EngineTarget::Ue5 => {
            base.formats = s_vec(&[".glb", ".usd", ".fbx"]);
            base.handedness = CoordinateHandedness::LeftHanded;
            base.up_axis = UpAxis::PlusZ;
            base.unit_scale_from_meters = 100.0;
            base.unit_label = "cm".to_string();
            base.normal_convention = NormalConvention::DirectxMinusY;
            base.gltfpack_args = s_vec(&["-noq", "-kn", "-km", "-ke"]);
            base
        }
        EngineTarget::Unity => {
            base.formats = s_vec(&[".glb", ".fbx"]);
            base.handedness = CoordinateHandedness::LeftHanded;
            base.channel_packing = ChannelPackingScheme::UrpMetallicSmoothness;
            base.supports_meshopt = true;
            base.requires_unquantized_positions = false;
            base.gltfpack_args = s_vec(&["-kn", "-km", "-ke"]);
            base
        }
        EngineTarget::Godot => {
            base.gltfpack_args = s_vec(&["-noq", "-kn", "-km", "-ke"]);
            base
        }
        EngineTarget::Roblox => {
            base.unit_scale_from_meters = 3.5714;
            base.unit_label = "studs".to_string();
            base.channel_packing = ChannelPackingScheme::UnpackedSurfaceAppearance;
            base.max_triangles_per_part = Some(20_000);
            base.max_texture_resolution = TextureResolution::Res1024;
            base
        }
        EngineTarget::Web => {
            base.max_texture_resolution = TextureResolution::Res2048;
            base.supports_meshopt = true;
            base.requires_unquantized_positions = false;
            base.gltfpack_args = s_vec(&[
                "-cc",
                "-kn",
                "-km",
                "-ke",
                "-tc",
                "color",
                "-tu",
                "normal,attrib",
                "-tl",
                "2048",
            ]);
            base
        }
        EngineTarget::R3f => {
            base.formats = s_vec(&[".tsx", ".glb"]);
            base.max_texture_resolution = TextureResolution::Res2048;
            base.supports_meshopt = true;
            base.requires_unquantized_positions = true;
            // WHY(compat): Drei useGLTF ships without KTX2Loader; `gltfpack_args` `-noq` preserves exact named mesh nodes without -tc/-tl.
            base.gltfpack_args = s_vec(&["-cc", "-noq", "-kn", "-km", "-ke"]);
            base
        }
        EngineTarget::Usdz => {
            base.formats = s_vec(&[".usdz"]);
            base.channel_packing = ChannelPackingScheme::UsdPreviewSurface;
            base.max_texture_resolution = TextureResolution::Res2048;
            base
        }
    }
}

pub fn sanitize_entry_file_name(raw: Option<&str>) -> String {
    let input = raw.unwrap_or("entry.tsx").replace('\\', "/");
    let base = input.rsplit('/').next().unwrap_or("entry.tsx");
    let safe: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() || safe == "." || safe == ".." {
        "entry.tsx".to_string()
    } else {
        safe
    }
}

pub fn sanitize_entry_rel_path(raw: Option<&str>) -> String {
    let input = raw.unwrap_or("entry.tsx").replace('\\', "/");
    let mut parts = Vec::new();
    for seg in input.split('/') {
        let trimmed = seg.trim();
        if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
            continue;
        }
        let safe: String = trimmed
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if !safe.is_empty() && safe != "." && safe != ".." {
            parts.push(safe);
        }
    }
    if parts.is_empty() {
        "entry.tsx".to_string()
    } else {
        parts.join("/")
    }
}

pub fn derive_asset_name_from_file(file_name: &str, explicit: Option<&str>) -> String {
    let raw = match explicit {
        Some(name) if !name.trim().is_empty() => name.to_string(),
        _ => Path::new(file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Asset")
            .to_string(),
    };
    let mut out = String::new();
    let mut prev_under = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
            prev_under = false;
        } else if !prev_under && !out.is_empty() {
            out.push('_');
            prev_under = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "Asset".to_string()
    } else {
        trimmed.to_string()
    }
}
