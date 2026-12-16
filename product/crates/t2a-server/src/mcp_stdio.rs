use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};
use t2a_ir::design::{draft, revise};
use t2a_ir::{
    analyze_code_capabilities, build_recommended_options, hash_source_code,
    sanitize_entry_rel_path, validate_conversion_options,
};
use t2a_runtime::{verify_glb_against_reference, VerifyGlbRequest};
use t2a_types::{EngineTarget, JobEnqueueRequest, T2aError, T2aResult, TextureResolution};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};

use crate::mcp_bridge::{BridgeCommandRequest, BridgePermission, BridgeRole, PairRequest};
use crate::mcp_protocol::{
    get_mcp_prompt, mcp_prompt_definitions, mcp_resource_definitions, mcp_tool_definitions,
    read_mcp_resource, JsonRpcRequest, JsonRpcResponse, McpToolCallResult, ERR_INVALID_PARAMS,
    ERR_METHOD_NOT_FOUND, ERR_PARSE, MCP_PROTOCOL_VERSION, MCP_SERVER_NAME,
};
use crate::server::{AppState, ServerConfig};

pub async fn run_mcp_stdio(config: ServerConfig) -> T2aResult<()> {
    let state = Arc::new(AppState::from_config(&config)?);
    run_mcp_stdio_io(state, BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await
}

pub async fn run_mcp_stdio_io<R, W>(state: Arc<AppState>, mut reader: R, mut writer: W) -> T2aResult<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp_opt = match serde_json::from_str::<JsonRpcRequest>(trimmed) {
            Ok(req) => handle_rpc_request(&state, req).await,
            Err(err) => Some(JsonRpcResponse::err(Value::Null, ERR_PARSE, format!("parse error: {err}"), None)),
        };
        if let Some(resp) = resp_opt {
            writer.write_all(serde_json::to_string(&resp)?.as_bytes()).await?;
            writer.write_all(b"\n").await?;
            writer.flush().await?;
        }
    }
    Ok(())
}

pub async fn handle_rpc_request(state: &Arc<AppState>, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
    if req.id.is_none() || req.method == "notifications/initialized" {
        return None;
    }
    let id = req.id.unwrap_or(Value::Null);
    let params = req.params.unwrap_or(Value::Null);
    let resp = match req.method.as_str() {
        "initialize" => JsonRpcResponse::ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false }
                },
                "serverInfo": { "name": MCP_SERVER_NAME, "version": env!("CARGO_PKG_VERSION") }
            }),
        ),
        "ping" => JsonRpcResponse::ok(id, json!({})),
        "tools/list" => JsonRpcResponse::ok(id, json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => match params.get("name").and_then(Value::as_str) {
            Some(name) => {
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let res = dispatch_tool(state, name, args).await;
                JsonRpcResponse::ok(id, serde_json::to_value(res).unwrap_or(Value::Null))
            }
            None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing tool name", None),
        },
        "resources/list" => JsonRpcResponse::ok(id, json!({ "resources": mcp_resource_definitions() })),
        "resources/read" => match params.get("uri").and_then(Value::as_str) {
            Some(uri) => match read_mcp_resource(uri) {
                Some(content) => JsonRpcResponse::ok(id, content),
                None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, format!("unknown resource '{uri}'"), None),
            },
            None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing uri", None),
        },
        "prompts/list" => JsonRpcResponse::ok(id, json!({ "prompts": mcp_prompt_definitions() })),
        "prompts/get" => match params.get("name").and_then(Value::as_str) {
            Some(name) => match get_mcp_prompt(name, params.get("arguments")) {
                Some(prompt) => JsonRpcResponse::ok(id, prompt),
                None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, format!("unknown prompt '{name}'"), None),
            },
            None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing prompt name", None),
        },
        other => JsonRpcResponse::err(id, ERR_METHOD_NOT_FOUND, format!("method '{other}' not found"), None),
    };
    Some(resp)
}

