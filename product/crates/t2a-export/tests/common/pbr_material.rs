use std::collections::BTreeMap;

use t2a_types::{
    BakeChannelKind, BakedMaterialIr, EncodedMaterialTextures, KhrMaterialExtensionsIr,
    MaterialAlphaMode, MaterialRendererPath,
};

use super::png::encode_solid_png;

pub fn make_baked_pbr_material(id: &str, name: &str, full_khr: bool) -> EncodedMaterialTextures {
    let mut textures = BTreeMap::new();
    textures.insert(BakeChannelKind::BaseColor, encode_solid_png(16, 16, [210, 120, 60, 255]));
    textures.insert(BakeChannelKind::Normal, encode_solid_png(16, 16, [128, 128, 255, 255]));
    textures.insert(BakeChannelKind::Orm, encode_solid_png(16, 16, [230, 100, 40, 255]));
    if full_khr {
        textures.insert(BakeChannelKind::Emissive, encode_solid_png(16, 16, [255, 180, 64, 255]));
        textures.insert(BakeChannelKind::Specular, encode_solid_png(16, 16, [200, 200, 200, 255]));
        textures.insert(BakeChannelKind::Sheen, encode_solid_png(16, 16, [180, 160, 220, 255]));
        textures.insert(BakeChannelKind::Anisotropy, encode_solid_png(16, 16, [255, 128, 200, 255]));
    }
    let extensions = if full_khr {
        KhrMaterialExtensionsIr {
            unlit: None,
            emissive_strength: Some(3.5),
            ior: Some(1.33),
            transmission_factor: Some(0.65),
            thickness_factor: Some(0.4),
            attenuation_distance: Some(2.0),
            attenuation_color: Some([0.8, 0.9, 1.0]),
            clearcoat_factor: Some(0.9),
            clearcoat_roughness_factor: Some(0.15),
            specular_factor: Some(0.85),
            specular_color_factor: Some([0.95, 0.95, 1.0]),
            ..Default::default()
        }
    } else {
        KhrMaterialExtensionsIr::default()
    };

    EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: id.to_string(),
            name: name.to_string(),
            source_material_type: "MeshPhysicalMaterial".to_string(),
            renderer_path: MaterialRendererPath::WebgpuTsl,
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_factor: [0.5, 0.25, 0.1, 1.0],
            metallic_factor: 0.3,
            roughness_factor: 0.7,
            emissive_factor: [0.0, 0.0, 0.0],
            extensions,
            channels: Vec::new(),
            uses_vertex_colors: true,
            uses_source_uv_transform: false,
            uses_world_space_shading: false,
            synthetic_ao_baked: false,
            diagnostics: Vec::new(),
        },
        textures_by_channel: textures,
        max_emissive_channel: if full_khr { 3.5 } else { 0.0 },
        emissive_strength: if full_khr { 3.5 } else { 1.0 },
        coverage_ratio: 1.0,
        dispersion: if full_khr { Some(0.05) } else { None },
    }
}
