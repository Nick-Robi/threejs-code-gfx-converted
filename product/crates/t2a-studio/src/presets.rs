use t2a_gpu::OrbitCamera;
use t2a_types::{Box3Bounds, ConversionOptions, EngineTarget, SsaaFactor, TextureResolution};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BakePresetKind {
    Draft1K,
    Production2K,
    Hero4K,
    Roblox20K,
    Custom,
}

impl BakePresetKind {
    pub const ALL_NAMED: [Self; 4] = [
        Self::Draft1K,
        Self::Production2K,
        Self::Hero4K,
        Self::Roblox20K,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Draft1K => "Draft 1K",
            Self::Production2K => "Production 2K",
            Self::Hero4K => "Hero 4K",
            Self::Roblox20K => "Roblox 20k",
            Self::Custom => "Custom",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Draft1K => "Draft",
            Self::Production2K => "Prod 2K",
            Self::Hero4K => "Hero 4K",
            Self::Roblox20K => "Roblox",
            Self::Custom => "Custom",
        }
    }

    pub const fn summary(self) -> &'static str {
        match self {
            Self::Draft1K => "1024px · 1x SSAA · Fast iteration (no AO or 14-view QA)",
            Self::Production2K => "2048px · 2x SSAA · BVH AO + 14-view FLIP parity QA",
            Self::Hero4K => "4096px · 4x SSAA · 128-ray BVH AO · 1024 px/m texels",
            Self::Roblox20K => "1024px · 2x SSAA · <=20k tris/part · Roblox MeshPart preset",
            Self::Custom => "User-customized resolution, SSAA, AO, or target matrix",
        }
    }

    pub fn apply_to(self, opts: &mut ConversionOptions) {
        match self {
            Self::Draft1K => {
                opts.resolution = TextureResolution::Res1024;
                opts.ssaa_factor = SsaaFactor::X1;
                opts.texels_per_unit = 256.0;
                opts.bake_ao = false;
                opts.run_parity_qa = false;
                opts.generate_lods = false;
            }
            Self::Production2K => {
                opts.resolution = TextureResolution::Res2048;
                opts.ssaa_factor = SsaaFactor::X2;
                opts.texels_per_unit = 512.0;
                opts.bake_ao = true;
                opts.ao_ray_count = 64;
                opts.run_parity_qa = true;
            }
            Self::Hero4K => {
                opts.resolution = TextureResolution::Res4096;
                opts.ssaa_factor = SsaaFactor::X4;
                opts.texels_per_unit = 1024.0;
                opts.bake_ao = true;
                opts.ao_ray_count = 128;
                opts.run_parity_qa = true;
            }
            Self::Roblox20K => {
                opts.resolution = TextureResolution::Res1024;
                opts.ssaa_factor = SsaaFactor::X2;
                opts.texels_per_unit = 512.0;
                opts.roblox_stud_scale = 3.5714;
                opts.max_triangles_per_part = 20_000;
                opts.targets = vec![EngineTarget::CanonicalGlb, EngineTarget::Roblox];
                opts.bake_ao = true;
                opts.run_parity_qa = true;
            }
            Self::Custom => {}
        }
    }

    pub fn detect(opts: &ConversionOptions) -> Self {
        if opts.resolution == TextureResolution::Res1024
            && opts.ssaa_factor == SsaaFactor::X1
            && !opts.bake_ao
            && !opts.run_parity_qa
        {
            Self::Draft1K
        } else if opts.resolution == TextureResolution::Res4096
            && opts.ssaa_factor == SsaaFactor::X4
            && opts.bake_ao
            && opts.ao_ray_count >= 128
            && opts.run_parity_qa
        {
            Self::Hero4K
        } else if opts.resolution == TextureResolution::Res1024
            && opts.ssaa_factor == SsaaFactor::X2
            && opts.targets.len() == 2
            && opts.targets.contains(&EngineTarget::CanonicalGlb)
            && opts.targets.contains(&EngineTarget::Roblox)
        {
            Self::Roblox20K
        } else if opts.resolution == TextureResolution::Res2048
            && opts.ssaa_factor == SsaaFactor::X2
            && opts.bake_ao
            && opts.run_parity_qa
        {
            Self::Production2K
        } else {
            Self::Custom
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptTemplateKind {
    R3fTsx,
    WebGpuTsl,
    ThreeWebGl2,
    MinimalBlank,
}

impl ScriptTemplateKind {
    pub const ALL: [Self; 4] = [
        Self::R3fTsx,
        Self::WebGpuTsl,
        Self::ThreeWebGl2,
        Self::MinimalBlank,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::R3fTsx => "React Three Fiber (.tsx)",
            Self::WebGpuTsl => "WebGPU + TSL Node (.ts)",
            Self::ThreeWebGl2 => "Three.js PBR Prop (.js)",
            Self::MinimalBlank => "Minimal Scene Module (.js)",
        }
    }

    pub const fn default_filename(self) -> &'static str {
        match self {
            Self::R3fTsx => "custom-asset.tsx",
            Self::WebGpuTsl => "custom-tsl-prop.ts",
            Self::ThreeWebGl2 => "custom-prop.js",
            Self::MinimalBlank => "scene.js",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::R3fTsx => "R3F",
            Self::WebGpuTsl => "WebGPU+TSL",
            Self::ThreeWebGl2 => "WebGL2",
            Self::MinimalBlank => "Minimal",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::R3fTsx => "Declarative JSX component with CanvasTexture markings and physical clearcoat.",
            Self::WebGpuTsl => "Procedural WebGPU TSL MeshPhysicalNodeMaterial with triplanar noise.",
            Self::ThreeWebGl2 => "Clean pure-Three.js lathe/cylinder assembly with calibrated PBR maps.",
            Self::MinimalBlank => "Barebones Three.js mesh module ready to customize from scratch.",
        }
    }

    pub const fn starter_source(self) -> &'static str {
        match self {
            Self::R3fTsx => {
                "import { Canvas } from \"@react-three/fiber\";\nimport * as THREE from \"three\";\n\nexport function AssetProp() {\n  return (\n    <group name=\"prop_root\">\n      <mesh name=\"chassis_body\" position={[0, 0.5, 0]}>\n        <cylinderGeometry args={[0.45, 0.55, 1.0, 24]} />\n        <meshPhysicalMaterial color=\"#2d3b4e\" metalness={0.78} roughness={0.28} clearcoat={0.4} />\n      </mesh>\n    </group>\n  );\n}\n\nexport default function Scene() {\n  return (\n    <Canvas>\n      <AssetProp />\n    </Canvas>\n  );\n}\n"
            }
            Self::WebGpuTsl => {
                "import * as THREE from \"three/webgpu\";\nimport { color, float, mx_noise_float, positionLocal } from \"three/tsl\";\n\nconst scene = new THREE.Scene();\nconst body = new THREE.Mesh(\n  new THREE.BoxGeometry(1.1, 0.7, 0.9),\n  new THREE.MeshPhysicalNodeMaterial(),\n);\nbody.name = \"tsl_housing\";\nbody.material.colorNode = color(\"#3b6d7c\").mix(color(\"#c9d4de\"), mx_noise_float(positionLocal.mul(3.5)));\nbody.material.roughnessNode = float(0.32);\nbody.material.metalnessNode = float(0.65);\nbody.position.set(0, 0.35, 0);\nscene.add(body);\nexport default scene;\n"
            }
            Self::ThreeWebGl2 => {
                "import * as THREE from \"three\";\n\nconst scene = new THREE.Scene();\nconst hullMat = new THREE.MeshStandardMaterial({\n  name: \"brushed_alloy\",\n  color: 0x3b4859,\n  metalness: 0.85,\n  roughness: 0.28,\n});\nconst base = new THREE.Mesh(new THREE.CylinderGeometry(0.6, 0.72, 0.32, 24), hullMat);\nbase.name = \"pedestal\";\nbase.position.y = 0.16;\nconst mast = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.22, 0.9, 18), hullMat);\nmast.name = \"central_column\";\nmast.position.y = 0.77;\nscene.add(base, mast);\nexport default scene;\n"
            }
            Self::MinimalBlank => {
                "import * as THREE from \"three\";\n\nconst scene = new THREE.Scene();\nconst mesh = new THREE.Mesh(\n  new THREE.BoxGeometry(1, 1, 1),\n  new THREE.MeshStandardMaterial({ name: \"clay_base\", color: 0x6c7a89, roughness: 0.5 }),\n);\nmesh.name = \"cube_asset\";\nmesh.position.y = 0.5;\nscene.add(mesh);\nexport default scene;\n"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraPreset {
    Iso,
    Front,
    Back,
    Left,
    Right,
    Top,
    Fit,
}

impl CameraPreset {
    pub const ALL: [Self; 7] = [
        Self::Iso,
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Fit,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Iso => "Perspective Iso",
            Self::Front => "Front (+Z)",
            Self::Back => "Back (-Z)",
            Self::Left => "Left (-X)",
            Self::Right => "Right (+X)",
            Self::Top => "Top (+Y)",
            Self::Fit => "Fit Bounds",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Iso => "Iso",
            Self::Front => "Front",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Fit => "Fit",
        }
    }

    pub const fn shortcut(self) -> &'static str {
        match self {
            Self::Iso => "Home",
            Self::Fit => "F",
            _ => "",
        }
    }
}

pub fn apply_camera_preset(
    cam: &mut OrbitCamera,
    bounds: Option<&Box3Bounds>,
    preset: CameraPreset,
) {
    if let Some(b) = bounds {
        cam.fit_to_bounds(b);
    } else if preset == CameraPreset::Fit {
        *cam = OrbitCamera::default();
        return;
    }
    match preset {
        CameraPreset::Iso => {
            cam.yaw = 0.65;
            cam.pitch = 0.35;
        }
        CameraPreset::Front => {
            cam.yaw = 0.0;
            cam.pitch = 0.0;
        }
        CameraPreset::Back => {
            cam.yaw = std::f32::consts::PI;
            cam.pitch = 0.0;
        }
        CameraPreset::Right => {
            cam.yaw = std::f32::consts::FRAC_PI_2;
            cam.pitch = 0.0;
        }
        CameraPreset::Left => {
            cam.yaw = -std::f32::consts::FRAC_PI_2;
            cam.pitch = 0.0;
        }
        CameraPreset::Top => {
            cam.yaw = 0.0;
            cam.pitch = 1.50;
        }
        CameraPreset::Fit => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LeftActivityTab {
    Create,
    #[default]
    Code,
    Fixtures,
    Scene,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RightInspectorTab {
    Customize,
    PhysicsLight,
    #[default]
    BakeExport,
    ParityQa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConsoleDrawerTab {
    #[default]
    Telemetry,
    Diagnostics,
    CliRepro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsModalTab {
    #[default]
    Baker,
    Geometry,
    Targets,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingAction {
    LoadFixture(String),
    OpenScriptFile,
    NewScript,
    RevertToFixture,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmPromptState {
    pub title: String,
    pub body: String,
    pub action: PendingAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewScriptModalState {
    pub open: bool,
    pub file_name: String,
    pub template: ScriptTemplateKind,
    pub error: Option<String>,
}

impl Default for NewScriptModalState {
    fn default() -> Self {
        Self {
            open: false,
            file_name: ScriptTemplateKind::R3fTsx.default_filename().to_string(),
            template: ScriptTemplateKind::R3fTsx,
            error: None,
        }
    }
}
