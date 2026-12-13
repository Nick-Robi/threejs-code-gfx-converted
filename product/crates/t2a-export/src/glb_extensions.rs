use std::collections::{BTreeSet, HashMap};

use gltf_json as json;
use gltf_json::extensions::material::{
    AttenuationColor, AttenuationDistance, EmissiveStrength, EmissiveStrengthFactor,
    IndexOfRefraction, Ior, Material as MaterialExt, Specular, SpecularColorFactor, SpecularFactor,
    ThicknessFactor, Transmission, TransmissionFactor, Unlit, Volume,
};
use gltf_json::texture::Info as TextureInfo;
use serde_json::{json as json_val, Map, Value};
use t2a_types::{BakeChannelKind, EncodedMaterialTextures, MaterialRendererPath};

pub(crate) fn tex_info(index: json::Index<json::Texture>) -> TextureInfo {
    TextureInfo {
        index,
        tex_coord: 0,
        extensions: None,
        extras: None,
    }
}

fn tex_info_json(index: json::Index<json::Texture>) -> Value {
    json_val!({ "index": index.value(), "texCoord": 0 })
}

pub(crate) fn build_material_extensions(
    encoded: &EncodedMaterialTextures,
    channel_textures: &HashMap<BakeChannelKind, json::Index<json::Texture>>,
    extensions_used: &mut BTreeSet<String>,
) -> Option<MaterialExt> {
    let mat = &encoded.material_ir;
    let ext_ir = &mat.extensions;
    let mut ext = MaterialExt::default();
    let mut any_ext = false;

    if ext_ir.unlit == Some(true) || mat.renderer_path == MaterialRendererPath::Unlit {
        ext.unlit = Some(Unlit {});
        extensions_used.insert("KHR_materials_unlit".to_string());
        any_ext = true;
    }

    let em_strength = ext_ir.emissive_strength.unwrap_or(encoded.emissive_strength);
    if em_strength.is_finite() && em_strength > 1.0 + 1e-4 {
        ext.emissive_strength = Some(EmissiveStrength {
            emissive_strength: EmissiveStrengthFactor(em_strength),
        });
        extensions_used.insert("KHR_materials_emissive_strength".to_string());
        any_ext = true;
    }

    if let Some(ior) = ext_ir.ior {
        if ior.is_finite() && ior > 0.0 && (ior - 1.5).abs() > 1e-4 {
            ext.ior = Some(Ior {
                ior: IndexOfRefraction(ior),
                extras: None,
            });
            extensions_used.insert("KHR_materials_ior".to_string());
            any_ext = true;
        }
    }

    let trans_tex = channel_textures.get(&BakeChannelKind::Transmission).copied();
    let trans_factor = ext_ir.transmission_factor.unwrap_or(0.0);
    if trans_tex.is_some() || (trans_factor.is_finite() && trans_factor > 1e-4) {
        ext.transmission = Some(Transmission {
            transmission_factor: TransmissionFactor(if trans_tex.is_some() {
                1.0
            } else {
                trans_factor.clamp(0.0, 1.0)
            }),
            transmission_texture: trans_tex.map(tex_info),
            extras: None,
        });
        extensions_used.insert("KHR_materials_transmission".to_string());
        any_ext = true;
    }

    let has_volume = ext_ir.thickness_factor.is_some_and(|v| v > 1e-4)
        || ext_ir.attenuation_distance.is_some_and(|v| v.is_finite() && v > 0.0)
        || ext_ir.attenuation_color.is_some();
    if has_volume {
        let thickness = ext_ir.thickness_factor.unwrap_or(0.0).max(0.0);
        let atten_color = ext_ir.attenuation_color.unwrap_or([1.0, 1.0, 1.0]);
        if let Some(dist) = ext_ir.attenuation_distance.filter(|v| v.is_finite() && *v > 0.0) {
            ext.volume = Some(Volume {
                thickness_factor: ThicknessFactor(thickness),
                thickness_texture: trans_tex.map(tex_info),
                attenuation_distance: AttenuationDistance(dist),
                attenuation_color: AttenuationColor(atten_color),
                extras: None,
            });
        } else {
            // WHY(spec): glTF KHR_materials_volume defaults attenuationDistance to +Inf by omission; finite JSON cannot encode infinity.
            let mut obj = Map::new();
            obj.insert("thicknessFactor".to_string(), json_val!(thickness));
            if let Some(idx) = trans_tex {
                obj.insert("thicknessTexture".to_string(), tex_info_json(idx));
            }
            obj.insert("attenuationColor".to_string(), json_val!(atten_color));
            ext.others
                .insert("KHR_materials_volume".to_string(), Value::Object(obj));
        }
        extensions_used.insert("KHR_materials_volume".to_string());
        any_ext = true;
    }

    let spec_tex = channel_textures.get(&BakeChannelKind::Specular).copied();
    if spec_tex.is_some()
        || ext_ir.specular_factor.is_some()
        || ext_ir.specular_color_factor.is_some()
    {
        let spec_factor = if spec_tex.is_some() {
            1.0
        } else {
            ext_ir.specular_factor.unwrap_or(1.0).clamp(0.0, 1.0)
        };
        let spec_color = if spec_tex.is_some() {
            [1.0, 1.0, 1.0]
        } else {
            ext_ir
                .specular_color_factor
                .unwrap_or([1.0, 1.0, 1.0])
                .map(|c| c.max(0.0))
        };
        ext.specular = Some(Specular {
            specular_factor: SpecularFactor(spec_factor),
            specular_texture: spec_tex.map(tex_info),
            specular_color_factor: SpecularColorFactor(spec_color),
            specular_color_texture: spec_tex.map(tex_info),
            extras: None,
        });
        extensions_used.insert("KHR_materials_specular".to_string());
        any_ext = true;
    }

    let cc_tex = channel_textures.get(&BakeChannelKind::Clearcoat).copied();
    let cc_norm = channel_textures.get(&BakeChannelKind::ClearcoatNormal).copied();
    let cc_factor = ext_ir.clearcoat_factor.unwrap_or(0.0);
    if cc_tex.is_some() || cc_norm.is_some() || (cc_factor.is_finite() && cc_factor > 1e-4) {
        let mut obj = Map::new();
        obj.insert(
            "clearcoatFactor".to_string(),
            json_val!(if cc_tex.is_some() { 1.0 } else { cc_factor.clamp(0.0, 1.0) }),
        );
        if cc_tex.is_some() {
            obj.insert("clearcoatRoughnessFactor".to_string(), json_val!(1.0));
        } else if let Some(rough) = ext_ir.clearcoat_roughness_factor {
            obj.insert("clearcoatRoughnessFactor".to_string(), json_val!(rough.clamp(0.0, 1.0)));
        }
        if let Some(idx) = cc_tex {
            obj.insert("clearcoatTexture".to_string(), tex_info_json(idx));
            obj.insert("clearcoatRoughnessTexture".to_string(), tex_info_json(idx));
        }
        if let Some(idx) = cc_norm {
            obj.insert("clearcoatNormalTexture".to_string(), tex_info_json(idx));
        }
        ext.others.insert("KHR_materials_clearcoat".to_string(), Value::Object(obj));
        extensions_used.insert("KHR_materials_clearcoat".to_string());
        any_ext = true;
    }

    if let Some(disp) = encoded.dispersion.filter(|v| v.is_finite() && *v > 1e-4) {
        ext.others.insert("KHR_materials_dispersion".to_string(), json_val!({ "dispersion": disp }));
        extensions_used.insert("KHR_materials_dispersion".to_string());
        any_ext = true;
    }

    let sheen_tex = channel_textures.get(&BakeChannelKind::Sheen).copied();
    if sheen_tex.is_some() || ext_ir.sheen_color_factor.is_some() || ext_ir.sheen_roughness_factor.is_some() {
        let mut obj = Map::new();
        if sheen_tex.is_some() {
            obj.insert("sheenColorFactor".to_string(), json_val!([1.0, 1.0, 1.0]));
        } else if let Some(c) = ext_ir.sheen_color_factor {
            obj.insert("sheenColorFactor".to_string(), json_val!(c.map(|v| v.clamp(0.0, 1.0))));
        }
        if sheen_tex.is_some() {
            obj.insert("sheenRoughnessFactor".to_string(), json_val!(1.0));
        } else if let Some(r) = ext_ir.sheen_roughness_factor {
            obj.insert("sheenRoughnessFactor".to_string(), json_val!(r.clamp(0.0, 1.0)));
        }
        if let Some(idx) = sheen_tex {
            obj.insert("sheenColorTexture".to_string(), tex_info_json(idx));
            obj.insert("sheenRoughnessTexture".to_string(), tex_info_json(idx));
        }
        ext.others.insert("KHR_materials_sheen".to_string(), Value::Object(obj));
        extensions_used.insert("KHR_materials_sheen".to_string());
        any_ext = true;
    }

    let irid_tex = channel_textures.get(&BakeChannelKind::Iridescence).copied();
    if irid_tex.is_some() || ext_ir.iridescence_factor.is_some_and(|v| v > 1e-4) {
        let mut obj = Map::new();
        let irid_factor = if irid_tex.is_some() {
            1.0
        } else {
            ext_ir.iridescence_factor.unwrap_or(1.0).clamp(0.0, 1.0)
        };
        obj.insert("iridescenceFactor".to_string(), json_val!(irid_factor));
        if let Some(ior) = ext_ir.iridescence_ior {
            obj.insert("iridescenceIor".to_string(), json_val!(ior));
        }
        if let Some(t_min) = ext_ir.iridescence_thickness_minimum.filter(|v| v.is_finite() && *v >= 0.0) {
            obj.insert("iridescenceThicknessMinimum".to_string(), json_val!(t_min));
        }
        if let Some(t_max) = ext_ir.iridescence_thickness_maximum.filter(|v| v.is_finite() && *v >= 0.0) {
            obj.insert("iridescenceThicknessMaximum".to_string(), json_val!(t_max));
        }
        if let Some(idx) = irid_tex {
            obj.insert("iridescenceTexture".to_string(), tex_info_json(idx));
            obj.insert("iridescenceThicknessTexture".to_string(), tex_info_json(idx));
        }
        ext.others.insert("KHR_materials_iridescence".to_string(), Value::Object(obj));
        extensions_used.insert("KHR_materials_iridescence".to_string());
        any_ext = true;
    }

    let aniso_tex = channel_textures.get(&BakeChannelKind::Anisotropy).copied();
    if aniso_tex.is_some() || ext_ir.anisotropy_strength.is_some_and(|v| v > 1e-4) {
        let mut obj = Map::new();
        let aniso_strength = if aniso_tex.is_some() {
            1.0
        } else {
            ext_ir.anisotropy_strength.unwrap_or(0.0).clamp(0.0, 1.0)
        };
        obj.insert("anisotropyStrength".to_string(), json_val!(aniso_strength));
        // WHY(spec): glTF KHR_materials_anisotropy anisotropyTexture already encodes rotation in tangent space; omit anisotropyRotation.
        if aniso_tex.is_none() {
            if let Some(rot) = ext_ir.anisotropy_rotation {
                obj.insert("anisotropyRotation".to_string(), json_val!(rot));
            }
        }
        if let Some(idx) = aniso_tex {
            obj.insert("anisotropyTexture".to_string(), tex_info_json(idx));
        }
        ext.others.insert("KHR_materials_anisotropy".to_string(), Value::Object(obj));
        extensions_used.insert("KHR_materials_anisotropy".to_string());
        any_ext = true;
    }

    if any_ext { Some(ext) } else { None }
}
