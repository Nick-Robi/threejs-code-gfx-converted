use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::{DMat4, DVec3};
use serde::Serialize;
use serde_json::Value;
use t2a_types::{T2aError, T2aResult};

use crate::glb_image_opt::optimize_glb_images_bytes_with_budget;
use crate::glb_validate::validate_canonical_glb;
use crate::gltfpack::{build_gltfpack_lod_args, discover_gltfpack, guard_reject_vrm, GltfpackOptions};
use crate::lod_geometry::{
    apply_prim_geometry, build_simplifier_input, collect_prim_slots, merge_with_protected,
    read_simplifier_output, PrimGeom, PrimSlot,
};
use crate::lod_glb_io::{compact_unreferenced_buffers, LodDoc};
use crate::lod_plan::{LodLevelSpec, LOD_LEVEL_SPECS, LOD_MAX_RELAXED_ERROR};
use crate::lod_proximity::ProximityIndex;
use crate::lod_topology::{bounds_of, build_audit_scene, AuditPrim, AuditScene, LodDefect, LodDefectKind};

const MAX_REPAIR_ROUNDS: u32 = 10;
const PROTECT_MARGIN: f64 = 3.0e-3;
const BASELINE_MATCH_MARGIN: f64 = 1.0e-3;
const UV_PROTECT_MARGIN: f64 = 0.5 / 128.0;

static LOD_STAGE_COUNTER: AtomicU64 = AtomicU64::new(1);

type VertexStreams = (Vec<[f32; 3]>, Option<Vec<[f32; 2]>>);

pub type LodSimplifier<'a> = dyn Fn(&[u8], &LodLevelSpec) -> T2aResult<Vec<u8>> + 'a;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LodLevelReport {
    pub level: u32,
    pub file_name: String,
    pub source_triangles: usize,
    pub triangles: usize,
    pub max_error: f32,
    pub protected_triangles: usize,
    pub repair_rounds: u32,
    pub repaired_defects: BTreeMap<LodDefectKind, usize>,
    pub residual_defects: BTreeMap<LodDefectKind, usize>,
    pub output_bytes: usize,
    pub written: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LodChainReport {
    pub levels: Vec<LodLevelReport>,
    pub warnings: Vec<String>,
}

pub struct LodChainRequest<'a> {
    pub source_glb: &'a Path,
    pub out_dir: &'a Path,
    pub gltfpack: &'a GltfpackOptions,
}

struct LodWorkspace {
    doc: LodDoc,
    slots: Vec<PrimSlot>,
    instances: Vec<(usize, DMat4)>,
    source_boxes: Vec<Vec<(DVec3, DVec3)>>,
    source_uv_boxes: Vec<Vec<(DVec3, DVec3)>>,
    protected: Vec<Vec<bool>>,
    current: Vec<PrimGeom>,
}

fn triangle_boxes(geom: &PrimGeom, world: DMat4) -> Vec<(DVec3, DVec3)> {
    let points: Vec<DVec3> = geom
        .positions()
        .unwrap_or_default()
        .iter()
        .map(|p| world.transform_point3(DVec3::from(p.map(f64::from))))
        .collect();
    geom.indices.as_chunks::<3>().0.iter().map(|tri| bounds_of(tri.iter().map(|&v| points[v as usize]))).collect()
}

fn uv_boxes(geom: &PrimGeom) -> Vec<(DVec3, DVec3)> {
    let uvs = geom.uv0().unwrap_or_default();
    let at = |v: u32| uvs.get(v as usize).map_or(DVec3::ZERO, |uv| DVec3::new(f64::from(uv[0]), f64::from(uv[1]), 0.0));
    geom.indices.as_chunks::<3>().0.iter().map(|tri| bounds_of(tri.iter().map(|&v| at(v)))).collect()
}

fn count_by_kind(defects: &[LodDefect], into: &mut BTreeMap<LodDefectKind, usize>) {
    for defect in defects {
        *into.entry(defect.kind).or_insert(0) += 1;
    }
}

impl LodWorkspace {
    fn open(capped_glb: &[u8]) -> T2aResult<Self> {
        let doc = LodDoc::parse(capped_glb)?;
        let slots = collect_prim_slots(&doc);
        if slots.is_empty() {
            return Err(T2aError::Export("LOD source GLB holds no indexed triangle primitive".to_string()));
        }
        let worlds = doc.node_world_matrices();
        let mut instances = Vec::new();
        for (node_idx, node) in doc.array("nodes").iter().enumerate() {
            let Some(mesh) = node.get("mesh").and_then(Value::as_u64) else {
                continue;
            };
            for (slot_idx, slot) in slots.iter().enumerate() {
                if slot.mesh == mesh as usize {
                    instances.push((slot_idx, worlds[node_idx]));
                }
            }
        }
        let source_boxes = instances.iter().map(|&(slot, world)| triangle_boxes(&slots[slot].source, world)).collect();
        let source_uv_boxes = instances.iter().map(|&(slot, _)| uv_boxes(&slots[slot].source)).collect();
        let protected = slots.iter().map(|s| vec![false; s.source.triangle_count()]).collect();
        let current = slots.iter().map(|s| s.source.clone()).collect();
        Ok(Self { doc, slots, instances, source_boxes, source_uv_boxes, protected, current })
    }

