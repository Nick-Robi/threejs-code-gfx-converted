use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use egui::ColorImage;
use t2a_gpu::{load_glb_file, CpuTexture, LoadedGlbScene};
use t2a_types::{
    AssetIr, BakeChannelKind, ExportBundleManifest, HeadlessRecipe, ParityCameraViewKind,
    ParityReport, SkeletonIr,
};

pub use crate::channel_ops::{
    compute_material_swatch_rgba, compute_material_swatch_with_emissive, count_material_uv_charts,
    derive_semantic_material_name, isolate_rgba_channel, pick_richest_material_index,
    ChannelIsolation, ChannelKindTab, MaterialTextureSet,
};

#[derive(Debug, Clone)]
pub struct OutputFileRecord {
    pub group: String,
    pub relative_path: String,
    pub full_path: PathBuf,
    pub byte_size: u64,
}

#[derive(Debug, Clone)]
pub struct LoadedJobArtifacts {
    pub job_id: String,
    pub job_dir: PathBuf,
    pub canonical_glb_path: Option<PathBuf>,
    pub glb_scene: Option<LoadedGlbScene>,
    pub skeleton_ir: Option<SkeletonIr>,
    pub asset_ir: Option<AssetIr>,
    pub parity_report: Option<ParityReport>,
    pub manifest: Option<ExportBundleManifest>,
    pub recipe: Option<HeadlessRecipe>,
    pub recipe_json_text: Option<String>,
    pub reproduce_ps1_text: Option<String>,
    pub reproduce_sh_text: Option<String>,
    pub ref_views: BTreeMap<usize, PathBuf>,
    pub candidate_views: BTreeMap<usize, PathBuf>,
    pub heatmap_views: BTreeMap<usize, PathBuf>,
    pub contact_sheet_path: Option<PathBuf>,
    pub materials: Vec<MaterialTextureSet>,
    pub output_files: Vec<OutputFileRecord>,
    pub total_triangles: u32,
    pub total_vertices: u32,
    pub mesh_count: u32,
}

pub fn load_png_as_cpu_texture(path: &Path) -> Option<CpuTexture> {
    let img = image::open(path).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(CpuTexture { width, height, rgba8: img.into_raw() })
}

pub fn load_png_as_color_image(path: &Path) -> Option<ColorImage> {
    let tex = load_png_as_cpu_texture(path)?;
    Some(ColorImage::from_rgba_unmultiplied(
        [tex.width as usize, tex.height as usize],
        &tex.rgba8,
    ))
}

fn read_json_optional<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn collect_output_files(root: &Path, dir: &Path, out: &mut Vec<OutputFileRecord>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if path.file_name().and_then(|s| s.to_str()) == Some("qa-work") {
                continue;
            }
            collect_output_files(root, &path, out);
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let group = if rel.starts_with("canonical/") {
                "Canonical"
            } else if rel.starts_with("presets/") {
                "Engine Presets"
            } else if rel.starts_with("textures/") {
                "Baked Textures"
            } else if rel.starts_with("heatmaps/") || rel.contains("parity") || rel.contains("qa-") {
                "14-View QA"
            } else {
                "Bundle & Recipe"
            };
            let byte_size = fs::metadata(&path).map_or(0, |m| m.len());
            out.push(OutputFileRecord {
                group: group.to_string(),
                relative_path: rel,
                full_path: path,
                byte_size,
            });
        }
    }
}

fn populate_glb_fallback_channels(
    channels: &mut BTreeMap<ChannelKindTab, CpuTexture>,
    glb_mat: &t2a_gpu::LoadedMaterial,
) {
    let pairs = [
        (ChannelKindTab::BaseColor, &glb_mat.base_color_tex),
        (ChannelKindTab::Normal, &glb_mat.normal_tex),
        (ChannelKindTab::Orm, &glb_mat.orm_tex),
        (ChannelKindTab::Emissive, &glb_mat.emissive_tex),
    ];
    for (ch, opt_tex) in pairs {
        if let Some(tex) = opt_tex {
            channels.entry(ch).or_insert_with(|| tex.clone());
        }
    }
}

