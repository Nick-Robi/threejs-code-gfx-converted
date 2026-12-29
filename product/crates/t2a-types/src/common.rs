use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub type Vec2 = [f32; 2];
pub type Vec3 = [f32; 3];
pub type Vec4 = [f32; 4];
pub type Quat = [f32; 4];
pub type Mat4 = [f32; 16];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Box3Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Box3Bounds {
    pub fn size(&self) -> Vec3 {
        [
            (self.max[0] - self.min[0]).max(0.0),
            (self.max[1] - self.min[1]).max(0.0),
            (self.max[2] - self.min[2]).max(0.0),
        ]
    }

    pub fn center(&self) -> Vec3 {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
            (self.min[2] + self.max[2]) * 0.5,
        ]
    }

    pub fn is_finite(&self) -> bool {
        self.min.iter().all(|v| v.is_finite()) && self.max.iter().all(|v| v.is_finite())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TransformTrs {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for TransformTrs {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "u32", into = "u32")]
#[schemars(with = "u32", extend("enum" = [512, 1024, 2048, 4096, 8192]))]
pub enum TextureResolution {
    Res512 = 512,
    Res1024 = 1024,
    Res2048 = 2048,
    Res4096 = 4096,
    Res8192 = 8192,
}

impl TextureResolution {
    pub const fn pixels(self) -> u32 {
        self as u32
    }

    pub const fn clamp_from_u32(val: u32) -> Self {
        if val <= 512 {
            Self::Res512
        } else if val <= 1024 {
            Self::Res1024
        } else if val <= 2048 {
            Self::Res2048
        } else if val <= 4096 {
            Self::Res4096
        } else {
            Self::Res8192
        }
    }
}

impl From<TextureResolution> for u32 {
    fn from(value: TextureResolution) -> Self {
        value as u32
    }
}

impl TryFrom<u32> for TextureResolution {
    type Error = String;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            512 => Ok(Self::Res512),
            1024 => Ok(Self::Res1024),
            2048 => Ok(Self::Res2048),
            4096 => Ok(Self::Res4096),
            8192 => Ok(Self::Res8192),
            other => Err(format!(
                "invalid TextureResolution {other}; expected 512|1024|2048|4096|8192"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "u8", into = "u8")]
#[schemars(with = "u8", extend("enum" = [1, 2, 4]))]
pub enum SsaaFactor {
    X1 = 1,
    X2 = 2,
    X4 = 4,
}

impl SsaaFactor {
    pub const fn multiplier(self) -> u32 {
        self as u32
    }
}

impl From<SsaaFactor> for u8 {
    fn from(value: SsaaFactor) -> Self {
        value as u8
    }
}

impl TryFrom<u8> for SsaaFactor {
    type Error = String;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::X1),
            2 => Ok(Self::X2),
            4 => Ok(Self::X4),
            other => Err(format!("invalid SsaaFactor {other}; expected 1|2|4")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ColorSpace {
    Srgb,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NormalConvention {
    OpenglPlusY,
    DirectxMinusY,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RendererMode {
    WebgpuTsl,
    Webgl2,
    R3f,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ClayTopologyMode {
    HardSurface,
    Manifold,
    Quad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EngineTarget {
    CanonicalGlb,
    Ue5,
    Unity,
    Godot,
    Roblox,
    Web,
    R3f,
    Usdz,
}

impl EngineTarget {
    pub const ALL: [Self; 7] = [
        Self::CanonicalGlb,
        Self::Ue5,
        Self::Unity,
        Self::Godot,
        Self::Roblox,
        Self::Web,
        Self::Usdz,
    ];

    pub const ALL_TARGETS: [Self; 8] = [
        Self::CanonicalGlb,
        Self::Ue5,
        Self::Unity,
        Self::Godot,
        Self::Roblox,
        Self::Web,
        Self::R3f,
        Self::Usdz,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ComputeTier {
    Local,
    ColabCpu,
    ColabT4,
    ColabL4,
    ColabG4,
    Cloud,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ShaderDiagnosticSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum UnbakeableTermKind {
    ViewDependent,
    ScreenSpace,
    RaymarchSdf,
    TimeVarying,
    CustomShaderUnlit,
    Postprocessing,
    DynamicEnv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CoordinateHandedness {
    RightHanded,
    LeftHanded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum UpAxis {
    #[serde(rename = "+Y")]
    PlusY,
    #[serde(rename = "+Z")]
    PlusZ,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum ForwardAxis {
    #[serde(rename = "-Z")]
    MinusZ,
    #[serde(rename = "+Z")]
    PlusZ,
    #[serde(rename = "+X")]
    PlusX,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum MaterialSide {
    FrontSide,
    BackSide,
    DoubleSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ChannelPackingScheme {
    Orm,
    UrpMetallicSmoothness,
    HdrpMaskMap,
    UnpackedSurfaceAppearance,
    UsdPreviewSurface,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineTargetProfile {
    pub target: EngineTarget,
    pub formats: Vec<String>,
    pub handedness: CoordinateHandedness,
    pub up_axis: UpAxis,
    pub unit_scale_from_meters: f32,
    pub unit_label: String,
    pub normal_convention: NormalConvention,
    pub channel_packing: ChannelPackingScheme,
    pub max_triangles_per_part: Option<u32>,
    pub max_texture_resolution: TextureResolution,
    pub supports_meshopt: bool,
    pub requires_unquantized_positions: bool,
    pub gltfpack_args: Vec<String>,
}
