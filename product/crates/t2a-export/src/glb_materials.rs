use std::collections::{BTreeSet, HashMap};

use gltf_json as json;
use gltf_json::material::{
    AlphaCutoff, AlphaMode, EmissiveFactor, NormalTexture, OcclusionTexture, PbrBaseColorFactor,
    PbrMetallicRoughness, StrengthFactor,
};
use gltf_json::texture::{MagFilter, MinFilter, Sampler, WrappingMode};
use gltf_json::validation::{Checked, USize64};
use serde_json::value::RawValue;
use serde_json::{json as json_val, Map, Value};
use t2a_ir::sha256_hex;
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, EncodedMaterialTextures, MaterialAlphaMode,
    UNBAKEABLE_VIEW_DEPENDENT_UNFIT_CODE,
};

use crate::engine_scripts::allocate_unique_material_names;
use crate::glb_extensions::{build_material_extensions, tex_info};

pub struct MaterialBuildResult {
    pub material_indices: HashMap<String, json::Index<json::Material>>,
    pub baked_color_flags: HashMap<String, bool>,
    pub material_uses_vertex_colors: HashMap<String, bool>,
    pub material_uses_world_space: HashMap<String, bool>,
}

pub(crate) fn push_aligned_bytes(bin: &mut Vec<u8>, bytes: &[u8]) -> (usize, usize) {
    let pad = (4 - (bin.len() % 4)) % 4;
    bin.resize(bin.len() + pad, 0);
    let offset = bin.len();
    bin.extend_from_slice(bytes);
    (offset, bytes.len())
}

fn ensure_default_sampler(root: &mut json::Root) -> json::Index<Sampler> {
    if !root.samplers.is_empty() {
        return json::Index::new(0);
    }
    root.push(Sampler {
        mag_filter: Some(Checked::Valid(MagFilter::Linear)),
        min_filter: Some(Checked::Valid(MinFilter::LinearMipmapLinear)),
        name: Some("T2A_DefaultSampler".to_string()),
        wrap_s: Checked::Valid(WrappingMode::ClampToEdge),
        wrap_t: Checked::Valid(WrappingMode::ClampToEdge),
        extensions: None,
        extras: None,
    })
}

fn channel_is_srgb(kind: BakeChannelKind) -> bool {
    matches!(
        kind,
        BakeChannelKind::BaseColor
            | BakeChannelKind::Emissive
            | BakeChannelKind::Sheen
            | BakeChannelKind::Specular
            | BakeChannelKind::Unlit
    )
}

fn embed_png_texture(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    image_cache: &mut HashMap<(String, bool), json::Index<json::Texture>>,
    sampler_idx: json::Index<Sampler>,
    label: &str,
    is_srgb: bool,
    png_bytes: &[u8],
) -> json::Index<json::Texture> {
    // WHY(compat): Blender glTF import sets `colorspace_settings` per Image; never alias sRGB and Non-Color slots on identical PNG bytes.
    let key = (sha256_hex(png_bytes), is_srgb);
    if let Some(&existing) = image_cache.get(&key) {
        return existing;
    }
    let (offset, len) = push_aligned_bytes(bin, png_bytes);
    let bv_idx = root.push(json::buffer::View {
        buffer: json::Index::new(0),
        byte_length: USize64::from(len),
        byte_offset: Some(USize64::from(offset)),
        byte_stride: None,
        name: Some(format!("BV_{label}")),
        target: None,
        extensions: None,
        extras: None,
    });
    let img_idx = root.push(json::Image {
        buffer_view: Some(bv_idx),
        mime_type: Some(json::image::MimeType("image/png".to_string())),
        name: Some(label.to_string()),
        uri: None,
        extensions: None,
        extras: None,
    });
    let tex_idx = root.push(json::Texture {
        name: Some(format!("Tex_{label}")),
        sampler: Some(sampler_idx),
        source: img_idx,
        extensions: None,
        extras: None,
    });
    image_cache.insert(key, tex_idx);
    tex_idx
}

fn build_material_extras(mat: &BakedMaterialIr, synthetic_ao: bool) -> Option<Box<RawValue>> {
    let mut extras = Map::new();
    if matches!(
        mat.source_material_type.as_str(),
        "LineBasicMaterial" | "LineDashedMaterial" | "PointsMaterial"
    ) {
        extras.insert("three2assetPrimitiveProxy".to_string(), Value::Bool(true));
    }
    if synthetic_ao {
        extras.insert("three2assetSyntheticAo".to_string(), Value::Bool(true));
    }
    // WHY(compat): gltfpack `-ke` and Blender `export_extras` keep material extras but drop unknown extensions, so rim data lives here.
    if let Some(rim) = mat.extensions.view_dependent_rim.as_ref().filter(|r| r.is_renderable()) {
        extras.insert(
            "three2assetViewRim".to_string(),
            json_val!({
                "model": "fresnel-additive",
                "color": rim.color,
                "strength": rim.strength,
                "power": rim.power,
                "colorSpace": rim.color_space,
                "backface": rim.backface,
                "toneMapped": rim.tone_mapped,
                "fitRmse": rim.fit_rmse,
            }),
        );
    }
    if mat.extensions.tone_mapped == Some(false) {
        extras.insert("three2assetToneMapped".to_string(), Value::Bool(false));
    }
    if let Some(diag) = mat.diagnostics.iter().find(|d| d.code == UNBAKEABLE_VIEW_DEPENDENT_UNFIT_CODE) {
        extras.insert(
            "three2assetUnbakeableViewDependent".to_string(),
            Value::String(diag.message.clone()),
        );
    }
    if extras.is_empty() {
        return None;
    }
    RawValue::from_string(Value::Object(extras).to_string()).ok()
}

