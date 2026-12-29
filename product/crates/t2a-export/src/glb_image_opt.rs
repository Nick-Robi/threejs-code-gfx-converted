use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use gltf::binary::{Glb, Header};
use image::ImageFormat;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use t2a_types::{EngineTarget, T2aError, T2aResult};

use crate::glb_image_roles::{collect_image_roles, resolve_target_dim};
use crate::pixel_ops::{
    encode_optimized_png_bytes, resize_rgba_box, resize_rgba_box_srgb, try_fold_near_constant_4x4,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlbImageOptReport {
    pub max_dim: u32,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub images_total: usize,
    pub images_downscaled: usize,
    pub images_reencoded: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlbImageBudget {
    pub base_color_max: u32,
    pub normal_max: u32,
    pub orm_max: u32,
    pub emissive_max: u32,
    pub extra_max: u32,
    pub min_dim: u32,
    pub fold_near_constant_tol: u8,
}

impl GlbImageBudget {
    pub const fn uniform(max_dim: u32) -> Self {
        Self {
            base_color_max: max_dim,
            normal_max: max_dim,
            orm_max: max_dim,
            emissive_max: max_dim,
            extra_max: max_dim,
            min_dim: max_dim,
            fold_near_constant_tol: 0,
        }
    }

    pub const fn for_target(target: EngineTarget) -> Self {
        match target {
            EngineTarget::Web => Self::web_ktx2(),
            EngineTarget::Roblox => Self::roblox_1024(),
            _ => Self::game_2048(),
        }
    }

    pub const fn game_2048() -> Self {
        Self {
            base_color_max: 2048,
            normal_max: 2048,
            orm_max: 1024,
            emissive_max: 1024,
            extra_max: 1024,
            min_dim: 1024,
            fold_near_constant_tol: 2,
        }
    }

    pub const fn web_ktx2() -> Self {
        Self {
            base_color_max: 2048,
            normal_max: 1024,
            orm_max: 1024,
            emissive_max: 1024,
            extra_max: 512,
            min_dim: 1024,
            fold_near_constant_tol: 2,
        }
    }

    pub const fn roblox_1024() -> Self {
        Self {
            base_color_max: 1024,
            normal_max: 1024,
            orm_max: 512,
            emissive_max: 1024,
            extra_max: 512,
            min_dim: 1024,
            fold_near_constant_tol: 2,
        }
    }
}

struct ImageJob<'a> {
    bv_idx: usize,
    raw: &'a [u8],
    is_normal: bool,
    is_srgb: bool,
    target_max_dim: u32,
}

fn png_ihdr_color_type(raw: &[u8]) -> Option<u8> {
    if raw.len() >= 26 && &raw[..8] == b"\x89PNG\r\n\x1a\n" && &raw[12..16] == b"IHDR" {
        Some(raw[25])
    } else {
        None
    }
}

fn process_image_job(
    job: &ImageJob<'_>,
    fold_near_constant_tol: u8,
) -> T2aResult<(usize, Option<Vec<u8>>, bool, bool)> {
    let dyn_img = image::load_from_memory_with_format(job.raw, ImageFormat::Png)
        .map_err(|err| T2aError::Export(format!("failed to decode GLB PNG image: {err}")))?;
    let rgba = dyn_img.to_rgba8();
    if let Some(folded) = try_fold_near_constant_4x4(&rgba, job.is_normal, fold_near_constant_tol) {
        let encoded = encode_optimized_png_bytes(&folded)?;
        return Ok((job.bv_idx, Some(encoded), true, true));
    }
    let (w, h) = rgba.dimensions();
    let orig_ct = png_ihdr_color_type(job.raw);
    let max_dim = job.target_max_dim;
    if max_dim > 0 && (w > max_dim || h > max_dim) {
        let scale = (max_dim as f64) / (w.max(h) as f64);
        let dst_w = ((w as f64) * scale).round().max(1.0) as u32;
        let dst_h = ((h as f64) * scale).round().max(1.0) as u32;
        // WHY(spec): sRGB baseColor/emissive maps must average in linear light to avoid gamma-darkening bias during budget downscaling.
        let resized = if job.is_normal {
            resize_rgba_box(&rgba, dst_w, dst_h, true)
        } else if job.is_srgb {
            resize_rgba_box_srgb(&rgba, dst_w, dst_h)
        } else {
            resize_rgba_box(&rgba, dst_w, dst_h, false)
        };
        let encoded = encode_optimized_png_bytes(&resized)?;
        return Ok((job.bv_idx, Some(encoded), true, true));
    }
    let candidate = encode_optimized_png_bytes(&rgba)?;
    let rgb_upgrade = orig_ct == Some(6) && candidate.get(25).copied() == Some(2);
    if rgb_upgrade || candidate.len() < job.raw.len() {
        Ok((job.bv_idx, Some(candidate), false, true))
    } else {
        Ok((job.bv_idx, None, false, false))
    }
}

fn push_padded_4(bin: &mut Vec<u8>, bytes: &[u8]) -> usize {
    let pad = (4 - (bin.len() % 4)) % 4;
    bin.resize(bin.len() + pad, 0);
    let offset = bin.len();
    bin.extend_from_slice(bytes);
    offset
}

pub fn optimize_glb_images_bytes_with_budget(
    glb_bytes: &[u8],
    budget: GlbImageBudget,
) -> T2aResult<(Vec<u8>, GlbImageOptReport)> {
    let glb = Glb::from_slice(glb_bytes)
        .map_err(|err| T2aError::Export(format!("invalid GLB container: {err}")))?;
    let mut root: Value = serde_json::from_slice(&glb.json)?;
    let old_bin = glb.bin.as_deref().unwrap_or(&[]);
    let image_roles = collect_image_roles(&root, old_bin);

    let mat_count = root
        .get("materials")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let images_total = root
        .get("images")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let mut jobs_by_bv: BTreeMap<usize, ImageJob<'_>> = BTreeMap::new();
    if let (Some(images), Some(bvs)) = (
        root.get("images").and_then(Value::as_array),
        root.get("bufferViews").and_then(Value::as_array),
    ) {
        for (img_idx, img) in images.iter().enumerate() {
            let Some(bv_idx) = img.get("bufferView").and_then(Value::as_u64).map(|v| v as usize) else {
                continue;
            };
            let Some(bv) = bvs.get(bv_idx) else {
                continue;
            };
            if bv.get("buffer").and_then(Value::as_u64).unwrap_or(0) != 0 {
                continue;
            }
            let off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let len = bv.get("byteLength").and_then(Value::as_u64).unwrap_or(0) as usize;
            let Some(end) = off.checked_add(len).filter(|&e| e <= old_bin.len()) else {
                continue;
            };
            let raw = &old_bin[off..end];
            let is_png = img.get("mimeType").and_then(Value::as_str) == Some("image/png")
                || raw.starts_with(b"\x89PNG\r\n\x1a\n");
            if !is_png {
                continue;
            }
            let meta = image_roles.get(&img_idx);
            let is_norm = meta.is_some_and(|m| m.is_normal);
            let is_srgb = meta.is_some_and(|m| m.is_srgb);
            let target_max_dim = resolve_target_dim(meta, mat_count, &budget);
            jobs_by_bv
                .entry(bv_idx)
                .and_modify(|j| {
                    j.is_normal |= is_norm;
                    j.is_srgb |= is_srgb;
                    j.target_max_dim = match (j.target_max_dim, target_max_dim) {
                        (0, _) | (_, 0) => 0,
                        (a, b) => a.max(b),
                    };
                })
                .or_insert(ImageJob {
                    bv_idx,
                    raw,
                    is_normal: is_norm,
                    is_srgb,
                    target_max_dim,
                });
        }
    }

    let jobs: Vec<ImageJob<'_>> = jobs_by_bv.into_values().collect();
    let results = jobs
        .par_iter()
        .map(|job| process_image_job(job, budget.fold_near_constant_tol))
        .collect::<T2aResult<Vec<_>>>()?;

    let mut replaced_bvs = BTreeMap::new();
    let mut images_downscaled = 0usize;
    let mut images_reencoded = 0usize;
    for (bv_idx, bytes_opt, downscaled, reencoded) in results {
        if downscaled {
            images_downscaled += 1;
        }
        if reencoded {
            images_reencoded += 1;
        }
        if let Some(bytes) = bytes_opt {
            replaced_bvs.insert(bv_idx, bytes);
        }
    }

    if replaced_bvs.is_empty() {
        return Ok((
            glb_bytes.to_vec(),
            GlbImageOptReport {
                max_dim: budget.base_color_max,
                input_bytes: glb_bytes.len() as u64,
                output_bytes: glb_bytes.len() as u64,
                images_total,
                images_downscaled,
                images_reencoded,
            },
        ));
    }

    let mut new_bin = Vec::with_capacity(old_bin.len());
    {
        let bvs = root
            .get_mut("bufferViews")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| T2aError::Export("GLB missing bufferViews array".to_string()))?;
        for (bv_idx, bv) in bvs.iter_mut().enumerate() {
            if let Some(new_png) = replaced_bvs.get(&bv_idx) {
                let off = push_padded_4(&mut new_bin, new_png);
                bv["byteOffset"] = json!(off);
                bv["byteLength"] = json!(new_png.len());
                continue;
            }
            let old_off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let old_len = bv.get("byteLength").and_then(Value::as_u64).unwrap_or(0) as usize;
            if bv.get("buffer").and_then(Value::as_u64).unwrap_or(0) == 0 {
                let end = old_off.checked_add(old_len).ok_or_else(|| {
                    T2aError::Export(format!("bufferView {bv_idx} offset overflow"))
                })?;
                if end > old_bin.len() {
                    return Err(T2aError::Export(format!(
                        "bufferView {bv_idx} range {old_off}..{end} exceeds bin len {}",
                        old_bin.len()
                    )));
                }
                let off = push_padded_4(&mut new_bin, &old_bin[old_off..end]);
                bv["byteOffset"] = json!(off);
            }
            for key in ["EXT_meshopt_compression", "KHR_meshopt_compression"] {
                let Some(m_ext) = bv.get_mut("extensions").and_then(|e| e.get_mut(key)) else {
                    continue;
                };
                if m_ext.get("buffer").and_then(Value::as_u64).unwrap_or(0) != 0 {
                    continue;
                }
                let m_off = m_ext.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let m_len = m_ext.get("byteLength").and_then(Value::as_u64).unwrap_or(0) as usize;
                let m_end = m_off.checked_add(m_len).ok_or_else(|| {
                    T2aError::Export(format!("meshopt bufferView {bv_idx} offset overflow"))
                })?;
                if m_end > old_bin.len() {
                    return Err(T2aError::Export(format!(
                        "meshopt bufferView {bv_idx} exceeds bin len {}",
                        old_bin.len()
                    )));
                }
                let new_m_off = push_padded_4(&mut new_bin, &old_bin[m_off..m_end]);
                m_ext["byteOffset"] = json!(new_m_off);
            }
        }
    }

    let pad = (4 - (new_bin.len() % 4)) % 4;
    new_bin.resize(new_bin.len() + pad, 0);
    if let Some(bufs) = root.get_mut("buffers").and_then(Value::as_array_mut) {
        if let Some(first) = bufs.first_mut() {
            first["byteLength"] = json!(new_bin.len());
        }
    }

    let json_bytes = serde_json::to_vec(&root)?;
    let out_glb = Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: Cow::Owned(json_bytes),
        bin: Some(Cow::Owned(new_bin)),
    };
    let out_bytes = out_glb
        .to_vec()
        .map_err(|err| T2aError::Export(format!("GLB rebuild failed: {err}")))?;
    let report = GlbImageOptReport {
        max_dim: budget.base_color_max,
        input_bytes: glb_bytes.len() as u64,
        output_bytes: out_bytes.len() as u64,
        images_total,
        images_downscaled,
        images_reencoded,
    };
    Ok((out_bytes, report))
}

pub fn optimize_glb_images_bytes(
    glb_bytes: &[u8],
    max_dim: u32,
) -> T2aResult<(Vec<u8>, GlbImageOptReport)> {
    optimize_glb_images_bytes_with_budget(glb_bytes, GlbImageBudget::uniform(max_dim))
}

pub fn optimize_glb_images_with_budget(
    input_path: &Path,
    output_path: &Path,
    budget: GlbImageBudget,
) -> T2aResult<GlbImageOptReport> {
    let bytes = fs::read(input_path)?;
    let (out_bytes, report) = optimize_glb_images_bytes_with_budget(&bytes, budget)?;
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(output_path, &out_bytes)?;
    Ok(report)
}

pub fn optimize_glb_images(
    input_path: &Path,
    output_path: &Path,
    max_dim: u32,
) -> T2aResult<GlbImageOptReport> {
    optimize_glb_images_with_budget(input_path, output_path, GlbImageBudget::uniform(max_dim))
}
