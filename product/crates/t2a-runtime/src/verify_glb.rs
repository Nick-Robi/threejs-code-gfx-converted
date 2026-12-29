use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use t2a_qa::read_parity_document;
use t2a_qa::{
    evaluate_parity_document, require_reference_capture_size, ParityEvalOptions, DEFAULT_PPD,
};
use t2a_sandbox::{capture_glb_views, CaptureViewsOptions};
use t2a_types::{
    Box3Bounds, EngineTarget, ParityComparisonMode, ParityFailedView, ParityGateProfile,
    ParityReport, T2aError, T2aResult,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QaFramingSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing_bounds: Option<Box3Bounds>,
    pub capture_width: u32,
    pub capture_height: u32,
    pub use_web_gpu: bool,
    pub disable_synthetic_ao: bool,
}

#[derive(Debug, Clone)]
pub struct VerifyGlbRequest {
    pub input_glb: PathBuf,
    pub ref_dir: PathBuf,
    pub out_dir: PathBuf,
    pub target: EngineTarget,
    pub framing_json: Option<PathBuf>,
    pub capture_res: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyGlbResult {
    pub report: ParityReport,
    pub gate_profile: ParityGateProfile,
    pub failed_views: Vec<ParityFailedView>,
    pub report_path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_sheet_path: Option<PathBuf>,
}

fn load_framing_spec(req: &VerifyGlbRequest) -> T2aResult<QaFramingSpec> {
    let explicit = req.framing_json.clone();
    let inferred = if explicit.is_none() {
        req.ref_dir
            .parent()
            .map(|p| p.join("qa-framing.json"))
            .filter(|p| p.is_file())
    } else {
        None
    };
    let path_opt = explicit.or(inferred);
    if let Some(path) = path_opt {
        let raw = fs::read_to_string(&path).map_err(|err| {
            T2aError::Qa(format!("failed to read framing JSON '{}': {err}", path.display()))
        })?;
        return serde_json::from_str(&raw).map_err(|err| {
            T2aError::Qa(format!("invalid framing JSON '{}': {err}", path.display()))
        });
    }
    let dim = req.capture_res.unwrap_or(512).clamp(256, 2048);
    Ok(QaFramingSpec {
        framing_bounds: None,
        capture_width: dim,
        capture_height: dim,
        use_web_gpu: false,
        disable_synthetic_ao: false,
    })
}

const ROBLOX_METERS_TO_STUDS: f64 = 1.0 / 0.28;
const ROBLOX_SCALE_TOLERANCE_REL: f64 = 0.03;

fn parse_glb_json(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 20 {
        return None;
    }
    let magic = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    let chunk_len = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
    let chunk_type = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    if magic != 0x4654_6C67 || chunk_type != 0x4E4F_534A || bytes.len() < 20 + chunk_len {
        return None;
    }
    serde_json::from_slice(&bytes[20..20 + chunk_len]).ok()
}

fn identity_mat4() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn mul_mat4(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum();
        }
    }
    out
}

fn node_local_matrix(node: &Value) -> [f64; 16] {
    if let Some(arr) = node.get("matrix").and_then(Value::as_array) {
        if arr.len() == 16 {
            let mut m = identity_mat4();
            for (i, v) in arr.iter().enumerate() {
                m[i] = v.as_f64().unwrap_or(m[i]);
            }
            return m;
        }
    }
    let t = node.get("translation").and_then(Value::as_array);
    let r = node.get("rotation").and_then(Value::as_array);
    let s = node.get("scale").and_then(Value::as_array);
    let tx = t.and_then(|v| v.first()).and_then(Value::as_f64).unwrap_or(0.0);
    let ty = t.and_then(|v| v.get(1)).and_then(Value::as_f64).unwrap_or(0.0);
    let tz = t.and_then(|v| v.get(2)).and_then(Value::as_f64).unwrap_or(0.0);
    let qx = r.and_then(|v| v.first()).and_then(Value::as_f64).unwrap_or(0.0);
    let qy = r.and_then(|v| v.get(1)).and_then(Value::as_f64).unwrap_or(0.0);
    let qz = r.and_then(|v| v.get(2)).and_then(Value::as_f64).unwrap_or(0.0);
    let qw = r.and_then(|v| v.get(3)).and_then(Value::as_f64).unwrap_or(1.0);
    let sx = s.and_then(|v| v.first()).and_then(Value::as_f64).unwrap_or(1.0);
    let sy = s.and_then(|v| v.get(1)).and_then(Value::as_f64).unwrap_or(1.0);
    let sz = s.and_then(|v| v.get(2)).and_then(Value::as_f64).unwrap_or(1.0);
    let (xx, yy, zz) = (qx * qx, qy * qy, qz * qz);
    let (xy, xz, yz) = (qx * qy, qx * qz, qy * qz);
    let (wx, wy, wz) = (qw * qx, qw * qy, qw * qz);
    [
        (1.0 - 2.0 * (yy + zz)) * sx,
        2.0 * (xy + wz) * sx,
        2.0 * (xz - wy) * sx,
        0.0,
        2.0 * (xy - wz) * sy,
        (1.0 - 2.0 * (xx + zz)) * sy,
        2.0 * (yz + wx) * sy,
        0.0,
        2.0 * (xz + wy) * sz,
        2.0 * (yz - wx) * sz,
        (1.0 - 2.0 * (xx + yy)) * sz,
        0.0,
        tx,
        ty,
        tz,
        1.0,
    ]
}

