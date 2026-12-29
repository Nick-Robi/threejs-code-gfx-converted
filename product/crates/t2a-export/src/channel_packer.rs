use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use t2a_types::{
    BakeChannelKind, ConditionedSubmeshData, EncodedMaterialTextures, T2aError, T2aResult,
};

use crate::engine_scripts::{
    allocate_unique_material_names, write_ue5_interchange_script, write_unity_import_postprocessor,
};
pub use crate::pixel_ops::{
    downscale_rgba_box_max_res, encode_optimized_png_bytes, extract_grayscale_channel,
    flip_normal_green_dx, pack_ue5_orm_image, pack_unity_hdrp_mask_map,
    pack_unity_urp_metallic_smoothness, resize_rgba_box,
};
use crate::pixel_ops::{extract_emissive_luma_mask, linear_to_srgb_u8, solid_rgba, unit_to_u8};

pub const ROBLOX_DEFAULT_MAX_RES: u32 = 1024;
const UV_EPS: f32 = 1e-4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ue5PackedTextures {
    pub materials: BTreeMap<String, BTreeMap<String, String>>,
    pub import_script: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityPackedTextures {
    pub materials: BTreeMap<String, BTreeMap<String, String>>,
    pub postprocessor_script: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobloxMaterialPacked {
    pub color_map: String,
    pub normal_map: String,
    pub roughness_map: String,
    pub metalness_map: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive_mask: Option<String>,
    pub resolution: [u32; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UvBoundsReport {
    pub valid: bool,
    pub total_uv_count: usize,
    pub out_of_bounds_count: usize,
    pub min_uv: [f32; 2],
    pub max_uv: [f32; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobloxPackedTextures {
    pub materials: BTreeMap<String, RobloxMaterialPacked>,
    pub max_res: u32,
    pub uv_bounds: UvBoundsReport,
}

fn decode_png_rgba(bytes: &[u8]) -> T2aResult<RgbaImage> {
    image::load_from_memory(bytes)
        .map(|img| img.to_rgba8())
        .map_err(|err| T2aError::Export(format!("failed to decode PNG texture: {err}")))
}

fn save_png(img: &RgbaImage, path: &Path) -> T2aResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = encode_optimized_png_bytes(img)?;
    fs::write(path, bytes)
        .map_err(|err| T2aError::Export(format!("failed to save PNG '{}': {err}", path.display())))
}

struct DecodedMaterialChannels {
    base_color: RgbaImage,
    normal_gl: RgbaImage,
    orm: RgbaImage,
    ao: RgbaImage,
    emissive: Option<RgbaImage>,
}

fn decode_material_channels(encoded: &EncodedMaterialTextures) -> T2aResult<DecodedMaterialChannels> {
    let mat = &encoded.material_ir;
    let load_opt = |kind: BakeChannelKind| -> T2aResult<Option<RgbaImage>> {
        match encoded.textures_by_channel.get(&kind) {
            Some(bytes) if !bytes.is_empty() => Ok(Some(decode_png_rgba(bytes)?)),
            _ => Ok(None),
        }
    };
    let bc_raw = match load_opt(BakeChannelKind::BaseColor)? {
        Some(img) => Some(img),
        None => load_opt(BakeChannelKind::Unlit)?,
    };
    let nrm_raw = load_opt(BakeChannelKind::Normal)?;
    let orm_raw = load_opt(BakeChannelKind::Orm)?;
    let ao_raw = load_opt(BakeChannelKind::Ao)?;
    let em_raw = load_opt(BakeChannelKind::Emissive)?;

    let (mut w, mut h, mut found) = (64u32, 64u32, false);
    for img in [&bc_raw, &nrm_raw, &orm_raw, &ao_raw, &em_raw]
        .into_iter()
        .flatten()
    {
        let (iw, ih) = img.dimensions();
        if !found {
            (w, h, found) = (iw, ih, true);
        } else {
            w = w.max(iw);
            h = h.max(ih);
        }
    }

    let base_color = match bc_raw {
        Some(img) => resize_rgba_box(&img, w, h, false),
        None => solid_rgba(w, h, [
            linear_to_srgb_u8(mat.base_color_factor[0]),
            linear_to_srgb_u8(mat.base_color_factor[1]),
            linear_to_srgb_u8(mat.base_color_factor[2]),
            unit_to_u8(mat.base_color_factor[3]),
        ]),
    };
    let normal_gl = match nrm_raw {
        Some(img) => resize_rgba_box(&img, w, h, true),
        None => solid_rgba(w, h, [128, 128, 255, 255]),
    };
    let orm = match orm_raw {
        Some(img) => resize_rgba_box(&img, w, h, false),
        None => solid_rgba(w, h, [255, unit_to_u8(mat.roughness_factor), unit_to_u8(mat.metallic_factor), 255]),
    };
    let ao = match ao_raw {
        Some(img) => resize_rgba_box(&img, w, h, false),
        None => extract_grayscale_channel(&orm, 0),
    };
    let has_em = mat.emissive_factor.iter().any(|c| *c > 1e-4);
    let emissive = match em_raw {
        Some(img) => Some(resize_rgba_box(&img, w, h, false)),
        None if has_em => Some(solid_rgba(w, h, [
            linear_to_srgb_u8(mat.emissive_factor[0]),
            linear_to_srgb_u8(mat.emissive_factor[1]),
            linear_to_srgb_u8(mat.emissive_factor[2]),
            255,
        ])),
        None => None,
    };

    Ok(DecodedMaterialChannels { base_color, normal_gl, orm, ao, emissive })
}

pub fn verify_roblox_uv0_bounds(submeshes: &[ConditionedSubmeshData]) -> T2aResult<UvBoundsReport> {
    let (mut min_uv, mut max_uv) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    let (mut total, mut oob) = (0usize, 0usize);
    for sub in submeshes {
        for &[u, v] in sub.bake_uvs.as_chunks::<2>().0 {
            total += 1;
            if !u.is_finite() || !v.is_finite() {
                return Err(T2aError::Validation(format!(
                    "submesh '{}' contains non-finite TEXCOORD_0 UV",
                    sub.id
                )));
            }
            min_uv = [min_uv[0].min(u), min_uv[1].min(v)];
            max_uv = [max_uv[0].max(u), max_uv[1].max(v)];
            if u < -UV_EPS || u > 1.0 + UV_EPS || v < -UV_EPS || v > 1.0 + UV_EPS {
                oob += 1;
            }
        }
    }
    if total == 0 {
        (min_uv, max_uv) = ([0.0, 0.0], [0.0, 0.0]);
    }
    Ok(UvBoundsReport { valid: total > 0 && oob == 0, total_uv_count: total, out_of_bounds_count: oob, min_uv, max_uv })
}

pub fn pack_ue5_textures(
    materials: &[EncodedMaterialTextures],
    out_dir: &Path,
) -> T2aResult<Ue5PackedTextures> {
    let tex_dir = out_dir.join("textures");
    fs::create_dir_all(&tex_dir)?;
    let stems = allocate_unique_material_names(materials.iter().map(|m| m.material_ir.name.as_str()));
    let paired: Vec<(&EncodedMaterialTextures, String)> = materials.iter().zip(stems).collect();

    let entries = paired
        .par_iter()
        .map(|(encoded, name)| -> T2aResult<(String, BTreeMap<String, String>)> {
            let ch = decode_material_channels(encoded)?;
            let stem = format!("T_{name}");
            let (bc_f, nrm_f, orm_f) = (
                format!("{stem}_BaseColor.png"),
                format!("{stem}_Normal_DX.png"),
                format!("{stem}_ORM.png"),
            );
            save_png(&ch.base_color, &tex_dir.join(&bc_f))?;
            save_png(&flip_normal_green_dx(&ch.normal_gl), &tex_dir.join(&nrm_f))?;
            save_png(&pack_ue5_orm_image(&ch.ao, &ch.orm), &tex_dir.join(&orm_f))?;
            let mut slots = BTreeMap::new();
            slots.insert("base_color".to_string(), format!("textures/{bc_f}"));
            slots.insert("normal_dx".to_string(), format!("textures/{nrm_f}"));
            slots.insert("orm".to_string(), format!("textures/{orm_f}"));
            if let Some(em) = &ch.emissive {
                let em_f = format!("{stem}_Emissive.png");
                save_png(em, &tex_dir.join(&em_f))?;
                slots.insert("emissive".to_string(), format!("textures/{em_f}"));
            }
            Ok((name.clone(), slots))
        })
        .collect::<T2aResult<Vec<_>>>()?;

    let manifest: BTreeMap<String, BTreeMap<String, String>> = entries.into_iter().collect();
    let import_script = write_ue5_interchange_script(out_dir, &manifest)?;
    Ok(Ue5PackedTextures { materials: manifest, import_script })
}

pub fn pack_unity_textures(
    materials: &[EncodedMaterialTextures],
    out_dir: &Path,
) -> T2aResult<UnityPackedTextures> {
    let tex_dir = out_dir.join("textures");
    fs::create_dir_all(&tex_dir)?;
    let stems = allocate_unique_material_names(materials.iter().map(|m| m.material_ir.name.as_str()));
    let paired: Vec<(&EncodedMaterialTextures, String)> = materials.iter().zip(stems).collect();

    let entries = paired
        .par_iter()
        .map(|(encoded, name)| -> T2aResult<(String, BTreeMap<String, String>)> {
            let ch = decode_material_channels(encoded)?;
            let stem = format!("T_{name}");
            let (base_f, nrm_f, ms_f, ao_f, mask_f) = (
                format!("{stem}_BaseMap.png"),
                format!("{stem}_Normal_GL.png"),
                format!("{stem}_MetallicSmoothness.png"),
                format!("{stem}_AO.png"),
                format!("{stem}_MaskMap.png"),
            );
            save_png(&ch.base_color, &tex_dir.join(&base_f))?;
            save_png(&ch.normal_gl, &tex_dir.join(&nrm_f))?;
            save_png(&pack_unity_urp_metallic_smoothness(&ch.orm), &tex_dir.join(&ms_f))?;
            save_png(&ch.ao, &tex_dir.join(&ao_f))?;
            save_png(&pack_unity_hdrp_mask_map(&ch.ao, &ch.orm), &tex_dir.join(&mask_f))?;
            let mut slots = BTreeMap::new();
            slots.insert("base_map".to_string(), format!("textures/{base_f}"));
            slots.insert("normal_gl".to_string(), format!("textures/{nrm_f}"));
            slots.insert("urp_metallic_smoothness".to_string(), format!("textures/{ms_f}"));
            slots.insert("urp_ao".to_string(), format!("textures/{ao_f}"));
            slots.insert("hdrp_mask_map".to_string(), format!("textures/{mask_f}"));
            if let Some(em) = &ch.emissive {
                let em_f = format!("{stem}_Emissive.png");
                save_png(em, &tex_dir.join(&em_f))?;
                slots.insert("emissive".to_string(), format!("textures/{em_f}"));
            }
            Ok((name.clone(), slots))
        })
        .collect::<T2aResult<Vec<_>>>()?;

    let manifest: BTreeMap<String, BTreeMap<String, String>> = entries.into_iter().collect();
    let postprocessor_script = write_unity_import_postprocessor(out_dir)?;
    Ok(UnityPackedTextures { materials: manifest, postprocessor_script })
}

fn roblox_maps(ch: &DecodedMaterialChannels, cap: u32) -> [RgbaImage; 4] {
    let normal = downscale_rgba_box_max_res(&ch.normal_gl, cap, true);
    let color = crate::pixel_ops::resize_rgba_box_srgb(&ch.base_color, normal.width(), normal.height());
    let rough = downscale_rgba_box_max_res(&extract_grayscale_channel(&ch.orm, 1), cap, false);
    let metal = downscale_rgba_box_max_res(&extract_grayscale_channel(&ch.orm, 2), cap, false);
    [color, normal, rough, metal]
}

pub fn pack_roblox_textures(
    materials: &[EncodedMaterialTextures],
    submeshes: &[ConditionedSubmeshData],
    out_dir: &Path,
    max_res: u32,
) -> T2aResult<RobloxPackedTextures> {
    let uv_bounds = verify_roblox_uv0_bounds(submeshes)?;
    if !uv_bounds.valid {
        return Err(T2aError::Validation(format!(
            "Roblox TEXCOORD_0 bounds check failed: {}/{} UVs outside [0, 1]",
            uv_bounds.out_of_bounds_count, uv_bounds.total_uv_count
        )));
    }
    let cap = max_res.clamp(1, ROBLOX_DEFAULT_MAX_RES);
    let tex_dir = out_dir.join("textures");
    fs::create_dir_all(&tex_dir)?;
    let stems = allocate_unique_material_names(materials.iter().map(|m| m.material_ir.name.as_str()));
    let paired: Vec<(&EncodedMaterialTextures, String)> = materials.iter().zip(stems).collect();

    let entries = paired
        .par_iter()
        .map(|(encoded, name)| -> T2aResult<(String, RobloxMaterialPacked)> {
            let ch = decode_material_channels(encoded)?;
            let [color, normal, rough, metal] = roblox_maps(&ch, cap);
            let (c_f, n_f, r_f, m_f) = (
                format!("{name}_ColorMap.png"),
                format!("{name}_NormalMap.png"),
                format!("{name}_RoughnessMap.png"),
                format!("{name}_MetalnessMap.png"),
            );
            save_png(&color, &tex_dir.join(&c_f))?;
            save_png(&normal, &tex_dir.join(&n_f))?;
            save_png(&rough, &tex_dir.join(&r_f))?;
            save_png(&metal, &tex_dir.join(&m_f))?;
            let emissive_mask = if let Some(em) = &ch.emissive {
                let em_down = downscale_rgba_box_max_res(&extract_emissive_luma_mask(em), cap, false);
                let em_f = format!("{name}_EmissiveMask.png");
                save_png(&em_down, &tex_dir.join(&em_f))?;
                Some(format!("textures/{em_f}"))
            } else {
                None
            };
            let (rw, rh) = color.dimensions();
            Ok((
                name.clone(),
                RobloxMaterialPacked {
                    color_map: format!("textures/{c_f}"),
                    normal_map: format!("textures/{n_f}"),
                    roughness_map: format!("textures/{r_f}"),
                    metalness_map: format!("textures/{m_f}"),
                    emissive_mask,
                    resolution: [rw, rh],
                },
            ))
        })
        .collect::<T2aResult<Vec<_>>>()?;

    Ok(RobloxPackedTextures {
        materials: entries.into_iter().collect(),
        max_res: cap,
        uv_bounds,
    })
}

#[test]
fn audit_roblox_color_preserves_linear_light() {
    let striped = RgbaImage::from_fn(2, 1, |x, _| image::Rgba([(255 * x) as u8; 4]));
    let channels = DecodedMaterialChannels {
        base_color: striped.clone(),
        normal_gl: solid_rgba(2, 1, [128, 128, 255, 255]),
        orm: striped.clone(),
        ao: striped.clone(),
        emissive: None,
    };
    assert_eq!(roblox_maps(&channels, 2)[0], striped);
    let [color, normal, rough, metal] = roblox_maps(&channels, 1);
    assert_eq!(normal.get_pixel(0, 0).0, [128, 128, 255, 255]);
    assert_eq!(rough.get_pixel(0, 0).0, [128, 128, 128, 255]);
    assert_eq!(metal, rough);
    assert_eq!(color.get_pixel(0, 0).0, [188, 188, 188, 128]);
}
