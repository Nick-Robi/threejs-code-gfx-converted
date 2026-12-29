use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{
    ColorSpace, NormalConvention, RendererMode, ShaderDiagnosticSeverity, SsaaFactor,
    TextureResolution, UnbakeableTermKind, Vec3, Vec4,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum BakeChannelKind {
    BaseColor,
    Normal,
    Orm,
    Emissive,
    Coverage,
    Transmission,
    Clearcoat,
    ClearcoatNormal,
    Sheen,
    Iridescence,
    Anisotropy,
    Specular,
    Ao,
    Unlit,
}

impl BakeChannelKind {
    pub const fn uses_srgb_rgb(self) -> bool {
        match self {
            Self::BaseColor | Self::Emissive | Self::Unlit | Self::Sheen | Self::Specular => true,
            Self::Normal | Self::Orm | Self::Coverage | Self::Transmission | Self::Clearcoat
            | Self::ClearcoatNormal | Self::Iridescence | Self::Anisotropy | Self::Ao => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BakedTextureFormat {
    Png8,
    Png16,
    Exr32f,
    Ktx2,
    Webp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MaterialAlphaMode {
    Opaque,
    Mask,
    Blend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MaterialRendererPath {
    WebgpuTsl,
    Webgl2Mrt,
    Unlit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TextureChannelDescriptor {
    pub channel: BakeChannelKind,
    pub uri: String,
    pub width: u32,
    pub height: u32,
    pub color_space: ColorSpace,
    pub format: BakedTextureFormat,
    pub bit_depth: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_convention: Option<NormalConvention>,
    pub jfa_dilated: bool,
    pub ssaa_factor: SsaaFactor,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ViewRimColorSpace {
    Srgb,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ViewRimBackface {
    Clamp,
    Abs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ViewDependentRimIr {
    pub color: Vec3,
    pub strength: f32,
    pub power: f32,
    pub color_space: ViewRimColorSpace,
    pub backface: ViewRimBackface,
    pub tone_mapped: bool,
    pub fit_rmse: f32,
}

impl ViewDependentRimIr {
    pub fn is_renderable(&self) -> bool {
        self.color.iter().all(|c| c.is_finite())
            && self.strength.is_finite()
            && self.strength > 0.0
            && self.power.is_finite()
            && self.power > 0.0
    }
}

impl MaterialBakeIr {
    pub fn user_warnings(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for mat in &self.materials {
            for diag in mat.diagnostics.iter().filter(|d| d.severity != ShaderDiagnosticSeverity::Info) {
                let line = format!("material '{}': {} [{}]", mat.name, diag.message, diag.code);
                if !out.contains(&line) {
                    out.push(line);
                }
            }
        }
        out
    }
}

pub const UNBAKEABLE_VIEW_DEPENDENT_UNFIT_CODE: &str = "T2A_UNBAKEABLE_VIEW_DEPENDENT_UNFIT";

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KhrMaterialExtensionsIr {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlit: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive_strength: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ior: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transmission_factor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_factor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attenuation_distance: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attenuation_color: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearcoat_factor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearcoat_roughness_factor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheen_color_factor: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheen_roughness_factor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iridescence_factor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iridescence_ior: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iridescence_thickness_minimum: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iridescence_thickness_maximum: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specular_factor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specular_color_factor: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anisotropy_strength: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anisotropy_rotation: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_dependent_rim: Option<ViewDependentRimIr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_mapped: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShaderCapabilityDiagnostic {
    pub code: String,
    pub severity: ShaderDiagnosticSeverity,
    pub kind: UnbakeableTermKind,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub remediation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BakedMaterialIr {
    pub id: String,
    pub name: String,
    pub source_material_type: String,
    pub renderer_path: MaterialRendererPath,
    pub alpha_mode: MaterialAlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub base_color_factor: Vec4,
    pub metallic_factor: f32,
    pub roughness_factor: f32,
    pub emissive_factor: Vec3,
    pub extensions: KhrMaterialExtensionsIr,
    pub channels: Vec<TextureChannelDescriptor>,
    pub uses_vertex_colors: bool,
    pub uses_source_uv_transform: bool,
    #[serde(default)]
    pub uses_world_space_shading: bool,
    #[serde(default)]
    pub synthetic_ao_baked: bool,
    pub diagnostics: Vec<ShaderCapabilityDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BakePassConfig {
    pub resolution: TextureResolution,
    pub ssaa_factor: SsaaFactor,
    pub jfa_passes: u32,
    pub jfa_precision: String,
    pub tone_mapping: String,
    pub msaa_samples: u8,
    pub ao_ray_count: u32,
    pub coverage_channel_format: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MaterialBakeIr {
    pub schema_version: String,
    pub renderer_mode: RendererMode,
    pub pass_config: BakePassConfig,
    pub materials: Vec<BakedMaterialIr>,
    pub diagnostics: Vec<ShaderCapabilityDiagnostic>,
    pub unbakeable_warnings_count: u32,
    pub bake_duration_ms: f64,
    pub ao_duration_ms: f64,
    pub jfa_duration_ms: f64,
}