pub fn append_materials(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    materials: &[EncodedMaterialTextures],
    extensions_used: &mut BTreeSet<String>,
) -> MaterialBuildResult {
    let mut image_cache = HashMap::new();
    let mut material_indices = HashMap::with_capacity(materials.len());
    let mut baked_color_flags = HashMap::with_capacity(materials.len());
    let mut material_uses_vertex_colors = HashMap::with_capacity(materials.len());
    let mut material_uses_world_space = HashMap::with_capacity(materials.len());

    let needs_sampler = materials.iter().any(|m| !m.textures_by_channel.is_empty());
    let sampler_idx = if needs_sampler {
        Some(ensure_default_sampler(root))
    } else {
        None
    };

    let unique_names = allocate_unique_material_names(
        materials.iter().map(|m| m.material_ir.name.as_str()),
    );

    for (encoded, unique_name) in materials.iter().zip(unique_names.iter()) {
        let mat = &encoded.material_ir;
        let mut channel_textures = HashMap::new();
        if let Some(s_idx) = sampler_idx {
            for (kind, png_bytes) in &encoded.textures_by_channel {
                if png_bytes.is_empty() || *kind == BakeChannelKind::Coverage {
                    continue;
                }
                let label = format!("{unique_name}_{kind:?}");
                let t_idx = embed_png_texture(
                    root,
                    bin,
                    &mut image_cache,
                    s_idx,
                    &label,
                    channel_is_srgb(*kind),
                    png_bytes,
                );
                channel_textures.insert(*kind, t_idx);
            }
        }

        let base_tex = channel_textures
            .get(&BakeChannelKind::BaseColor)
            .or_else(|| channel_textures.get(&BakeChannelKind::Unlit))
            .copied();
        let orm_tex = channel_textures.get(&BakeChannelKind::Orm).copied();
        let ao_tex = channel_textures
            .get(&BakeChannelKind::Ao)
            .copied()
            .or(orm_tex);
        let normal_tex = channel_textures.get(&BakeChannelKind::Normal).copied();
        let emissive_tex = channel_textures.get(&BakeChannelKind::Emissive).copied();

        let pbr = PbrMetallicRoughness {
            base_color_factor: PbrBaseColorFactor(if base_tex.is_some() {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                mat.base_color_factor
            }),
            base_color_texture: base_tex.map(tex_info),
            metallic_factor: StrengthFactor(if orm_tex.is_some() {
                1.0
            } else {
                mat.metallic_factor.clamp(0.0, 1.0)
            }),
            roughness_factor: StrengthFactor(if orm_tex.is_some() {
                1.0
            } else {
                mat.roughness_factor.clamp(0.0, 1.0)
            }),
            metallic_roughness_texture: orm_tex.map(tex_info),
            extensions: None,
            extras: None,
        };

        let (alpha_mode, alpha_cutoff) = match mat.alpha_mode {
            MaterialAlphaMode::Opaque => (Checked::Valid(AlphaMode::Opaque), None),
            MaterialAlphaMode::Mask => (
                Checked::Valid(AlphaMode::Mask),
                Some(AlphaCutoff(mat.alpha_cutoff.clamp(0.0, 1.0))),
            ),
            MaterialAlphaMode::Blend => (Checked::Valid(AlphaMode::Blend), None),
        };

        let extensions = build_material_extensions(encoded, &channel_textures, extensions_used);

        let extras = build_material_extras(mat, ao_tex.is_some() && mat.synthetic_ao_baked);

        let g_mat = json::Material {
            alpha_cutoff,
            alpha_mode,
            double_sided: mat.double_sided,
            // WHY(compat): Unique sanitized `unique_name` material names match Unity/UE5/Roblox packers and R3F lookup.
            name: Some(unique_name.clone()),
            pbr_metallic_roughness: pbr,
            normal_texture: normal_tex.map(|index| NormalTexture {
                index,
                scale: 1.0,
                tex_coord: 0,
                extensions: None,
                extras: None,
            }),
            occlusion_texture: ao_tex.map(|index| OcclusionTexture {
                index,
                strength: StrengthFactor(1.0),
                tex_coord: 0,
                extensions: None,
                extras: None,
            }),
            emissive_texture: emissive_tex.map(tex_info),
            emissive_factor: EmissiveFactor(if emissive_tex.is_some() {
                [1.0, 1.0, 1.0]
            } else {
                mat.emissive_factor
            }),
            extensions,
            extras,
        };

        let mat_idx = root.push(g_mat);
        material_indices.insert(mat.id.clone(), mat_idx);
        baked_color_flags.insert(mat.id.clone(), base_tex.is_some());
        material_uses_vertex_colors.insert(mat.id.clone(), mat.uses_vertex_colors);
        material_uses_world_space.insert(mat.id.clone(), mat.uses_world_space_shading);
    }

    MaterialBuildResult {
        material_indices,
        baked_color_flags,
        material_uses_vertex_colors,
        material_uses_world_space,
    }
}