async fn dispatch_tool(state: &Arc<AppState>, name: &str, args: Value) -> McpToolCallResult {
    let outcome = match name {
        "t2a_design_from_prompt" => tool_design_from_prompt(&args).await,
        "t2a_customize_character" => tool_customize_character(&args),
        "t2a_generate_material_3d" => tool_generate_material_3d(&args),
        "t2a_render_turnaround" => tool_render_turnaround(state, &args).await,
        "t2a_translate_export" => tool_translate_export(state, &args).await,
        "t2a_inspect_asset" => tool_inspect_asset(state, &args),
        "t2a_verify_quality" => tool_verify_quality(state, &args).await,
        "t2a_studio_pair" => tool_studio_pair(state, &args),
        "t2a_studio_control" => tool_studio_control(state, &args).await,
        other => Err(format!("unknown tool '{other}'")),
    };
    match outcome {
        Ok(val) => McpToolCallResult::ok_json(val),
        Err(msg) => McpToolCallResult::error(msg),
    }
}

async fn tool_design_from_prompt(args: &Value) -> Result<Value, String> {
    let prompt = args.get("prompt").and_then(Value::as_str).ok_or("prompt is required")?;
    let use_codex = args.get("useCodex").and_then(Value::as_bool).unwrap_or(false);
    let detailed = args.get("detailed").and_then(Value::as_bool).unwrap_or(true);
    let design = t2a_runtime::design::author(prompt, use_codex).await?;
    let active = if detailed { &design.model } else { &design.concept };
    let analysis = analyze_code_capabilities(active, "design.js").map_err(|e| e.to_string())?;
    let source_hash = hash_source_code(active, "design.js").map_err(|e| e.to_string())?;
    Ok(json!({ "summary": design.summary, "concept": design.concept, "model": design.model, "detailed": detailed, "sourceHash": source_hash, "analysis": analysis }))
}

fn tool_customize_character(args: &Value) -> Result<Value, String> {
    let base = if let Some(src) = args.get("sourceCode").and_then(Value::as_str) {
        src.replace("const DETAILED = true;", "const DETAILED = false;")
    } else {
        draft(args.get("prompt").and_then(Value::as_str).unwrap_or("teal explorer"))?.concept
    };
    let mut lines: Vec<String> = base.lines().map(ToString::to_string).collect();
    let idx = lines
        .iter()
        .position(|l| l.starts_with("const SPEC = ") && l.ends_with(';'))
        .ok_or("no const SPEC = {...}; line found in source")?;
    let raw_json = lines[idx].strip_prefix("const SPEC = ").and_then(|s| s.strip_suffix(';')).ok_or("invalid SPEC line")?;
    let mut spec: Value = serde_json::from_str(raw_json).map_err(|e| format!("invalid SPEC JSON: {e}"))?;
    if let Some(obj) = spec.as_object_mut() {
        for (arg_k, spec_k) in [
            ("build", "build"), ("primaryColor", "primary"), ("accentColor", "accent"),
            ("style", "style"), ("accessory", "accessory"),
        ] {
            if let Some(v) = args.get(arg_k).and_then(Value::as_str) { obj.insert(spec_k.into(), json!(v)); }
        }
        if let Some(v) = args.get("heightM").and_then(Value::as_f64) { obj.insert("height".into(), json!(v)); }
        if let Some(v) = args.get("seed").and_then(Value::as_u64) { obj.insert("seed".into(), json!(v)); }
    }
    lines[idx] = format!("const SPEC = {};", serde_json::to_string(&spec).map_err(|e| e.to_string())?);
    let revised = revise(&format!("{}\n", lines.join("\n")))?;
    Ok(json!({ "summary": revised.summary, "spec": spec, "concept": revised.concept, "model": revised.model }))
}

