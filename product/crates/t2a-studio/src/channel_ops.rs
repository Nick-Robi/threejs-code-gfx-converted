use std::collections::{BTreeMap, HashMap, HashSet};

use egui::ColorImage;
use t2a_gpu::{CpuTexture, LoadedGlbScene};
use t2a_types::{
    BakeChannelKind, BakedMaterialIr, ParityAggregateMetrics, ParityThresholds, ParityViewMetrics,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChannelKindTab {
    BaseColor,
    Normal,
    Orm,
    Emissive,
    Coverage,
}

impl ChannelKindTab {
    pub const ALL: [Self; 5] = [
        Self::BaseColor,
        Self::Normal,
        Self::Orm,
        Self::Emissive,
        Self::Coverage,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::BaseColor => "BaseColor",
            Self::Normal => "Normal",
            Self::Orm => "ORM",
            Self::Emissive => "Emissive",
            Self::Coverage => "Coverage",
        }
    }

    pub const fn bake_kind(self) -> BakeChannelKind {
        match self {
            Self::BaseColor => BakeChannelKind::BaseColor,
            Self::Normal => BakeChannelKind::Normal,
            Self::Orm => BakeChannelKind::Orm,
            Self::Emissive => BakeChannelKind::Emissive,
            Self::Coverage => BakeChannelKind::Coverage,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelIsolation {
    Rgba,
    Red,
    Green,
    Blue,
    Alpha,
}

impl ChannelIsolation {
    pub const ALL: [Self; 5] = [Self::Rgba, Self::Red, Self::Green, Self::Blue, Self::Alpha];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rgba => "RGBA", Self::Red => "R", Self::Green => "G", Self::Blue => "B", Self::Alpha => "A",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MaterialTextureSet {
    pub name: String,
    pub display_name: String,
    pub swatch_rgba: [u8; 4],
    pub chart_count: u32,
    pub glb_material_index: usize,
    pub ir: Option<BakedMaterialIr>,
    pub channels: BTreeMap<ChannelKindTab, CpuTexture>,
    pub jfa_dilated: bool,
    pub triangle_count: u32,
}

impl MaterialTextureSet {
    pub fn populated_channel_count(&self) -> usize { self.channels.len() }
}

fn is_generic_material_name(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty()
        || matches!(
            trimmed,
            "default"
                | "MeshStandardMaterial"
                | "MeshPhysicalMaterial"
                | "MeshPhysicalNodeMaterial"
                | "MeshStandardNodeMaterial"
                | "MeshBasicMaterial"
                | "MeshLambertMaterial"
                | "MeshPhongMaterial"
                | "ShaderMaterial"
                | "RawShaderMaterial"
        )
        || (trimmed.starts_with("mat_")
            && trimmed.len() > 4
            && trimmed[4..].chars().all(|c| c.is_ascii_digit()))
}

fn strip_numeric_suffix(name: &str) -> &str {
    let trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let stripped = trimmed.trim_end_matches(['_', '-', ' ']);
    if stripped.is_empty() { name } else { stripped }
}

pub fn derive_semantic_material_name(
    raw_name: &str,
    submesh_names: &[&str],
    index: usize,
) -> String {
    if !is_generic_material_name(raw_name) {
        return raw_name.trim().to_string();
    }
    let clean: Vec<&str> = submesh_names
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if clean.is_empty() {
        return format!("Material {:02}", index + 1);
    }
    if clean.len() == 1 {
        return clean[0].to_string();
    }
    let first_stem = strip_numeric_suffix(clean[0]);
    if clean.iter().all(|s| strip_numeric_suffix(s) == first_stem) {
        return format!("{first_stem} ({})", clean.len());
    }
    format!("{} +{}", clean[0], clean.len() - 1)
}

fn sample_texture_mean_rgb(tex: &CpuTexture) -> Option<[u8; 3]> {
    let chunks = tex.rgba8.as_chunks::<4>().0;
    if chunks.is_empty() {
        return None;
    }
    let step = (chunks.len() / 256).max(1);
    let (mut sr, mut sg, mut sb, mut n) = (0u64, 0u64, 0u64, 0u64);
    for px in chunks.iter().step_by(step) {
        if px[3] >= 16 {
            sr += u64::from(px[0]);
            sg += u64::from(px[1]);
            sb += u64::from(px[2]);
            n += 1;
        }
    }
    Some([sr.checked_div(n)? as u8, sg.checked_div(n)? as u8, sb.checked_div(n)? as u8])
}

pub fn compute_material_swatch_rgba(
    base_color_tex: Option<&CpuTexture>,
    fallback_factor: [f32; 4],
) -> [u8; 4] {
    if let Some([r, g, b]) = base_color_tex.and_then(sample_texture_mean_rgb) {
        return [r, g, b, 255];
    }
    let to_srgb = |c: f32| -> u8 { (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8 };
    [to_srgb(fallback_factor[0]), to_srgb(fallback_factor[1]), to_srgb(fallback_factor[2]), 255]
}

pub fn compute_material_swatch_with_emissive(
    base_color_tex: Option<&CpuTexture>,
    emissive_tex: Option<&CpuTexture>,
    fallback_factor: [f32; 4],
) -> [u8; 4] {
    let base = compute_material_swatch_rgba(base_color_tex, fallback_factor);
    let base_peak = base[0].max(base[1]).max(base[2]);
    if let Some([er, eg, eb]) = emissive_tex.and_then(sample_texture_mean_rgb) {
        let em_peak = er.max(eg).max(eb);
        if em_peak > base_peak.saturating_add(24) {
            return [base[0].saturating_add(er), base[1].saturating_add(eg), base[2].saturating_add(eb), 255];
        }
    }
    base
}

fn dsu_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn dsu_union(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (dsu_find(parent, a), dsu_find(parent, b));
    if ra != rb {
        parent[ra] = rb;
    }
}

pub fn count_material_uv_charts(scene: &LoadedGlbScene, glb_mat_idx: usize) -> u32 {
    let mut total_charts = 0u32;
    for prim in &scene.primitives {
        if prim.material_index != glb_mat_idx || prim.vertices.is_empty() || prim.indices.is_empty() {
            continue;
        }
        let vcount = prim.vertices.len();
        let mut parent: Vec<usize> = (0..vcount).collect();
        let mut uv_map: HashMap<(i32, i32), usize> = HashMap::with_capacity(vcount);
        for (vi, v) in prim.vertices.iter().enumerate() {
            let key = (
                (v.uv[0] * 4096.0).round() as i32,
                (v.uv[1] * 4096.0).round() as i32,
            );
            if let Some(&prev) = uv_map.get(&key) {
                dsu_union(&mut parent, vi, prev);
            } else {
                uv_map.insert(key, vi);
            }
        }
        let mut used = vec![false; vcount];
        for tri in prim.indices.as_chunks::<3>().0 {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a < vcount && b < vcount && c < vcount {
                dsu_union(&mut parent, a, b);
                dsu_union(&mut parent, b, c);
                used[a] = true;
                used[b] = true;
                used[c] = true;
            }
        }
        let mut roots: HashSet<usize> = HashSet::new();
        for (vi, is_used) in used.into_iter().enumerate() {
            if is_used {
                roots.insert(dsu_find(&mut parent, vi));
            }
        }
        total_charts = total_charts.saturating_add(roots.len() as u32);
    }
    total_charts
}

pub fn isolate_rgba_channel(
    rgba: &[u8],
    width: u32,
    height: u32,
    mode: ChannelIsolation,
) -> ColorImage {
    let px_count = (width as usize).saturating_mul(height as usize);
    let mut out = vec![0u8; px_count * 4];
    for idx in 0..px_count {
        let off = idx * 4;
        if off + 3 >= rgba.len() {
            break;
        }
        let (r, g, b, a) = (rgba[off], rgba[off + 1], rgba[off + 2], rgba[off + 3]);
        let px = match mode {
            ChannelIsolation::Rgba => [r, g, b, a],
            ChannelIsolation::Red => [r, r, r, 255],
            ChannelIsolation::Green => [g, g, g, 255],
            ChannelIsolation::Blue => [b, b, b, 255],
            ChannelIsolation::Alpha => [a, a, a, 255],
        };
        out[off..off + 4].copy_from_slice(&px);
    }
    ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &out)
}

fn base_color_variance_score(mat: &MaterialTextureSet) -> u32 {
    let Some(tex) = mat.channels.get(&ChannelKindTab::BaseColor) else {
        return 0;
    };
    if tex.rgba8.len() < 16 {
        return 0;
    }
    let step = ((tex.rgba8.len() / 4) / 256).max(1);
    let (mut sum_r, mut sum_g, mut sum_b, mut count) = (0u64, 0u64, 0u64, 0u64);
    for px in tex.rgba8.as_chunks::<4>().0.iter().step_by(step) {
        sum_r += u64::from(px[0]);
        sum_g += u64::from(px[1]);
        sum_b += u64::from(px[2]);
        count += 1;
    }
    if count == 0 {
        return 0;
    }
    let (mr, mg, mb) = (sum_r / count, sum_g / count, sum_b / count);
    let mut diff_sum = 0u64;
    for px in tex.rgba8.as_chunks::<4>().0.iter().step_by(step) {
        diff_sum += u64::from(px[0]).abs_diff(mr)
            + u64::from(px[1]).abs_diff(mg)
            + u64::from(px[2]).abs_diff(mb);
    }
    (diff_sum / count) as u32
}

pub fn pick_richest_material_index(materials: &[MaterialTextureSet]) -> usize {
    materials
        .iter()
        .enumerate()
        .max_by_key(|(_, mat)| {
            let bonus = usize::from(mat.channels.contains_key(&ChannelKindTab::Normal))
                + usize::from(mat.channels.contains_key(&ChannelKindTab::Orm))
                + usize::from(mat.channels.contains_key(&ChannelKindTab::Emissive));
            let var = base_color_variance_score(mat);
            let has_detail = u32::from(var >= 10);
            let pbr_tier = mat.populated_channel_count().min(3);
            (
                has_detail,
                pbr_tier,
                var / 4,
                mat.populated_channel_count(),
                bonus,
                mat.triangle_count,
            )
        })
        .map_or(0, |(idx, _)| idx)
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect::<String>().trim_end().to_string()
}

pub fn view_passes_all_gates(v: &ParityViewMetrics, t: &ParityThresholds) -> bool {
    v.flip_mean < t.flip_mean_max
        && v.silhouette_iou >= t.silhouette_iou_min
        && v.albedo_delta_e00_mean < t.albedo_delta_e00_mean_max
        && v.albedo_delta_e00_p95 < t.albedo_delta_e00_p95_max
        && v.ssim >= t.ssim_min
        && v.world_normal_error_mean_deg < t.world_normal_error_mean_deg_max
        && v.world_normal_error_p95_deg < t.world_normal_error_p95_deg_max
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScorecardGateStatus {
    pub flip: bool,
    pub iou: bool,
    pub albedo: bool,
    pub ssim: bool,
    pub normal: bool,
}

pub fn evaluate_scorecard_gates(
    a: &ParityAggregateMetrics,
    t: &ParityThresholds,
) -> ScorecardGateStatus {
    ScorecardGateStatus {
        flip: a.flip_mean < t.flip_mean_max,
        iou: a.silhouette_iou_mean >= t.silhouette_iou_min,
        albedo: a.albedo_delta_e00_mean < t.albedo_delta_e00_mean_max
            && a.albedo_delta_e00_p95 < t.albedo_delta_e00_p95_max,
        ssim: a.ssim_mean >= t.ssim_min,
        normal: a.world_normal_error_mean_deg < t.world_normal_error_mean_deg_max
            && a.world_normal_error_p95_deg < t.world_normal_error_p95_deg_max,
    }
}