fn build_material_sets(
    job_dir: &Path,
    asset_ir: Option<&AssetIr>,
    glb_scene: Option<&LoadedGlbScene>,
) -> Vec<MaterialTextureSet> {
    let mut tris_by_glb_mat: BTreeMap<usize, u32> = BTreeMap::new();
    if let Some(scene) = glb_scene {
        for prim in &scene.primitives {
            *tris_by_glb_mat.entry(prim.material_index).or_insert(0) += (prim.indices.len() / 3) as u32;
        }
    }
    let mut sets = Vec::new();
    if let Some(ir) = asset_ir {
        for (idx, mat_ir) in ir.material_bake.materials.iter().enumerate() {
            let glb_idx = idx + 1;
            let mut channels = BTreeMap::new();
            let mut jfa_dilated = false;
            for desc in &mat_ir.channels {
                jfa_dilated |= desc.jfa_dilated;
                let tab = match desc.channel {
                    BakeChannelKind::BaseColor | BakeChannelKind::Unlit => Some(ChannelKindTab::BaseColor),
                    BakeChannelKind::Normal => Some(ChannelKindTab::Normal),
                    BakeChannelKind::Orm | BakeChannelKind::Ao => Some(ChannelKindTab::Orm),
                    BakeChannelKind::Emissive => Some(ChannelKindTab::Emissive),
                    BakeChannelKind::Coverage => Some(ChannelKindTab::Coverage),
                    _ => None,
                };
                if let Some(ch_tab) = tab {
                    if let Some(tex) = load_png_as_cpu_texture(&job_dir.join(&desc.uri)) {
                        channels.insert(ch_tab, tex);
                    }
                }
            }
            if let Some(glb_mat) = glb_scene.and_then(|s| s.materials.get(glb_idx)) {
                populate_glb_fallback_channels(&mut channels, glb_mat);
            }
            let sub_names: Vec<&str> = ir
                .clay_mesh
                .submeshes
                .iter()
                .filter(|s| s.material_id == mat_ir.id)
                .map(|s| s.name.as_str())
                .collect();
            let display_name = derive_semantic_material_name(&mat_ir.name, &sub_names, idx);
            let swatch_rgba = compute_material_swatch_with_emissive(
                channels.get(&ChannelKindTab::BaseColor),
                channels.get(&ChannelKindTab::Emissive),
                mat_ir.base_color_factor,
            );
            let chart_count = glb_scene.map_or(0, |s| count_material_uv_charts(s, glb_idx));
            sets.push(MaterialTextureSet {
                name: mat_ir.name.clone(),
                display_name,
                swatch_rgba,
                chart_count,
                glb_material_index: glb_idx,
                ir: Some(mat_ir.clone()),
                channels,
                jfa_dilated,
                triangle_count: tris_by_glb_mat.get(&glb_idx).copied().unwrap_or(0),
            });
        }
    } else if let Some(scene) = glb_scene {
        for (glb_idx, mat) in scene.materials.iter().enumerate().skip(1) {
            let mut channels = BTreeMap::new();
            populate_glb_fallback_channels(&mut channels, mat);
            let display_name = derive_semantic_material_name(&mat.name, &[], glb_idx - 1);
            let swatch_rgba = compute_material_swatch_with_emissive(
                channels.get(&ChannelKindTab::BaseColor),
                channels.get(&ChannelKindTab::Emissive),
                mat.base_color_factor,
            );
            let chart_count = count_material_uv_charts(scene, glb_idx);
            sets.push(MaterialTextureSet {
                name: mat.name.clone(),
                display_name,
                swatch_rgba,
                chart_count,
                glb_material_index: glb_idx,
                ir: None,
                channels,
                jfa_dilated: false,
                triangle_count: tris_by_glb_mat.get(&glb_idx).copied().unwrap_or(0),
            });
        }
    }
    sets
}