fn tool_generate_material_3d(args: &Value) -> Result<Value, String> {
    let preset = args.get("preset").and_then(Value::as_str).unwrap_or("mossy_stone");
    let orientation = args.get("orientation").and_then(Value::as_str).unwrap_or("floor");
    let tile_size_m = args.get("tileSizeM").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.25, 8.0);
    let roughness_contrast = args.get("roughnessContrast").and_then(Value::as_f64).unwrap_or(0.65).clamp(0.0, 1.0);
    let pom_depth = args.get("pomDepth").and_then(Value::as_f64).unwrap_or(0.04).clamp(0.0, 0.25);
    let hex_tiling = args.get("hexTiling").and_then(Value::as_bool).unwrap_or(true);
    let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(42);
    let (base_hex, accent_hex) = match preset {
        "cutaway_brick" => ("#8c4432", "#b8afa3"),
        "brushed_plates" => ("#596573", "#a2adb8"),
        "forest_floor" => ("#4a3728", "#4d6b3c"),
        _ => ("#5a605e", "#4b6e44"),
    };
    let spec = json!({ "preset": preset, "orientation": orientation, "tileSizeM": tile_size_m, "roughnessContrast": roughness_contrast, "pomDepth": pom_depth, "hexTiling": hex_tiling, "seed": seed });
    let rot_x = match orientation { "wall" => "Math.PI * 0.5", "ceiling" => "Math.PI", _ => "0" };
    let source = format!(
        "import * as THREE from \"three\";\nconst SPEC = {spec};\nconst DETAILED = true;\n\
         export function createScene() {{\n\
           const scene = new THREE.Scene(); const root = new THREE.Group(); root.name = \"T2A_Assembly\"; root.rotation.x = {rot_x};\n\
           const baseMat = new THREE.MeshStandardMaterial({{ color: \"{base_hex}\", roughness: 0.85, metalness: 0.08 }});\n\
           const detailMat = new THREE.MeshStandardMaterial({{ color: \"{accent_hex}\", roughness: Math.max(0.15, 0.85 - SPEC.roughnessContrast * 0.5), metalness: 0.12 }});\n\
           const slab = new THREE.Mesh(new THREE.BoxGeometry(SPEC.tileSizeM, 0.06, SPEC.tileSizeM), baseMat); slab.name = \"T2A_Part_Substrate\"; root.add(slab);\n\
           const layer = new THREE.Group(); layer.name = \"T2A_Part_MicroLayer\";\n\
           for (let i = 0; i < (DETAILED ? 16 : 6); i++) {{\n\
             const u = ((i * 37 + SPEC.seed) % 100) / 100 - 0.5; const v = ((i * 59 + SPEC.seed * 3) % 100) / 100 - 0.5;\n\
             const el = new THREE.Mesh(new THREE.BoxGeometry(0.12, SPEC.pomDepth + 0.02, 0.10), detailMat);\n\
             el.position.set(u * SPEC.tileSizeM * 0.82, 0.03 + SPEC.pomDepth * 0.5, v * SPEC.tileSizeM * 0.82); layer.add(el);\n\
           }}\n\
           root.add(layer); scene.add(root); return scene;\n\
         }}\n"
    );
    let analysis = analyze_code_capabilities(&source, "material_3d.js").map_err(|e| e.to_string())?;
    let source_hash = hash_source_code(&source, "material_3d.js").map_err(|e| e.to_string())?;
    Ok(json!({ "preset": preset, "orientation": orientation, "spec": spec, "layers": ["T2A_Part_Substrate", "T2A_Part_MicroLayer"], "sourceCode": source, "sourceHash": source_hash, "analysis": analysis }))
}