fn vec3_from_json(val: Option<&Value>) -> Option<[f64; 3]> {
    let arr = val?.as_array()?;
    Some([arr.first()?.as_f64()?, arr.get(1)?.as_f64()?, arr.get(2)?.as_f64()?])
}

fn accumulate_node_bounds(
    gltf: &Value,
    node_idx: usize,
    parent_mat: &[f64; 16],
    bounds_min: &mut [f64; 3],
    bounds_max: &mut [f64; 3],
    any: &mut bool,
) {
    let Some(nodes) = gltf.get("nodes").and_then(Value::as_array) else { return };
    let Some(node) = nodes.get(node_idx) else { return };
    let world = mul_mat4(parent_mat, &node_local_matrix(node));
    if let Some(mesh_idx) = node.get("mesh").and_then(Value::as_u64).map(|i| i as usize) {
        if let Some(prims) = gltf.pointer(&format!("/meshes/{mesh_idx}/primitives")).and_then(Value::as_array) {
            for prim in prims {
                let Some(pos_idx) = prim.pointer("/attributes/POSITION").and_then(Value::as_u64) else { continue };
                let Some(acc) = gltf.pointer(&format!("/accessors/{pos_idx}")) else { continue };
                let (Some(lo), Some(hi)) = (vec3_from_json(acc.get("min")), vec3_from_json(acc.get("max"))) else { continue };
                for mask in 0..8 {
                    let p = [
                        if (mask & 1) == 0 { lo[0] } else { hi[0] },
                        if (mask & 2) == 0 { lo[1] } else { hi[1] },
                        if (mask & 4) == 0 { lo[2] } else { hi[2] },
                    ];
                    let wp = [
                        world[0] * p[0] + world[4] * p[1] + world[8] * p[2] + world[12],
                        world[1] * p[0] + world[5] * p[1] + world[9] * p[2] + world[13],
                        world[2] * p[0] + world[6] * p[1] + world[10] * p[2] + world[14],
                    ];
                    for axis in 0..3 {
                        bounds_min[axis] = bounds_min[axis].min(wp[axis]);
                        bounds_max[axis] = bounds_max[axis].max(wp[axis]);
                    }
                    *any = true;
                }
            }
        }
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for c in children {
            if let Some(ci) = c.as_u64() {
                accumulate_node_bounds(gltf, ci as usize, &world, bounds_min, bounds_max, any);
            }
        }
    }
}

fn compute_glb_world_bounds(path: &Path) -> Option<Box3Bounds> {
    let gltf = parse_glb_json(path)?;
    let nodes = gltf.get("nodes").and_then(Value::as_array)?;
    let scene_idx = gltf.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
    let roots: Vec<usize> = gltf
        .pointer(&format!("/scenes/{scene_idx}/nodes"))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(|v| v.as_u64().map(|i| i as usize)).collect())
        .unwrap_or_else(|| (0..nodes.len()).collect());
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut any = false;
    let ident = identity_mat4();
    for root in roots {
        accumulate_node_bounds(&gltf, root, &ident, &mut min, &mut max, &mut any);
    }
    any.then_some(Box3Bounds {
        min: [min[0] as f32, min[1] as f32, min[2] as f32],
        max: [max[0] as f32, max[1] as f32, max[2] as f32],
    })
}

pub fn adjust_framing_bounds_for_target(
    input_glb: &Path,
    target: EngineTarget,
    bounds: Option<Box3Bounds>,
) -> Option<Box3Bounds> {
    let b = bounds?;
    if target != EngineTarget::Roblox {
        return Some(b);
    }
    let ref_extent = f64::from(
        (b.max[0] - b.min[0])
            .max(b.max[1] - b.min[1])
            .max(b.max[2] - b.min[2]),
    );
    let glb_bounds = compute_glb_world_bounds(input_glb)?;
    let glb_extent = f64::from(
        (glb_bounds.max[0] - glb_bounds.min[0])
            .max(glb_bounds.max[1] - glb_bounds.min[1])
            .max(glb_bounds.max[2] - glb_bounds.min[2]),
    );
    if ref_extent <= 1e-6 || glb_extent <= 1e-6 {
        return Some(b);
    }
    let ratio = glb_extent / ref_extent;
    // WHY(spec): Roblox engine export scales geometry from meters into studs (1 / 0.28), so mirror stud framing only when GLB matches that factor.
    if ((ratio - ROBLOX_METERS_TO_STUDS) / ROBLOX_METERS_TO_STUDS).abs() <= ROBLOX_SCALE_TOLERANCE_REL {
        let s = ROBLOX_METERS_TO_STUDS;
        return Some(Box3Bounds {
            min: [(f64::from(b.min[0]) * s) as f32, (f64::from(b.min[1]) * s) as f32, (f64::from(b.min[2]) * s) as f32],
            max: [(f64::from(b.max[0]) * s) as f32, (f64::from(b.max[1]) * s) as f32, (f64::from(b.max[2]) * s) as f32],
        });
    }
    Some(b)
}

