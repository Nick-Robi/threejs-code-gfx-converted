use std::collections::BTreeMap;

use t2a_types::{
    BakedMaterialIr, EncodedMaterialTextures, KhrMaterialExtensionsIr, MaterialAlphaMode,
    MaterialRendererPath,
};

pub fn make_unbaked_unlit_material(id: &str, name: &str) -> EncodedMaterialTextures {
    EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: id.to_string(),
            name: name.to_string(),
            source_material_type: "MeshBasicMaterial".to_string(),
            renderer_path: MaterialRendererPath::Unlit,
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: true,
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            metallic_factor: 0.0,
            roughness_factor: 1.0,
            emissive_factor: [0.0, 0.0, 0.0],
            extensions: KhrMaterialExtensionsIr { unlit: Some(true), ..Default::default() },
            channels: Vec::new(),
            uses_vertex_colors: true,
            uses_source_uv_transform: false,
            uses_world_space_shading: false,
            synthetic_ao_baked: false,
            diagnostics: Vec::new(),
        },
        textures_by_channel: BTreeMap::new(),
        max_emissive_channel: 0.0,
        emissive_strength: 1.0,
        coverage_ratio: 1.0,
        dispersion: None,
    }
}