async fn tool_render_turnaround(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    let height_cm = args.get("heightCm").and_then(Value::as_f64).unwrap_or(168.0).clamp(50.0, 300.0);
    let head_ratio = args.get("headRatio").and_then(Value::as_f64).unwrap_or(6.55).clamp(2.0, 10.0);
    let title = args.get("title").and_then(Value::as_str).unwrap_or("Three2Asset Calibrated Turnaround");
    let head_mm = (height_cm * 10.0) / head_ratio;
    let landmarks: Vec<Value> = [
        ("Crown", 1.0), ("Eyeline", 150.9 / 168.0), ("Chin", 142.3 / 168.0), ("Shoulder", 138.8 / 168.0),
        ("Waist", 110.8 / 168.0), ("Hips", 95.5 / 168.0), ("Knee", 56.7 / 168.0), ("Ankle", 12.3 / 168.0), ("Sole", 0.0),
    ].into_iter().map(|(label, f)| json!({ "label": label, "cm": (height_cm * f * 10.0).round() / 10.0 })).collect();
    let mut captured_views = Vec::<String>::new();
    if let Some(job_id) = args.get("jobId").and_then(Value::as_str) {
        if let Ok(Some(job)) = state.jobs.get_enriched_job(job_id) { captured_views = job.artifact_files; }
    } else if args.get("renderLive").and_then(Value::as_bool).unwrap_or(false) {
        let src = args.get("sourceCode").and_then(Value::as_str).ok_or("sourceCode required for renderLive")?;
        let dir = PathBuf::from(args.get("outputDir").and_then(Value::as_str).ok_or("outputDir required for renderLive")?);
        captured_views = t2a_runtime::design::preview(src, &dir).await?.into_iter().map(|p| p.to_string_lossy().to_string()).collect();
    } else if let Some(src) = args.get("sourceCode").and_then(Value::as_str) {
        analyze_code_capabilities(src, "turnaround.js").map_err(|e| e.to_string())?;
    }
    Ok(json!({
        "title": title, "heightCm": height_cm, "headRatio": head_ratio,
        "headTicksMm": [0, (head_mm * 171.0 / 257.0).round(), head_mm.round()],
        "views": ["OrthoFront", "OrthoLeft", "OrthoRight", "OrthoBack"],
        "landmarks": landmarks, "capturedViews": captured_views
    }))
}

async fn tool_translate_export(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    let source = args.get("sourceCode").and_then(Value::as_str).ok_or("sourceCode is required")?;
    let entry_file = sanitize_entry_rel_path(args.get("entryFile").and_then(Value::as_str));
    let analysis = analyze_code_capabilities(source, &entry_file).map_err(|e| e.to_string())?;
    let mut options = build_recommended_options(&analysis);
    if let Some(arr) = args.get("targets").and_then(Value::as_array) {
        let parsed: Vec<EngineTarget> = arr.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
        if !parsed.is_empty() { options.targets = parsed; }
    }
    if let Some(res) = args.get("textureResolution").and_then(Value::as_u64) { options.resolution = TextureResolution::clamp_from_u32(res as u32); }
    if let Some(ao) = args.get("bakeAo").and_then(Value::as_bool) { options.bake_ao = ao; }
    if let Some(qa) = args.get("runParityQa").and_then(Value::as_bool) { options.run_parity_qa = qa; }
    let check = validate_conversion_options(&options);
    if !check.ok { return Err(check.issues.join("; ")); }
    let source_hash = hash_source_code(source, &entry_file).map_err(|e| e.to_string())?;
    if args.get("dryRun").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(json!({ "dryRun": true, "entryFile": entry_file, "sourceHash": source_hash, "analysis": analysis, "options": options }));
    }
    let rec = state.jobs.enqueue_with_files(
        JobEnqueueRequest { source_code: source.into(), entry_file: entry_file.clone(), options, extra_files: BTreeMap::new() },
        BTreeMap::new(),
    ).await.map_err(|e: T2aError| e.to_string())?;
    Ok(json!({ "jobId": rec.job_id, "status": rec.status, "stage": rec.stage, "entryFile": entry_file, "sourceHash": source_hash, "createdAtIso": rec.created_at_iso }))
}

