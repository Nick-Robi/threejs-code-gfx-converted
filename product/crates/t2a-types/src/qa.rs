use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Box3Bounds, EngineTarget, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ParityCameraViewKind {
    OrthoFront,
    OrthoBack,
    OrthoLeft,
    OrthoRight,
    OrthoTop,
    OrthoBottom,
    #[serde(rename = "persp-000")]
    Persp000,
    #[serde(rename = "persp-045")]
    Persp045,
    #[serde(rename = "persp-090")]
    Persp090,
    #[serde(rename = "persp-135")]
    Persp135,
    #[serde(rename = "persp-180")]
    Persp180,
    #[serde(rename = "persp-225")]
    Persp225,
    #[serde(rename = "persp-270")]
    Persp270,
    #[serde(rename = "persp-315")]
    Persp315,
}

impl ParityCameraViewKind {
    pub const ALL: [Self; 14] = [
        Self::OrthoFront,
        Self::OrthoBack,
        Self::OrthoLeft,
        Self::OrthoRight,
        Self::OrthoTop,
        Self::OrthoBottom,
        Self::Persp000,
        Self::Persp045,
        Self::Persp090,
        Self::Persp135,
        Self::Persp180,
        Self::Persp225,
        Self::Persp270,
        Self::Persp315,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::OrthoFront => 0,
            Self::OrthoBack => 1,
            Self::OrthoLeft => 2,
            Self::OrthoRight => 3,
            Self::OrthoTop => 4,
            Self::OrthoBottom => 5,
            Self::Persp000 => 6,
            Self::Persp045 => 7,
            Self::Persp090 => 8,
            Self::Persp135 => 9,
            Self::Persp180 => 10,
            Self::Persp225 => 11,
            Self::Persp270 => 12,
            Self::Persp315 => 13,
        }
    }

    pub fn file_name(self) -> String {
        format!("view_{:02}.png", self.index())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ParityComparisonMode {
    SameRenderer,
    CrossEngine,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParityViewMetrics {
    pub view: ParityCameraViewKind,
    pub flip_mean: f64,
    pub flip_p95: f64,
    #[serde(rename = "silhouetteIoU")]
    pub silhouette_iou: f64,
    pub albedo_delta_e00_mean: f64,
    pub albedo_delta_e00_p95: f64,
    pub ssim: f64,
    pub world_normal_error_mean_deg: f64,
    pub world_normal_error_p95_deg: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_image_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_image_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flip_heatmap_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParityAggregateMetrics {
    pub flip_mean: f64,
    pub flip_max_view: f64,
    #[serde(rename = "silhouetteIoUMin")]
    pub silhouette_iou_min: f64,
    #[serde(rename = "silhouetteIoUMean")]
    pub silhouette_iou_mean: f64,
    pub albedo_delta_e00_mean: f64,
    pub albedo_delta_e00_p95: f64,
    pub ssim_mean: f64,
    pub ssim_min: f64,
    pub world_normal_error_mean_deg: f64,
    pub world_normal_error_p95_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParityThresholds {
    pub flip_mean_max: f64,
    #[serde(rename = "silhouetteIoUMin")]
    pub silhouette_iou_min: f64,
    pub albedo_delta_e00_mean_max: f64,
    pub albedo_delta_e00_p95_max: f64,
    pub ssim_min: f64,
    pub world_normal_error_mean_deg_max: f64,
    pub world_normal_error_p95_deg_max: f64,
}

impl ParityThresholds {
    pub const fn for_mode(mode: ParityComparisonMode) -> Self {
        match mode {
            ParityComparisonMode::SameRenderer => Self {
                flip_mean_max: 0.05,
                silhouette_iou_min: 0.99,
                albedo_delta_e00_mean_max: 1.5,
                albedo_delta_e00_p95_max: 3.0,
                ssim_min: 0.96,
                world_normal_error_mean_deg_max: 2.0,
                world_normal_error_p95_deg_max: 5.0,
            },
            ParityComparisonMode::CrossEngine => Self {
                flip_mean_max: 0.12,
                silhouette_iou_min: 0.97,
                albedo_delta_e00_mean_max: 1.5,
                albedo_delta_e00_p95_max: 3.0,
                ssim_min: 0.96,
                world_normal_error_mean_deg_max: 2.0,
                world_normal_error_p95_deg_max: 5.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ParityGateProfile {
    SameRenderer,
    CrossEngine,
    Lod1,
    Lod2,
}

impl ParityGateProfile {
    pub const fn for_mode(mode: ParityComparisonMode) -> Self {
        match mode {
            ParityComparisonMode::SameRenderer => Self::SameRenderer,
            ParityComparisonMode::CrossEngine => Self::CrossEngine,
        }
    }

    pub const fn thresholds(self) -> ParityThresholds {
        match self {
            Self::SameRenderer => ParityThresholds::for_mode(ParityComparisonMode::SameRenderer),
            Self::CrossEngine => ParityThresholds::for_mode(ParityComparisonMode::CrossEngine),
            Self::Lod1 => LOD1_THRESHOLDS,
            Self::Lod2 => LOD2_THRESHOLDS,
        }
    }
}

// WHY(invariant): `LOD1_THRESHOLDS` relaxes only silhouette IoU and normals of `ParityThresholds::for_mode`; decimation keeps UVs, so color limits stay.
pub const LOD1_THRESHOLDS: ParityThresholds = ParityThresholds {
    flip_mean_max: 0.05,
    silhouette_iou_min: 0.97,
    albedo_delta_e00_mean_max: 1.5,
    albedo_delta_e00_p95_max: 3.0,
    ssim_min: 0.96,
    world_normal_error_mean_deg_max: 3.0,
    world_normal_error_p95_deg_max: 7.5,
};

// WHY(invariant): `LOD2_THRESHOLDS` differs from `LOD1_THRESHOLDS` only in normal limits: 2x the full-detail limit where LOD1 allows 1.5x.
pub const LOD2_THRESHOLDS: ParityThresholds = ParityThresholds {
    world_normal_error_mean_deg_max: 4.0,
    world_normal_error_p95_deg_max: 10.0,
    ..LOD1_THRESHOLDS
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ParityViewCheck {
    FlipMean,
    SilhouetteIou,
    AlbedoDeltaE00Mean,
    AlbedoDeltaE00P95,
    Ssim,
    WorldNormalErrorMean,
    WorldNormalErrorP95,
    NormalGreenChannel,
}

impl ParityViewCheck {
    pub const fn label(self) -> &'static str {
        match self {
            Self::FlipMean => "FLIP mean",
            Self::SilhouetteIou => "silhouette IoU",
            Self::AlbedoDeltaE00Mean => "albedo dE00 mean",
            Self::AlbedoDeltaE00P95 => "albedo dE00 p95",
            Self::Ssim => "SSIM",
            Self::WorldNormalErrorMean => "world normal error mean",
            Self::WorldNormalErrorP95 => "world normal error p95",
            Self::NormalGreenChannel => "inverted DirectX -Y green normal channel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParityViewFailure {
    pub check: ParityViewCheck,
    pub value: f64,
    pub limit: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParityFailedView {
    pub view: ParityCameraViewKind,
    pub failures: Vec<ParityViewFailure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParityReportDocument {
    #[serde(flatten)]
    pub report: ParityReport,
    pub gate_profile: ParityGateProfile,
    pub failed_views: Vec<ParityFailedView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParityReport {
    pub schema_version: String,
    pub asset_id: String,
    pub target: EngineTarget,
    pub comparison_mode: ParityComparisonMode,
    pub lighting_profile: String,
    pub view_count: u32,
    pub passed: bool,
    pub aggregate: ParityAggregateMetrics,
    pub thresholds: ParityThresholds,
    pub views: Vec<ParityViewMetrics>,
    pub failed_reasons: Vec<String>,
    pub duration_ms: f64,
    pub evaluated_at_iso: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CapturePassKind {
    Lit,
    Alpha,
    Albedo,
    Normal,
}

impl CapturePassKind {
    pub const ALL: [Self; 4] = [Self::Lit, Self::Alpha, Self::Albedo, Self::Normal];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CaptureCameraSpec {
    pub index: usize,
    pub view: ParityCameraViewKind,
    pub file_name: String,
    pub projection: String,
    pub direction: Vec3,
    pub up: Vec3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fov_deg: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapturedViewFrame {
    pub file_name: String,
    pub view: ParityCameraViewKind,
    pub data_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CaptureViewsResponse {
    pub width: u32,
    pub height: u32,
    pub asset_bounds: Box3Bounds,
    pub images_by_pass: BTreeMap<CapturePassKind, Vec<CapturedViewFrame>>,
}
