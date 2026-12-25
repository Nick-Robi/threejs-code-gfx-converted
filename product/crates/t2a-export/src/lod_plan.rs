use serde::Serialize;

use crate::glb_image_opt::GlbImageBudget;

pub const LOD_MIN_SOURCE_TRIANGLES: u32 = 2_500;
pub const LOD_MAX_RELAXED_ERROR: f32 = 0.032;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LodLevelSpec {
    pub level: u32,
    pub file_name: &'static str,
    pub target_ratio: f32,
    pub max_error: f32,
    pub image_budget: GlbImageBudget,
}

pub const fn lod_image_budget(color_and_normal_max: u32) -> GlbImageBudget {
    let data_max = color_and_normal_max / 2;
    GlbImageBudget {
        base_color_max: color_and_normal_max,
        normal_max: color_and_normal_max,
        orm_max: data_max,
        emissive_max: data_max,
        extra_max: data_max,
        min_dim: data_max,
        fold_near_constant_tol: 2,
    }
}

pub const LOD_LEVEL_SPECS: [LodLevelSpec; 2] = [
    LodLevelSpec {
        level: 1,
        file_name: "asset_lod1.glb",
        target_ratio: 0.50,
        max_error: 0.004,
        image_budget: lod_image_budget(1024),
    },
    LodLevelSpec {
        level: 2,
        file_name: "asset_lod2.glb",
        target_ratio: 0.25,
        max_error: 0.004,
        image_budget: lod_image_budget(512),
    },
];

pub fn qualifies_for_lods(total_triangles: u32) -> bool {
    total_triangles >= LOD_MIN_SOURCE_TRIANGLES
}