fn require_disjoint_capture(reference: &Path, candidate: &Path) -> T2aResult<()> {
    let reference = fs::canonicalize(reference)?;
    let mut ancestor = candidate;
    let absolute = loop {
        match fs::canonicalize(ancestor) {
            Ok(path) => break path,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                ancestor = ancestor.parent().ok_or(err)?;
                if ancestor.as_os_str().is_empty() { break fs::canonicalize(".")?; }
            }
            Err(err) => return Err(err.into()),
        }
    };
    let mut resolved = absolute;
    for part in candidate.strip_prefix(ancestor).map_err(|e| T2aError::Qa(e.to_string()))?.components() {
        match part {
            std::path::Component::Normal(name) => resolved.push(name),
            std::path::Component::CurDir => {}
            _ => return Err(T2aError::Qa("invalid candidate directory".into())),
        }
    }
    if resolved.starts_with(&reference) || reference.starts_with(&resolved) {
        return Err(T2aError::Qa("reference and candidate capture directories must be disjoint".into()));
    }
    Ok(())
}

pub async fn verify_glb_against_reference(req: VerifyGlbRequest) -> T2aResult<VerifyGlbResult> {
    verify_glb_with_profile(req, ParityGateProfile::SameRenderer).await
}

pub async fn verify_glb_with_profile(
    req: VerifyGlbRequest,
    profile: ParityGateProfile,
) -> T2aResult<VerifyGlbResult> {
    if !req.input_glb.is_file() {
        return Err(T2aError::NotFound(format!(
            "GLB file not found: '{}'",
            req.input_glb.display()
        )));
    }
    if !req.ref_dir.is_dir() {
        return Err(T2aError::NotFound(format!(
            "reference view directory not found: '{}'",
            req.ref_dir.display()
        )));
    }

    let cand_dir = req.out_dir.join("candidate");
    require_disjoint_capture(&req.ref_dir, &cand_dir)?;
    let framing = load_framing_spec(&req)?;
    let cap_w = req
        .capture_res
        .unwrap_or(framing.capture_width)
        .clamp(256, 2048);
    let cap_h = req
        .capture_res
        .unwrap_or(framing.capture_height)
        .clamp(256, 2048);
    require_reference_capture_size(&req.ref_dir, cap_w, cap_h)?;

    fs::create_dir_all(&req.out_dir)?;
    let cand_opts = CaptureViewsOptions {
        width: cap_w,
        height: cap_h,
        framing_bounds: adjust_framing_bounds_for_target(
            &req.input_glb,
            req.target,
            framing.framing_bounds,
        ),
        use_web_gpu: framing.use_web_gpu,
        disable_synthetic_ao: framing.disable_synthetic_ao,
        timeout_ms: 120_000,
        ..CaptureViewsOptions::default()
    };
    capture_glb_views(&req.input_glb, &cand_dir, &cand_opts).await?;

    let thresholds = profile.thresholds();
    let scaled_ppd = DEFAULT_PPD * (f64::from(cap_w.max(128)) / 512.0);
    let asset_id = req
        .input_glb
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset")
        .to_string();
    let eval_opts = ParityEvalOptions {
        asset_id,
        target: req.target,
        ppd: scaled_ppd,
        gate_profile: Some(profile),
        ..ParityEvalOptions::default()
    };
    let qa_ref = req.ref_dir.clone();
    let qa_out = req.out_dir.clone();
    let document = tokio::task::spawn_blocking(move || {
        evaluate_parity_document(
            &qa_ref,
            &cand_dir,
            &qa_out,
            &thresholds,
            ParityComparisonMode::SameRenderer,
            &eval_opts,
        )
    })
    .await
    .map_err(|err| T2aError::Qa(format!("verify-glb parity task panicked: {err}")))??;

    let report_path = req.out_dir.join("parity-report.json");
    let sheet_path = req.out_dir.join("qa-contact-sheet.png");

    Ok(VerifyGlbResult {
        report: document.report,
        gate_profile: document.gate_profile,
        failed_views: document.failed_views,
        report_path,
        contact_sheet_path: sheet_path.is_file().then_some(sheet_path),
    })
}

#[cfg(test)]
#[path = "verify_glb_tests.rs"]
mod tests;