    fn audit_scene(&self) -> AuditScene {
        let streams: Vec<VertexStreams> =
            self.current.iter().map(|g| (g.positions().unwrap_or_default(), g.uv0())).collect();
        let prims: Vec<AuditPrim<'_>> = self
            .instances
            .iter()
            .enumerate()
            .map(|(object, &(slot, world))| AuditPrim {
                object: object as u32,
                world,
                positions: &streams[slot].0,
                uvs: streams[slot].1.as_deref(),
                indices: &self.current[slot].indices,
            })
            .collect();
        build_audit_scene(&prims)
    }

    fn simplify(&mut self, spec: &LodLevelSpec, simplify: &LodSimplifier<'_>) -> T2aResult<()> {
        let simplified = match build_simplifier_input(&self.slots, &self.protected)? {
            Some(input) => read_simplifier_output(&simplify(&input, spec)?)?,
            None => BTreeMap::new(),
        };
        for (slot_idx, slot) in self.slots.iter().enumerate() {
            let merged = merge_with_protected(&slot.source, &self.protected[slot_idx], simplified.get(&slot_idx));
            self.current[slot_idx] = merged.unwrap_or_else(|| {
                self.protected[slot_idx].fill(true);
                slot.source.clone()
            });
        }
        Ok(())
    }

    fn protect_around(&mut self, defects: &[LodDefect], round: u32, whole_slot: bool) -> usize {
        let (world_margin, uv_margin) = (PROTECT_MARGIN * f64::from(round), UV_PROTECT_MARGIN * f64::from(round));
        let mut added = 0usize;
        for instance in 0..self.instances.len() {
            let (world_boxes, uv_boxes) = (&self.source_boxes[instance], &self.source_uv_boxes[instance]);
            let hit = |tri: usize| {
                defects.iter().any(|d| match d.uv_object {
                    Some(object) => object as usize == instance && d.overlaps(uv_boxes[tri].0, uv_boxes[tri].1, uv_margin),
                    None => d.overlaps(world_boxes[tri].0, world_boxes[tri].1, world_margin),
                })
            };
            let flags = &mut self.protected[self.instances[instance].0];
            let slot_hit = whole_slot && (0..flags.len()).any(hit);
            for (tri, flag) in flags.iter_mut().enumerate() {
                if !*flag && (slot_hit || hit(tri)) {
                    *flag = true;
                    added += 1;
                }
            }
        }
        added
    }

    fn triangles(&self) -> usize {
        self.current.iter().map(PrimGeom::triangle_count).sum()
    }
}

fn all_defects(scene: &AuditScene, index: &ProximityIndex<'_>) -> Vec<LodDefect> {
    let mut defects = scene.defects.clone();
    defects.extend(index.defects());
    defects
}

fn new_defects(found: Vec<LodDefect>, baseline: &[LodDefect], source: &ProximityIndex<'_>) -> Vec<LodDefect> {
    let mut fresh = Vec::new();
    for defect in found.into_iter().filter(|d| !baseline.iter().any(|b| b.same_site(d, BASELINE_MATCH_MARGIN))) {
        // WHY(invariant): `contact_sites` re-attaches a detached island at its source contacts, not across its whole bounds.
        let contacts = match defect.kind {
            LodDefectKind::FloatingIsland => source.contact_sites(defect.min, defect.max),
            _ => Vec::new(),
        };
        if contacts.is_empty() {
            fresh.push(defect);
        } else {
            fresh.extend(contacts);
        }
    }
    fresh
}

pub fn audit_lod_glb(glb: &[u8]) -> T2aResult<BTreeMap<LodDefectKind, usize>> {
    let scene = LodWorkspace::open(glb)?.audit_scene();
    let mut counts = BTreeMap::new();
    count_by_kind(&all_defects(&scene, &ProximityIndex::new(&scene)), &mut counts);
    Ok(counts)
}

