use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use t2a_types::{BlenderAuditReport, EngineTarget, T2aError, T2aResult};

pub use crate::blender_plan::{
    plan_export_partitions, ExportPartitionPlan, GltfpackPartitionJob,
};

pub const DEFAULT_WIN_BLENDER_52: &str =
    r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe";
pub const DEFAULT_WIN_BLENDER_53: &str =
    r"C:\Program Files\Blender Foundation\Blender 5.3\blender.exe";
const JSON_MARKER: &str = "@@JSON@@";

#[derive(Debug, Clone, Default)]
pub struct BlenderBridgeConfig {
    pub blender_path: Option<PathBuf>,
    pub workers_dir: Option<PathBuf>,
    pub gltfpack_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct BlenderConvertRequest {
    pub input_glb: PathBuf,
    pub out_dir: PathBuf,
    pub targets: Vec<EngineTarget>,
    pub roblox_studs: bool,
    pub roblox_max_res: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlenderConvertReport {
    pub ok: bool,
    pub blender_version: String,
    pub input: String,
    pub source: Value,
    pub targets: BTreeMap<String, Value>,
    pub roundtrip: BTreeMap<String, Value>,
}

#[derive(Debug, Clone)]
pub struct BlenderQuadBakeRequest {
    pub input_path: PathBuf,
    pub out_dir: PathBuf,
    pub target_faces: u32,
    pub resolution: u32,
    pub samples: u32,
    pub margin_px: u32,
    pub extrusion: f32,
    pub device: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlenderQuadBakeReport {
    pub ok: bool,
    pub device: String,
    pub high_faces: u32,
    pub high_tris: u32,
    pub quad_faces: u32,
    pub quad_tris: u32,
    pub quad_ratio: f64,
    pub extrusion: f64,
    pub res: u32,
    pub samples: u32,
    pub maps: BTreeMap<String, String>,
    pub output_glb: String,
}

#[derive(Debug, Clone)]
pub struct BlenderAuditRequest {
    pub input_path: PathBuf,
    pub out_json: Option<PathBuf>,
    pub profile: String,
    pub eps: f32,
    pub tol: f32,
    pub max_tris: u32,
    pub max_uv_overlap: f32,
    pub strict: bool,
}

impl BlenderAuditRequest {
    pub fn for_game(input_path: PathBuf) -> Self {
        Self {
            input_path,
            out_json: None,
            profile: "game".to_string(),
            eps: 0.001,
            tol: 0.002,
            max_tris: 300_000,
            max_uv_overlap: 10.0,
            strict: false,
        }
    }
}

fn find_in_path(exe_names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in exe_names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn discover_blender(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    if let Ok(env_val) = env::var("T2A_BLENDER_PATH") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let names: &[&str] = if cfg!(windows) {
        &["blender.exe", "blender"]
    } else {
        &["blender"]
    };
    if let Some(found) = find_in_path(names) {
        return Some(found);
    }
    if cfg!(windows) {
        for cand in [
            DEFAULT_WIN_BLENDER_52,
            DEFAULT_WIN_BLENDER_53,
            r"C:\Program Files\Blender Foundation\Blender 5.1\blender.exe",
            r"C:\Program Files\Blender Foundation\Blender 5.0\blender.exe",
        ] {
            let p = PathBuf::from(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn resolve_blender_script(script_name: &str, workers_dir: Option<&Path>) -> T2aResult<PathBuf> {
    if let Some(dir) = workers_dir {
        let cand = dir.join(script_name);
        if cand.is_file() {
            return Ok(cand);
        }
    }
    if let Ok(env_dir) = env::var("T2A_BLENDER_WORKERS_DIR") {
        let cand = PathBuf::from(env_dir.trim()).join(script_name);
        if cand.is_file() {
            return Ok(cand);
        }
    }
    let mut roots = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        roots.push(cwd);
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    for start in roots {
        for ancestor in start.ancestors() {
            let cand = ancestor
                .join("product")
                .join("workers")
                .join("blender")
                .join(script_name);
            if cand.is_file() {
                return Ok(cand);
            }
        }
    }
    Err(T2aError::NotFound(format!(
        "Blender worker script '{script_name}' not found under product/workers/blender"
    )))
}

pub fn parse_blender_json_marker<T: DeserializeOwned>(stdout: &str) -> T2aResult<T> {
    if let Some(idx) = stdout.rfind(JSON_MARKER) {
        let payload = &stdout[idx + JSON_MARKER.len()..];
        // WHY(compat): Blender C++ teardown appends trailing stdout text after `JSON_MARKER` on payloads exceeding 8 KiB.
        let mut stream = serde_json::Deserializer::from_str(payload).into_iter::<T>();
        if let Some(res) = stream.next() {
            return res.map_err(|err| {
                T2aError::Export(format!("failed to parse Blender @@JSON@@ payload: {err}"))
            });
        }
    }
    Err(T2aError::Export(
        "Blender script output did not contain @@JSON@@ marker".to_string(),
    ))
}

fn invoke_blender_script(
    config: &BlenderBridgeConfig,
    script_name: &str,
    script_args: &[String],
) -> T2aResult<(i32, String, String)> {
    let blender = discover_blender(config.blender_path.as_deref()).ok_or_else(|| {
        T2aError::NotFound(
            "Blender 5.2 binary not found in T2A_BLENDER_PATH, PATH, or default install dir"
                .to_string(),
        )
    })?;
    let script = resolve_blender_script(script_name, config.workers_dir.as_deref())?;
    let output = Command::new(&blender)
        .arg("--background")
        .arg("--factory-startup")
        .arg("--python")
        .arg(&script)
        .arg("--")
        .args(script_args)
        .output()
        .map_err(|err| {
            T2aError::Export(format!(
                "failed to launch Blender '{}': {err}",
                blender.display()
            ))
        })?;
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((code, stdout, stderr))
}

fn blender_target_slug(target: EngineTarget) -> Option<&'static str> {
    match target {
        EngineTarget::Ue5 => Some("ue5"),
        EngineTarget::Unity => Some("unity"),
        EngineTarget::Godot => Some("godot"),
        EngineTarget::Roblox => Some("roblox"),
        EngineTarget::Usdz => Some("usdz"),
        EngineTarget::CanonicalGlb | EngineTarget::Web | EngineTarget::R3f => None,
    }
}

fn push_kv(args: &mut Vec<String>, key: &str, val: impl Into<String>) {
    args.push(key.to_string());
    args.push(val.into());
}

pub fn run_blender_convert_engines(
    config: &BlenderBridgeConfig,
    req: &BlenderConvertRequest,
) -> T2aResult<BlenderConvertReport> {
    let slugs: Vec<&str> = req.targets.iter().filter_map(|t| blender_target_slug(*t)).collect();
    if slugs.is_empty() {
        return Err(T2aError::Validation(
            "run_blender_convert_engines requires at least one Blender target".to_string(),
        ));
    }
    fs::create_dir_all(&req.out_dir)?;
    let mut args = Vec::new();
    push_kv(&mut args, "--input", req.input_glb.to_string_lossy().as_ref());
    push_kv(&mut args, "--out-dir", req.out_dir.to_string_lossy().as_ref());
    push_kv(&mut args, "--targets", slugs.join(","));
    push_kv(&mut args, "--roblox-max-res", req.roblox_max_res.to_string());
    if req.roblox_studs {
        args.push("--roblox-studs".to_string());
    }
    if let Some(gp) = &config.gltfpack_path {
        push_kv(&mut args, "--gltfpack", gp.to_string_lossy().as_ref());
    }
    let (code, stdout, stderr) = invoke_blender_script(config, "convert_engines.py", &args)?;
    let report: BlenderConvertReport = parse_blender_json_marker(&stdout).map_err(|err| {
        T2aError::Export(format!(
            "convert_engines.py failed (exit {code}): {err}; stderr={}",
            stderr.trim()
        ))
    })?;
    if code != 0 || !report.ok {
        return Err(T2aError::Export(format!(
            "convert_engines.py reported failure (exit {code}, ok={}): {}",
            report.ok,
            stderr.trim()
        )));
    }
    Ok(report)
}

pub fn run_blender_quad_clay_bake(
    config: &BlenderBridgeConfig,
    req: &BlenderQuadBakeRequest,
) -> T2aResult<BlenderQuadBakeReport> {
    fs::create_dir_all(&req.out_dir)?;
    let mut args = Vec::new();
    push_kv(&mut args, "--input", req.input_path.to_string_lossy().as_ref());
    push_kv(&mut args, "--out-dir", req.out_dir.to_string_lossy().as_ref());
    push_kv(&mut args, "--target-faces", req.target_faces.to_string());
    push_kv(&mut args, "--res", req.resolution.to_string());
    push_kv(&mut args, "--samples", req.samples.to_string());
    push_kv(&mut args, "--margin-px", req.margin_px.to_string());
    push_kv(&mut args, "--extrusion", format!("{}", req.extrusion));
    push_kv(&mut args, "--device", req.device.clone());
    let (code, stdout, stderr) = invoke_blender_script(config, "quad_clay_bake.py", &args)?;
    let report: BlenderQuadBakeReport = parse_blender_json_marker(&stdout).map_err(|err| {
        T2aError::Export(format!(
            "quad_clay_bake.py failed (exit {code}): {err}; stderr={}",
            stderr.trim()
        ))
    })?;
    if code != 0 || !report.ok {
        return Err(T2aError::Export(format!(
            "quad_clay_bake.py reported failure (exit {code}): {}",
            stderr.trim()
        )));
    }
    Ok(report)
}

pub fn run_blender_asset_audit(
    config: &BlenderBridgeConfig,
    req: &BlenderAuditRequest,
) -> T2aResult<BlenderAuditReport> {
    let mut args = Vec::new();
    push_kv(&mut args, "--input", req.input_path.to_string_lossy().as_ref());
    push_kv(&mut args, "--profile", req.profile.clone());
    push_kv(&mut args, "--eps", format!("{}", req.eps));
    push_kv(&mut args, "--tol", format!("{}", req.tol));
    push_kv(&mut args, "--max-tris", req.max_tris.to_string());
    push_kv(&mut args, "--max-uv-overlap", format!("{}", req.max_uv_overlap));
    if let Some(out) = &req.out_json {
        push_kv(&mut args, "--out", out.to_string_lossy().as_ref());
    }
    if req.strict {
        args.push("--strict".to_string());
    }
    let (code, stdout, stderr) = invoke_blender_script(config, "asset_audit.py", &args)?;
    let report: BlenderAuditReport = parse_blender_json_marker(&stdout).map_err(|err| {
        T2aError::Export(format!(
            "asset_audit.py failed (exit {code}): {err}; stderr={}",
            stderr.trim()
        ))
    })?;
    if req.strict && (code != 0 || !report.pass) {
        return Err(T2aError::Qa(format!(
            "asset_audit.py strict audit failed: errors={:?}",
            report.errors
        )));
    }
    Ok(report)
}