fn tool_inspect_asset(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    if let Some(job_id) = args.get("jobId").and_then(Value::as_str) {
        let job = state.jobs.get_enriched_job(job_id).map_err(|e| e.to_string())?.ok_or_else(|| format!("job '{job_id}' not found"))?;
        return serde_json::to_value(job).map_err(|e| e.to_string());
    }
    let source = args.get("sourceCode").and_then(Value::as_str).ok_or("provide either sourceCode or jobId")?;
    let entry_file = sanitize_entry_rel_path(args.get("entryFile").and_then(Value::as_str));
    let analysis = analyze_code_capabilities(source, &entry_file).map_err(|e| e.to_string())?;
    let source_hash = hash_source_code(source, &entry_file).map_err(|e| e.to_string())?;
    Ok(json!({ "entryFile": entry_file, "sourceHash": source_hash, "analysis": analysis, "recommendedOptions": build_recommended_options(&analysis) }))
}

async fn tool_verify_quality(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    if let Some(job_id) = args.get("jobId").and_then(Value::as_str) {
        let job = state.jobs.get_enriched_job(job_id).map_err(|e| e.to_string())?.ok_or_else(|| format!("job '{job_id}' not found"))?;
        return Ok(json!({ "jobId": job_id, "status": job.job.status, "parityReport": job.parity_report, "artifacts": job.artifacts }));
    }
    let req = VerifyGlbRequest {
        input_glb: PathBuf::from(args.get("inputGlb").and_then(Value::as_str).ok_or("jobId or inputGlb required")?),
        ref_dir: PathBuf::from(args.get("refDir").and_then(Value::as_str).ok_or("refDir required")?),
        out_dir: PathBuf::from(args.get("outDir").and_then(Value::as_str).ok_or("outDir required")?),
        target: args.get("target").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or(EngineTarget::CanonicalGlb),
        framing_json: None,
        capture_res: args.get("captureRes").and_then(Value::as_u64).map(|v| v as u32),
    };
    let res = verify_glb_against_reference(req).await.map_err(|e| e.to_string())?;
    serde_json::to_value(res).map_err(|e| e.to_string())
}

fn tool_studio_pair(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    let parse_perm = |v: Option<&Value>| v.and_then(|x| serde_json::from_value::<BridgePermission>(x.clone()).ok());
    match args.get("action").and_then(Value::as_str).unwrap_or("status") {
        "start" => serde_json::to_value(state.mcp_bridge.start_pairing(parse_perm(args.get("permission")).unwrap_or(BridgePermission::Inspect))).map_err(|e| e.to_string()),
        "pair" => {
            let role = args.get("role").and_then(|v| serde_json::from_value::<BridgeRole>(v.clone()).ok()).unwrap_or(BridgeRole::Bridge);
            let nonce = args.get("nonce").and_then(Value::as_str).ok_or("nonce is required")?.into();
            let proof_hex = args.get("proofHex").and_then(Value::as_str).ok_or("proofHex is required")?.into();
            let res = state.mcp_bridge.pair(PairRequest { role, nonce, proof_hex }).map_err(|e| e.to_string())?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "set_permission" => serde_json::to_value(state.mcp_bridge.set_permission(parse_perm(args.get("permission")).ok_or("permission must be inspect or control")?)).map_err(|e| e.to_string()),
        "set_busy" => serde_json::to_value(state.mcp_bridge.set_studio_busy(args.get("busy").and_then(Value::as_bool).ok_or("busy boolean required")?)).map_err(|e| e.to_string()),
        "disconnect" => serde_json::to_value(state.mcp_bridge.disconnect()).map_err(|e| e.to_string()),
        "status" => serde_json::to_value(state.mcp_bridge.status()).map_err(|e| e.to_string()),
        other => Err(format!("unsupported pair action '{other}'")),
    }
}

async fn tool_studio_control(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    let req = BridgeCommandRequest {
        session_id: args.get("sessionId").and_then(Value::as_str).map(ToString::to_string),
        action: args.get("action").and_then(Value::as_str).ok_or("action is required")?.into(),
        payload: args.get("payload").cloned().unwrap_or(Value::Null),
        readonly: args.get("readonly").and_then(Value::as_bool),
    };
    let res = state.mcp_bridge.execute_command(req).await.map_err(|e| e.to_string())?;
    serde_json::to_value(res).map_err(|e| e.to_string())
}