pub fn build_lod_level(
    source_glb: &[u8],
    spec: &LodLevelSpec,
    simplify: &LodSimplifier<'_>,
) -> T2aResult<(Vec<u8>, LodLevelReport)> {
    let (capped, _) = optimize_glb_images_bytes_with_budget(source_glb, spec.image_budget)?;
    let mut work = LodWorkspace::open(&capped)?;
    let source_triangles = work.triangles();
    let source_scene = work.audit_scene();
    let source_index = ProximityIndex::new(&source_scene);
    let baseline = all_defects(&source_scene, &source_index);
    let mut rounds = 0u32;
    let mut repaired_defects = BTreeMap::new();
    let residual = loop {
        work.simplify(spec, simplify)?;
        let scene = work.audit_scene();
        let defects = new_defects(all_defects(&scene, &ProximityIndex::new(&scene)), &baseline, &source_index);
        if defects.is_empty() || rounds >= MAX_REPAIR_ROUNDS {
            break defects;
        }
        rounds += 1;
        let last_resort = rounds + 1 >= MAX_REPAIR_ROUNDS;
        if work.protect_around(&defects, rounds, last_resort) == 0 && work.protect_around(&defects, rounds, true) == 0 {
            break defects;
        }
        count_by_kind(&defects, &mut repaired_defects);
    };

    let mut residual_defects = BTreeMap::new();
    count_by_kind(&residual, &mut residual_defects);
    for (slot_idx, slot) in work.slots.iter().enumerate() {
        apply_prim_geometry(&mut work.doc, slot.mesh, slot.prim, &work.current[slot_idx]);
    }
    compact_unreferenced_buffers(&mut work.doc);
    let bytes = work.doc.encode()?;
    let report = LodLevelReport {
        level: spec.level,
        file_name: spec.file_name.to_string(),
        source_triangles,
        triangles: work.triangles(),
        max_error: spec.max_error,
        protected_triangles: work.protected.iter().flatten().filter(|&&f| f).count(),
        repair_rounds: rounds,
        repaired_defects,
        residual_defects,
        output_bytes: bytes.len(),
        written: false,
    };
    Ok((bytes, report))
}

struct LodStageDir {
    dir: PathBuf,
}

impl Drop for LodStageDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn run_gltfpack_simplifier(binary: &Path, input: &[u8], spec: &LodLevelSpec) -> T2aResult<Vec<u8>> {
    let seq = LOD_STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let stage = LodStageDir { dir: std::env::temp_dir().join(format!("t2a_lod_{}_{seq}", std::process::id())) };
    fs::create_dir_all(&stage.dir)?;
    let (work_in, work_out) = (stage.dir.join("in.glb"), stage.dir.join("out.glb"));
    fs::write(&work_in, input)?;
    let args = build_gltfpack_lod_args(&work_in, &work_out, spec.target_ratio, spec.max_error);
    let out = Command::new(binary)
        .args(&args)
        .output()
        .map_err(|err| T2aError::Export(format!("failed to spawn gltfpack LOD '{}': {err}", binary.display())))?;
    if !out.status.success() || !work_out.is_file() {
        return Err(T2aError::Export(format!(
            "gltfpack LOD{} failed (exit {}): {}",
            spec.level,
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(fs::read(&work_out)?)
}

fn validate_lod(bytes: &[u8], level: u32) -> T2aResult<()> {
    let validation = validate_canonical_glb(bytes)?;
    if !validation.valid {
        return Err(T2aError::Validation(format!("LOD{level}: {}", validation.issues.join("; "))));
    }
    Ok(())
}

pub fn generate_lod_chain(req: &LodChainRequest<'_>) -> T2aResult<LodChainReport> {
    guard_reject_vrm(req.source_glb)?;
    let binary = discover_gltfpack(req.gltfpack.binary_path.as_deref()).ok_or_else(|| {
        T2aError::NotFound("gltfpack binary not found in T2A_GLTFPACK_PATH, PATH, or ~/.local/bin".to_string())
    })?;
    let source = fs::read(req.source_glb)?;
    fs::create_dir_all(req.out_dir)?;
    let simplify = |input: &[u8], spec: &LodLevelSpec| run_gltfpack_simplifier(&binary, input, spec);
    let mut report = LodChainReport::default();
    let mut ceiling = usize::MAX;
    for spec in &LOD_LEVEL_SPECS {
        let mut attempt = *spec;
        let (bytes, mut level) = loop {
            let built = build_lod_level(&source, &attempt, &simplify)?;
            ceiling = ceiling.min(built.1.source_triangles);
            if built.1.triangles < ceiling || attempt.max_error * 2.0 > LOD_MAX_RELAXED_ERROR {
                break built;
            }
            attempt.max_error *= 2.0;
        };
        let out_path = req.out_dir.join(spec.file_name);
        if attempt.max_error > spec.max_error {
            report.warnings.push(format!(
                "LOD{} error bound relaxed from {} to {} to get below the {} triangles of the level above",
                spec.level, spec.max_error, attempt.max_error, ceiling
            ));
        }
        if level.triangles >= ceiling {
            let _ = fs::remove_file(&out_path);
            report.warnings.push(format!(
                "LOD{} skipped: {} triangles is not below the {} of the level above",
                spec.level, level.triangles, ceiling
            ));
        } else {
            validate_lod(&bytes, spec.level)?;
            fs::write(&out_path, &bytes)?;
            ceiling = level.triangles;
            level.written = true;
            if !level.residual_defects.is_empty() {
                report.warnings.push(format!(
                    "LOD{} keeps unrepaired geometry defects: {:?}",
                    spec.level, level.residual_defects
                ));
            }
        }
        report.levels.push(level);
    }
    Ok(report)
}

#[cfg(test)]
#[path = "audit_lod_validation.rs"]
mod audit_lod_validation;
