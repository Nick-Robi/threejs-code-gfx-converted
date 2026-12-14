use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use t2a_types::{EngineTarget, SsaaFactor, TextureResolution};

#[derive(Debug, Clone)]
pub struct CorpusSuiteOptions {
    pub out_dir: PathBuf,
    pub resolution: TextureResolution,
    pub ssaa_factor: SsaaFactor,
    pub targets: Vec<EngineTarget>,
    pub category: Option<String>,
    pub archetypes_only: bool,
    pub case_ids: Option<Vec<String>>,
    pub bake_ao: bool,
    pub enable_blender: bool,
    pub strict: bool,
}

impl CorpusSuiteOptions {
    pub fn new(out_dir: impl Into<PathBuf>) -> Self {
        Self {
            out_dir: out_dir.into(),
            resolution: TextureResolution::Res1024,
            ssaa_factor: SsaaFactor::X2,
            targets: vec![
                EngineTarget::CanonicalGlb,
                EngineTarget::Web,
                EngineTarget::Unity,
                EngineTarget::Godot,
                EngineTarget::Ue5,
                EngineTarget::Roblox,
            ],
            category: None,
            archetypes_only: false,
            case_ids: None,
            bake_ao: true,
            enable_blender: true,
            strict: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorpusManifestCase {
    pub id: String,
    pub index: usize,
    pub category: String,
    pub slug: String,
    pub file: String,
    #[serde(default)]
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CorpusManifestFile {
    pub(crate) cases: Vec<CorpusManifestCase>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorpusCaseResult {
    pub id: String,
    pub index: usize,
    pub category: String,
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archetype: Option<String>,
    pub converted: bool,
    pub parity_passed: Option<bool>,
    pub flip_mean: Option<f64>,
    #[serde(rename = "silhouetteIoUMin")]
    pub silhouette_iou_min: Option<f64>,
    pub albedo_delta_e00_mean: Option<f64>,
    pub albedo_delta_e00_p95: Option<f64>,
    pub ssim_min: Option<f64>,
    pub world_normal_error_mean_deg: Option<f64>,
    pub world_normal_error_p95_deg: Option<f64>,
    pub blender_audit_pass: Option<bool>,
    pub total_triangles: Option<u32>,
    pub material_count: Option<usize>,
    pub canonical_glb_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub preset_glb_bytes: BTreeMap<String, u64>,
    pub duration_ms: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed_reasons: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorpusSuiteReport {
    pub generated_at_iso: String,
    pub resolution: TextureResolution,
    pub ssaa_factor: SsaaFactor,
    pub targets: Vec<EngineTarget>,
    pub bake_ao: bool,
    pub blender_enabled: bool,
    pub archetypes_only: bool,
    pub total_cases: usize,
    pub converted_cases: usize,
    pub passed_cases: usize,
    pub all_passed: bool,
    pub total_duration_ms: f64,
    pub results: Vec<CorpusCaseResult>,
}

pub(crate) fn case_archetype_key(case: &CorpusManifestCase) -> Option<String> {
    if let Some(arch) = case.features.iter().find(|f| f.starts_with("archetype-")) {
        return Some(arch.clone());
    }
    case.features
        .iter()
        .find(|f| f.starts_with("special-"))
        .map(|sp| format!("{}:{sp}", case.category))
}

pub fn select_corpus_cases(
    all_cases: &[CorpusManifestCase],
    opts: &CorpusSuiteOptions,
) -> Vec<CorpusManifestCase> {
    let mut selected: Vec<CorpusManifestCase> = all_cases
        .iter()
        .filter(|c| {
            opts.category
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none_or(|cat| c.category.eq_ignore_ascii_case(cat))
        })
        .filter(|c| {
            opts.case_ids
                .as_ref()
                .filter(|ids| !ids.is_empty())
                .is_none_or(|ids| ids.iter().any(|q| q == &c.id || q == &c.slug))
        })
        .cloned()
        .collect();

    if opts.archetypes_only {
        let mut seen = BTreeSet::new();
        selected.retain(|c| {
            let Some(key) = case_archetype_key(c) else {
                return false;
            };
            seen.insert(key)
        });
    }
    selected
}

pub(crate) fn case_passed(item: &CorpusCaseResult, blender_expected: bool) -> bool {
    let parity_ok = item.parity_passed.unwrap_or(false);
    let blender_ok = if blender_expected {
        item.blender_audit_pass.unwrap_or(false)
    } else {
        item.blender_audit_pass.unwrap_or(true)
    };
    item.converted && parity_ok && blender_ok && item.error.is_none()
}

pub fn render_corpus_suite_summary(report: &CorpusSuiteReport) -> String {
    let mut lines = Vec::with_capacity(report.results.len() + 4);
    for r in &report.results {
        let ok = case_passed(r, report.blender_enabled);
        let status = if ok { "PASS" } else { "FAIL" };
        let kb = r.canonical_glb_bytes.map_or(0, |b| b / 1024);
        lines.push(format!(
            "[{status}] {} (dE00={:.2}/{:.2}, norm={:.2}, glb={}KB, {:.1}s)",
            r.id,
            r.albedo_delta_e00_mean.unwrap_or(0.0),
            r.albedo_delta_e00_p95.unwrap_or(0.0),
            r.world_normal_error_mean_deg.unwrap_or(0.0),
            kb,
            r.duration_ms / 1000.0
        ));
    }
    lines.push(format!(
        "Corpus Summary: converted={}/{}, passed={}/{} ({:.1}s)",
        report.converted_cases,
        report.total_cases,
        report.passed_cases,
        report.total_cases,
        report.total_duration_ms / 1000.0
    ));
    lines.join("\n")
}