pub fn load_job_directory(job_dir: &Path) -> Result<LoadedJobArtifacts> {
    if !job_dir.is_dir() {
        anyhow::bail!("job directory does not exist: {}", job_dir.display());
    }
    let job_id = job_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("job")
        .to_string();
    let canonical_glb_path = {
        let p = job_dir.join("canonical").join("asset.glb");
        p.is_file().then_some(p)
    };
    let glb_scene = match &canonical_glb_path {
        Some(p) => Some(
            load_glb_file(p)
                .with_context(|| format!("failed to parse GLB at {}", p.display()))?,
        ),
        None => None,
    };
    let asset_ir: Option<AssetIr> = read_json_optional(&job_dir.join("canonical").join("asset-ir.json"));
    let skeleton_ir: Option<SkeletonIr> =
        read_json_optional(&job_dir.join("canonical").join("skeleton-ir.json"))
            .or_else(|| asset_ir.as_ref().map(|ir| ir.skeleton.clone()));
    let parity_report: Option<ParityReport> = read_json_optional(&job_dir.join("parity-report.json"));
    let manifest: Option<ExportBundleManifest> = read_json_optional(&job_dir.join("manifest.json"));
    let recipe_json_text = fs::read_to_string(job_dir.join("recipe.json")).ok();
    let recipe: Option<HeadlessRecipe> = recipe_json_text
        .as_deref()
        .and_then(|raw| serde_json::from_str(raw).ok())
        .or_else(|| asset_ir.as_ref().map(|ir| ir.recipe.clone()));
    let reproduce_ps1_text = fs::read_to_string(job_dir.join("reproduce.ps1")).ok();
    let reproduce_sh_text = fs::read_to_string(job_dir.join("reproduce.sh")).ok();

    let (mut ref_views, mut candidate_views, mut heatmap_views) =
        (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    for view in ParityCameraViewKind::ALL {
        let idx = view.index();
        let file = view.file_name();
        let r_path = job_dir.join("qa-work").join("ref").join("lit").join(&file);
        if r_path.is_file() {
            ref_views.insert(idx, r_path);
        }
        let c_path = job_dir.join("qa-work").join("candidate").join("lit").join(&file);
        if c_path.is_file() {
            candidate_views.insert(idx, c_path);
        }
        let h_path = job_dir.join("heatmaps").join(format!("view_{idx:02}_flip_magma.png"));
        if h_path.is_file() {
            heatmap_views.insert(idx, h_path);
        }
    }
    let contact_sheet_path = {
        let p = job_dir.join("qa-contact-sheet.png");
        p.is_file().then_some(p)
    };
    let materials = build_material_sets(job_dir, asset_ir.as_ref(), glb_scene.as_ref());
    let mut output_files = Vec::new();
    collect_output_files(job_dir, job_dir, &mut output_files);

    let (total_triangles, total_vertices, mesh_count) = if let Some(ref ir) = asset_ir {
        (ir.clay_mesh.total_triangles, ir.clay_mesh.total_vertices, ir.clay_mesh.submeshes.len() as u32)
    } else if let Some(ref scene) = glb_scene {
        let tris: u32 = scene.primitives.iter().map(|p| (p.indices.len() / 3) as u32).sum();
        let verts: u32 = scene.primitives.iter().map(|p| p.vertices.len() as u32).sum();
        (tris, verts, scene.primitives.len() as u32)
    } else {
        (0, 0, 0)
    };

    Ok(LoadedJobArtifacts {
        job_id,
        job_dir: job_dir.to_path_buf(),
        canonical_glb_path,
        glb_scene,
        skeleton_ir,
        asset_ir,
        parity_report,
        manifest,
        recipe,
        recipe_json_text,
        reproduce_ps1_text,
        reproduce_sh_text,
        ref_views,
        candidate_views,
        heatmap_views,
        contact_sheet_path,
        materials,
        output_files,
        total_triangles,
        total_vertices,
        mesh_count,
    })
}
