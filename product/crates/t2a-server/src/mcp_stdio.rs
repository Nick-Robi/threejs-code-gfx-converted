use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};
use serde_json::{json, Value};
use t2a_ir::{analyze_code_capabilities, build_recommended_options, design::{draft, revise}, flagship::{build_from_spec, draft_flagship, interpret_flagship, FlagshipSpec}, hash_source_code, sanitize_entry_rel_path, validate_conversion_options};
use t2a_runtime::{compose_turnaround_from_dir, run_flagship_pipeline, verify_glb_against_reference, FlagshipRunRequest, TurnaroundComposeRequest, VerifyGlbRequest};
use t2a_types::{EngineTarget, JobEnqueueRequest, T2aError, T2aResult, TextureResolution};
use tokio::{io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader}, net::TcpStream};
use crate::mcp_bridge::{BridgeCommandRequest, BridgeRole, PairRequest};
use crate::mcp_protocol::{checked_seed, checked_targets, get_mcp_prompt, mcp_prompt_definitions, mcp_resource_definitions, mcp_tool_definitions, read_mcp_resource, JsonRpcRequest, JsonRpcResponse, McpToolCallResult, ERR_INVALID_PARAMS, ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_PARSE, JSONRPC_VERSION, MCP_PROTOCOL_VERSION, MCP_SERVER_NAME};
use crate::server::{AppState, ServerConfig};

pub async fn run_mcp_stdio(config: ServerConfig) -> T2aResult<()> {
    let state = Arc::new(AppState::from_config(&config)?);
    run_mcp_stdio_io(state, BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await
}
fn parse_strict_jsonrpc(raw: &str) -> Result<JsonRpcRequest, Box<JsonRpcResponse>> {
    let val: Value = serde_json::from_str(raw).map_err(|err| Box::new(JsonRpcResponse::err(Value::Null, ERR_PARSE, format!("parse error: {err}"), None)))?;
    let Some(obj) = val.as_object() else { return Err(Box::new(JsonRpcResponse::err(Value::Null, ERR_INVALID_REQUEST, "invalid JSON-RPC request: expected object", None))); };
    let id_opt = match obj.get("id") {
        None => None,
        Some(v @ (Value::String(_) | Value::Number(_) | Value::Null)) => Some(v.clone()),
        Some(_) => return Err(Box::new(JsonRpcResponse::err(Value::Null, ERR_INVALID_REQUEST, "invalid JSON-RPC request: id must be a string, number, or null", None))),
    };
    let err_id = id_opt.clone().unwrap_or(Value::Null);
    if obj.get("jsonrpc").and_then(Value::as_str) != Some(JSONRPC_VERSION) { return Err(Box::new(JsonRpcResponse::err(err_id, ERR_INVALID_REQUEST, "invalid JSON-RPC request: jsonrpc must be '2.0'", None))); }
    let Some(method) = obj.get("method").and_then(Value::as_str).filter(|m| !m.trim().is_empty()) else { return Err(Box::new(JsonRpcResponse::err(err_id, ERR_INVALID_REQUEST, "invalid JSON-RPC request: method must be a non-empty string", None))); };
    if let Some(p) = obj.get("params") { if !(p.is_object() || p.is_array()) { return Err(Box::new(JsonRpcResponse::err(err_id, ERR_INVALID_REQUEST, "invalid JSON-RPC request: params must be an object or array", None))); } }
    Ok(JsonRpcRequest { jsonrpc: JSONRPC_VERSION.into(), id: id_opt, method: method.into(), params: obj.get("params").cloned() })
}
pub async fn run_mcp_stdio_io<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(state: Arc<AppState>, mut reader: R, mut writer: W) -> T2aResult<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 { break; }
        let trimmed = line.trim();
        if trimmed.is_empty() { continue; }
        let resp_opt = match parse_strict_jsonrpc(trimmed) { Ok(req) => handle_rpc_request(&state, req).await, Err(resp) => Some(*resp) };
        if let Some(resp) = resp_opt {
            writer.write_all(serde_json::to_string(&resp)?.as_bytes()).await?;
            writer.write_all(b"\n").await?; writer.flush().await?;
        }
    }
    Ok(())
}
pub async fn handle_rpc_request(state: &Arc<AppState>, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
    if matches!(req.id, Some(Value::Bool(_) | Value::Array(_) | Value::Object(_))) { return Some(JsonRpcResponse::err(Value::Null, ERR_INVALID_REQUEST, "id must be a string, number, or null", None)); }
    if req.jsonrpc != JSONRPC_VERSION { return Some(JsonRpcResponse::err(req.id.unwrap_or(Value::Null), ERR_INVALID_REQUEST, "jsonrpc must be '2.0'", None)); }
    if req.method.trim().is_empty() { return Some(JsonRpcResponse::err(req.id.unwrap_or(Value::Null), ERR_INVALID_REQUEST, "method must be a non-empty string", None)); }
    if req.params.as_ref().is_some_and(|p| !(p.is_object() || p.is_array())) { return Some(JsonRpcResponse::err(req.id.unwrap_or(Value::Null), ERR_INVALID_REQUEST, "params must be an object or array", None)); }
    if req.id.is_none() || req.method == "notifications/initialized" { return None; }
    let (id, params) = (req.id.unwrap_or(Value::Null), req.params.unwrap_or(Value::Null));
    let resp = match req.method.as_str() {
        "initialize" => JsonRpcResponse::ok(id, json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": { "tools": { "listChanged": false }, "resources": { "subscribe": false, "listChanged": false }, "prompts": { "listChanged": false } },
            "serverInfo": { "name": MCP_SERVER_NAME, "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => JsonRpcResponse::ok(id, json!({})),
        "tools/list" => JsonRpcResponse::ok(id, json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => match params.get("name").and_then(Value::as_str) {
            Some(name) => JsonRpcResponse::ok(id, serde_json::to_value(dispatch_tool(state, name, params.get("arguments").cloned().unwrap_or_else(|| json!({}))).await).unwrap_or(Value::Null)),
            None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing tool name", None),
        },
        "resources/list" => JsonRpcResponse::ok(id, json!({ "resources": mcp_resource_definitions() })),
        "resources/read" => match params.get("uri").and_then(Value::as_str) {
            Some(uri) => match read_mcp_resource(uri) { Some(c) => JsonRpcResponse::ok(id, c), None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, format!("unknown resource '{uri}'"), None) },
            None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing uri", None),
        },
        "prompts/list" => JsonRpcResponse::ok(id, json!({ "prompts": mcp_prompt_definitions() })),
        "prompts/get" => match params.get("name").and_then(Value::as_str) {
            Some(name) => match get_mcp_prompt(name, params.get("arguments")) { Some(p) => JsonRpcResponse::ok(id, p), None => JsonRpcResponse::err(id, ERR_INVALID_PARAMS, format!("unknown prompt '{name}'"), None) },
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
        "t2a_studio_pair" => tool_studio_pair(state, &args).await,
        "t2a_studio_command" | "t2a_studio_control" => tool_studio_control(state, &args).await,
        "t2a_run_nedo_cloth" => tool_run_nedo_cloth(&args).await,
        other => Err(format!("unknown tool '{other}'")),
    };
    match outcome { Ok(val) => McpToolCallResult::ok_json(val), Err(msg) => McpToolCallResult::error(msg) }
}
fn merge_json(dst: &mut Value, patch: &Value) {
    if let (Some(d), Some(p)) = (dst.as_object_mut(), patch.as_object()) {
        for (k, v) in p { if v.is_object() { merge_json(d.entry(k.clone()).or_insert_with(|| json!({})), v); } else { d.insert(k.clone(), v.clone()); } }
    }
}
fn extract_spec_line(src: &str) -> Result<(Vec<String>, usize, &str), String> {
    let lines: Vec<String> = src.lines().map(ToString::to_string).collect();
    let idx = lines.iter().position(|l| l.starts_with("const SPEC = ") && l.ends_with(';')).ok_or("no const SPEC = {...}; line found in source")?;
    let raw = src.lines().nth(idx).and_then(|l| l.strip_prefix("const SPEC = ")).and_then(|s| s.strip_suffix(';')).ok_or("invalid SPEC line")?;
    Ok((lines, idx, raw))
}
fn parse_spec_arg(args: &Value, default_prompt: Option<&str>) -> Result<FlagshipSpec, String> {
    let base = args.get("prompt").and_then(Value::as_str).or(default_prompt).map(interpret_flagship).unwrap_or_default();
    let Some(patch) = args.get("spec") else { return Ok(base); };
    let mut val = serde_json::to_value(&base).map_err(|e| e.to_string())?;
    merge_json(&mut val, patch);
    serde_json::from_value(val).map_err(|e| format!("invalid FlagshipSpec: {e}"))
}
async fn tool_design_from_prompt(args: &Value) -> Result<Value, String> {
    let prompt = args.get("prompt").and_then(Value::as_str).ok_or("prompt is required")?;
    let (use_codex, detailed) = (args.get("useCodex").and_then(Value::as_bool).unwrap_or(false), args.get("detailed").and_then(Value::as_bool).unwrap_or(true));
    if use_codex || args.get("engine").and_then(Value::as_str).is_some_and(|e| e.eq_ignore_ascii_case("legacy")) {
        let design = t2a_runtime::design::author(prompt, use_codex).await?;
        let active = if detailed { &design.model } else { &design.concept };
        let (analysis, source_hash) = (analyze_code_capabilities(active, "design.js").map_err(|e| e.to_string())?, hash_source_code(active, "design.js").map_err(|e| e.to_string())?);
        return Ok(json!({ "engine": "legacy", "summary": design.summary, "concept": design.concept, "model": design.model, "detailed": detailed, "sourceHash": source_hash, "analysis": analysis }));
    }
    let design = draft_flagship(prompt)?;
    let active = if detailed { &design.model } else { &design.concept };
    let (analysis, source_hash) = (analyze_code_capabilities(active, "design.js").map_err(|e| e.to_string())?, hash_source_code(active, "design.js").map_err(|e| e.to_string())?);
    Ok(json!({ "engine": "flagship", "spec": design.spec, "concept": design.concept, "model": design.model, "summary": design.summary, "archetype": design.spec.preset, "category": design.spec.category, "artStyle": design.spec.art_style, "detailed": detailed, "sourceHash": source_hash, "analysis": analysis }))
}
fn customize_legacy(args: &Value) -> Result<Value, String> {
    let base = match args.get("sourceCode").and_then(Value::as_str) { Some(src) => src.replace("const DETAILED = true;", "const DETAILED = false;"), None => draft(args.get("prompt").and_then(Value::as_str).unwrap_or("teal explorer"))?.concept };
    let (mut lines, idx, raw_json) = extract_spec_line(&base)?;
    let mut spec: Value = serde_json::from_str(raw_json).map_err(|e| format!("invalid SPEC JSON: {e}"))?;
    if let Some(obj) = spec.as_object_mut() {
        for (k, sk) in [("build", "build"), ("primaryColor", "primary"), ("accentColor", "accent"), ("style", "style"), ("accessory", "accessory")] { if let Some(v) = args.get(k).and_then(Value::as_str) { obj.insert(sk.into(), json!(v)); } }
        if let Some(v) = args.get("heightM").and_then(Value::as_f64) { obj.insert("height".into(), json!(v)); }
        if let Some(v) = checked_seed(args)? { obj.insert("seed".into(), json!(v)); }
    }
    lines[idx] = format!("const SPEC = {};", serde_json::to_string(&spec).map_err(|e| e.to_string())?);
    let revised = revise(&format!("{}\n", lines.join("\n")))?;
    Ok(json!({ "engine": "legacy", "summary": revised.summary, "spec": spec, "concept": revised.concept, "model": revised.model }))
}
fn tool_customize_character(args: &Value) -> Result<Value, String> {
    if args.get("engine").and_then(Value::as_str).is_some_and(|e| e.eq_ignore_ascii_case("legacy")) { return customize_legacy(args); }
    let base = if let Some(src) = args.get("sourceCode").and_then(Value::as_str) {
        let (_, _, raw) = extract_spec_line(src)?;
        match serde_json::from_str::<FlagshipSpec>(raw) { Ok(fs) => fs, Err(_) => return customize_legacy(args) }
    } else { interpret_flagship(args.get("prompt").and_then(Value::as_str).unwrap_or("anime vanguard character")) };
    let mut val = serde_json::to_value(&base).map_err(|e| e.to_string())?;
    if let Some(patch) = args.get("spec") { merge_json(&mut val, patch); }
    let mut spec: FlagshipSpec = serde_json::from_value(val).map_err(|e| format!("invalid FlagshipSpec patch: {e}"))?;
    let overrides: [(&str, &mut String); 18] = [
        ("preset", &mut spec.preset), ("artStyle", &mut spec.art_style), ("build", &mut spec.build),
        ("hairStyle", &mut spec.wardrobe.hair_style), ("headwear", &mut spec.wardrobe.headwear), ("top", &mut spec.wardrobe.top),
        ("outerwear", &mut spec.wardrobe.outerwear), ("bottom", &mut spec.wardrobe.bottom), ("footwear", &mut spec.wardrobe.footwear),
        ("accessory", &mut spec.wardrobe.accessory), ("lightingMood", &mut spec.shading.lighting_mood), ("clothPreset", &mut spec.physics.cloth_preset),
        ("primaryColor", &mut spec.palette.primary), ("secondaryColor", &mut spec.palette.secondary), ("accentColor", &mut spec.palette.accent),
        ("hairColor", &mut spec.palette.hair), ("eyeColor", &mut spec.palette.eye), ("skinColor", &mut spec.palette.skin),
    ];
    for (k, dst) in overrides { if let Some(v) = args.get(k).and_then(Value::as_str) { *dst = v.into(); } }
    let height = args.get("heightM").and_then(Value::as_f64);
    if let Some(v) = height { spec.height = v.clamp(1.45, 2.10) as f32; }
    if let Some(v) = args.get("headRatio").and_then(Value::as_f64) { spec.head_ratio = (v as f32).clamp(5.5, 8.0); }
    if let Some(v) = args.get("outlineWidth").and_then(Value::as_f64) { spec.shading.outline_width = (v as f32).clamp(0.0, 0.008); }
    if let Some(v) = args.get("animeFaceNormals").and_then(Value::as_f64) { spec.shading.anime_face_normals = (v as f32).clamp(0.0, 1.0); }
    if let Some(v) = checked_seed(args)? { spec.seed = v; }
    let mut design = build_from_spec(&spec)?;
    if let Some(requested) = height.filter(|v| !(1.45..=2.10).contains(v)) {
        design.summary.push_str(&format!(" Adjusted heightM from {requested} to {:.2} m for the flagship character.", spec.height));
    }
    Ok(json!({ "engine": "flagship", "summary": design.summary, "spec": design.spec, "concept": design.concept, "model": design.model, "archetype": design.spec.preset, "category": design.spec.category, "artStyle": design.spec.art_style }))
}
fn orient_material_js(src: &str, orientation: &str) -> String {
    let rot = match orientation { "wall" => "Math.PI / 2", "ceiling" => "Math.PI", _ => return src.to_string() };
    let body = format!("const scene = buildFlagshipAsset(THREE, SPEC, DETAILED);\n  const root = scene.getObjectByName(\"T2A_Assembly\");\n  if (root) {{ root.rotation.x = {rot}; root.userData.orientation = \"{orientation}\"; }}\n  scene.updateMatrixWorld(true);\n  return scene;");
    src.replace("return buildFlagshipAsset(THREE, SPEC, DETAILED);", &body)
}
fn tool_generate_material_3d(args: &Value) -> Result<Value, String> {
    let raw = args.get("preset").and_then(Value::as_str).unwrap_or("mossy_cobblestone");
    let preset = match raw { "mossy_stone" => "mossy_cobblestone", "brushed_plates" => "scifi_hull", other => other };
    if !matches!(preset, "mossy_cobblestone" | "forest_floor" | "cutaway_brick" | "scifi_hull" | "anime_plaid") { return Err(format!("unsupported material preset '{raw}'")); }
    let orientation = args.get("orientation").and_then(Value::as_str).unwrap_or("floor");
    if !matches!(orientation, "floor" | "wall" | "ceiling") { return Err(format!("unsupported orientation '{orientation}'; expected floor, wall, or ceiling")); }
    let mut spec = FlagshipSpec { category: "material".into(), art_style: if preset == "anime_plaid" { "anime" } else { "stylized" }.into(), preset: preset.into(), seed: checked_seed(args)?.unwrap_or(42), ..FlagshipSpec::default() };
    for (k, dst) in [("primaryColor", &mut spec.palette.primary), ("secondaryColor", &mut spec.palette.secondary), ("accentColor", &mut spec.palette.accent)] { if let Some(v) = args.get(k).and_then(Value::as_str) { *dst = v.into(); } }
    let design = build_from_spec(&spec)?;
    let (concept, model) = (orient_material_js(&design.concept, orientation), orient_material_js(&design.model, orientation));
    let (analysis, source_hash) = (analyze_code_capabilities(&model, "material_3d.js").map_err(|e| e.to_string())?, hash_source_code(&model, "material_3d.js").map_err(|e| e.to_string())?);
    Ok(json!({ "preset": preset, "orientation": orientation, "spec": design.spec, "summary": design.summary, "layers": ["T2A_Layer_Base", "T2A_Layer_Mid", "T2A_Layer_Top"], "concept": concept, "model": model, "sourceCode": model, "sourceHash": source_hash, "analysis": analysis }))
}
fn validate_turnaround_views_dir(views_dir: &Path) -> Result<Vec<String>, String> {
    if !views_dir.is_dir() { return Err(format!("turnaround viewsDir does not exist or is not a directory: {}", views_dir.display())); }
    let roots = [views_dir.join("lit"), views_dir.to_path_buf()];
    let slots = [
        ["view_00.png", "front.png", "ortho_front.png"], ["view_01.png", "back.png", "ortho_back.png"],
        ["view_02.png", "left.png", "ortho_left.png"], ["view_03.png", "right.png", "ortho_right.png"],
    ];
    let mut found = Vec::with_capacity(4);
    for names in slots {
        let Some(path) = roots.iter().flat_map(|r| names.iter().map(move |n| r.join(n))).find(|p| p.is_file()) else { continue; };
        let bytes = std::fs::read(&path).map_err(|e| format!("unreadable turnaround view {}: {e}", path.display()))?;
        t2a_runtime::decode_and_validate_png(&bytes).map_err(|e| format!("invalid PNG turnaround view {}: {e}", path.display()))?;
        found.push(path.to_string_lossy().into_owned());
    }
    if found.len() < 4 { return Err(format!("turnaround requires 4 cardinal PNG views (view_00.png..view_03.png) in {}, found {}", views_dir.display(), found.len())); }
    Ok(found)
}
fn is_rendered_frame(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    match parts.as_slice() {
        ["qa-work", "ref" | "candidate", "lit" | "alpha" | "albedo" | "normal", file] => {
            file.strip_prefix("view_").and_then(|v| v.strip_suffix(".png"))
                .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()) && n < "14")
        }
        ["renders", "hero_three_quarter.png" | "macro_detail.png" | "macro_raking_normal.png"] => true,
        _ => false,
    }
}

async fn tool_render_turnaround(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    let height_cm = args.get("heightCm").and_then(Value::as_f64).unwrap_or(168.0).clamp(50.0, 300.0);
    let head_ratio = args.get("headRatio").and_then(Value::as_f64).unwrap_or(6.55).clamp(2.0, 10.0);
    let (title, head_mm) = (args.get("title").and_then(Value::as_str).unwrap_or("Three2Asset Calibrated Turnaround"), (height_cm * 10.0) / head_ratio);
    let landmarks: Vec<Value> = [("Crown", 1.0), ("Eyeline", 150.9 / 168.0), ("Chin", 142.3 / 168.0), ("Shoulder", 138.8 / 168.0), ("Waist", 110.8 / 168.0), ("Hips", 95.5 / 168.0), ("Knee", 56.7 / 168.0), ("Ankle", 12.3 / 168.0), ("Sole", 0.0)]
        .into_iter().map(|(l, f)| json!({ "label": l, "cm": (height_cm * f * 10.0).round() / 10.0 })).collect();
    let mut captured_views = Vec::<String>::new();
    if let Some(value) = args.get("jobId") {
        let job_id = value.as_str().filter(|s| !s.trim().is_empty()).ok_or("jobId must be a non-empty string")?;
        let job = state.jobs.get_enriched_job(job_id).map_err(|e| e.to_string())?
            .ok_or_else(|| format!("job '{job_id}' not found"))?;
        captured_views = job.artifact_files.into_iter().filter(|p| is_rendered_frame(p)).collect();
    } else if args.get("renderLive").and_then(Value::as_bool).unwrap_or(false) {
        let src = args.get("sourceCode").and_then(Value::as_str).ok_or("sourceCode required for renderLive")?;
        let dir = PathBuf::from(args.get("outputDir").and_then(Value::as_str).ok_or("outputDir required for renderLive")?);
        captured_views = t2a_runtime::design::preview(src, &dir).await?.into_iter().map(|p| p.to_string_lossy().into_owned()).collect();
    } else if let Some(src) = args.get("sourceCode").and_then(Value::as_str) {
        analyze_code_capabilities(src, "turnaround.js").map_err(|e| e.to_string())?;
    }
    let validated_views_dir = if let Some(raw_vd) = args.get("viewsDir") {
        let vd = raw_vd.as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("viewsDir must be a non-empty directory path")?;
        let valid_paths = validate_turnaround_views_dir(Path::new(vd))?;
        if captured_views.is_empty() { captured_views = valid_paths; }
        Some(PathBuf::from(vd))
    } else { None };
    let mut payload = json!({ "title": title, "heightCm": height_cm, "headRatio": head_ratio, "headTicksMm": [0, (head_mm * 171.0 / 257.0).round(), head_mm.round()], "views": ["OrthoFront", "OrthoLeft", "OrthoRight", "OrthoBack"], "landmarks": landmarks, "capturedViews": captured_views });
    if let (Some(vd), Some(out_png)) = (validated_views_dir, args.get("outputPng").and_then(Value::as_str)) {
        let res = compose_turnaround_from_dir(&TurnaroundComposeRequest {
            views_dir: vd, output_png: PathBuf::from(out_png), title: title.into(), height_cm, head_ratio,
            triangle_count: args.get("triangleCount").and_then(Value::as_u64).unwrap_or(0) as u32,
            bone_count: args.get("boneCount").and_then(Value::as_u64).unwrap_or(0) as u32, palette: Vec::new(),
        }).map_err(|e| e.to_string())?;
        if let Some(obj) = payload.as_object_mut() {
            for (k, v) in [("outputPng", json!(res.output_png)), ("width", json!(res.width)), ("height", json!(res.height)), ("viewsLoaded", json!(res.views_loaded))] { obj.insert(k.into(), v); }
        }
    }
    Ok(payload)
}
async fn tool_run_nedo_cloth(args: &Value) -> Result<Value, String> {
    let mut spec = parse_spec_arg(args, None)?;
    if let Some(cp) = args.get("clothPreset").and_then(Value::as_str) { spec.physics.cloth_preset = cp.into(); }
    let wind = args.get("wind").and_then(Value::as_array).filter(|a| a.len() == 3).and_then(|a| Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32]));
    if let Some(w) = wind { spec.physics.wind = w; }
    let steps = args.get("steps").and_then(Value::as_u64).map(|s| s as u32).unwrap_or(28);
    let destination = args.get("outDir").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    // WHY(platform): The detailed conversion overflows the Windows CLI main thread stack in debug builds.
    let outcome = tokio::spawn(async move {
        let out_dir = destination.as_deref();
        t2a_runtime::simulate_nedo_cloth_for_spec(&spec, steps, wind, out_dir).await
    }).await.map_err(|e| format!("NeDO task failed: {e}"))?.map_err(|e| e.to_string())?;
    serde_json::to_value(outcome).map_err(|e| e.to_string())
}
async fn tool_translate_export(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    let targets = checked_targets(args)?;
    let design_requested = args.get("prompt").is_some() || args.get("spec").is_some();
    let vrm_requested = args.get("exportVrm").and_then(Value::as_bool).unwrap_or(false);
    if args.get("sourceCode").is_some() && (design_requested || vrm_requested) {
        return Err("sourceCode cannot be combined with prompt, spec or exportVrm=true. Use a separate flagship export for VRM.".into());
    }
    if design_requested || (vrm_requested && args.get("outDir").is_some()) {
        let mut req = FlagshipRunRequest { spec: parse_spec_arg(args, None)?, ..FlagshipRunRequest::default() };
        if let Some(t) = targets { req.targets = t; }
        if let Some(res) = args.get("textureResolution").and_then(Value::as_u64) { req.resolution = TextureResolution::clamp_from_u32(res as u32); }
        if let Some(cap) = args.get("captureRes").and_then(Value::as_u64) { req.capture_res = cap as u32; }
        for (k, dst) in [("detailed", &mut req.detailed), ("exportVrm", &mut req.export_vrm), ("exportPhysicsPacks", &mut req.export_physics_packs), ("exportRiggedGlb", &mut req.export_rigged_glb), ("runNedoDrape", &mut req.run_nedo_drape), ("renderTurnaround", &mut req.render_turnaround), ("bakeAo", &mut req.bake_ao), ("runParityQa", &mut req.run_parity_qa)] {
            if let Some(v) = args.get(k).and_then(Value::as_bool) { *dst = v; }
        }
        if args.get("dryRun").and_then(Value::as_bool).unwrap_or(false) {
            let design = build_from_spec(&req.spec)?;
            return Ok(json!({ "dryRun": true, "mode": "flagship", "spec": design.spec, "summary": design.summary, "targets": req.targets }));
        }
        req.out_dir = PathBuf::from(args.get("outDir").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or("outDir is required for flagship export")?);
        return serde_json::to_value(run_flagship_pipeline(req).await.map_err(|e| e.to_string())?).map_err(|e| e.to_string());
    }
    let source = args.get("sourceCode").and_then(Value::as_str).ok_or("sourceCode, prompt, or spec is required")?;
    let entry_file = sanitize_entry_rel_path(args.get("entryFile").and_then(Value::as_str));
    let analysis = analyze_code_capabilities(source, &entry_file).map_err(|e| e.to_string())?;
    let mut options = build_recommended_options(&analysis);
    if let Some(t) = targets { options.targets = t; }
    if let Some(res) = args.get("textureResolution").and_then(Value::as_u64) { options.resolution = TextureResolution::clamp_from_u32(res as u32); }
    if let Some(ao) = args.get("bakeAo").and_then(Value::as_bool) { options.bake_ao = ao; }
    if let Some(qa) = args.get("runParityQa").and_then(Value::as_bool) { options.run_parity_qa = qa; }
    let check = validate_conversion_options(&options);
    if !check.ok { return Err(check.issues.join("; ")); }
    let source_hash = hash_source_code(source, &entry_file).map_err(|e| e.to_string())?;
    if args.get("dryRun").and_then(Value::as_bool).unwrap_or(false) { return Ok(json!({ "dryRun": true, "entryFile": entry_file, "sourceHash": source_hash, "analysis": analysis, "options": options })); }
    let rec = state.jobs.enqueue_with_files(JobEnqueueRequest { source_code: source.into(), entry_file: entry_file.clone(), options, extra_files: BTreeMap::new() }, BTreeMap::new()).await.map_err(|e: T2aError| e.to_string())?;
    Ok(json!({ "jobId": rec.job_id, "status": rec.status, "stage": rec.stage, "entryFile": entry_file, "sourceHash": source_hash, "createdAtIso": rec.created_at_iso }))
}
fn tool_inspect_asset(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    if let Some(job_id) = args.get("jobId").and_then(Value::as_str) {
        return serde_json::to_value(state.jobs.get_enriched_job(job_id).map_err(|e| e.to_string())?.ok_or_else(|| format!("job '{job_id}' not found"))?).map_err(|e| e.to_string());
    }
    let source = args.get("sourceCode").and_then(Value::as_str).ok_or("provide either sourceCode or jobId")?;
    let entry_file = sanitize_entry_rel_path(args.get("entryFile").and_then(Value::as_str));
    let (analysis, source_hash) = (analyze_code_capabilities(source, &entry_file).map_err(|e| e.to_string())?, hash_source_code(source, &entry_file).map_err(|e| e.to_string())?);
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
        target: args.get("target").map(|v| serde_json::from_value(v.clone()))
            .transpose().map_err(|e| format!("invalid verification target: {e}"))?
            .unwrap_or(EngineTarget::CanonicalGlb),
        framing_json: None, capture_res: args.get("captureRes").and_then(Value::as_u64).map(|v| v as u32),
    };
    serde_json::to_value(verify_glb_against_reference(req).await.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn native_studio_tcp_addr() -> Option<String> {
    if let Ok(addr) = std::env::var("T2A_STUDIO_TCP_ADDR") { if !addr.trim().is_empty() { return Some(addr.trim().into()); } }
    std::env::var("T2A_NATIVE_STUDIO").ok().filter(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")).map(|_| "127.0.0.1:4170".into())
}
async fn forward_studio_tcp(addr: &str, tool: &str, args: &Value) -> Result<Value, String> {
    if tool == "t2a_studio_command" && args.get("sessionId").and_then(Value::as_str).is_none_or(|s| s.trim().is_empty()) { return Err("sessionId is required for native Studio commands".into()); }
    let (read_half, mut write_half) = TcpStream::connect(addr).await.map_err(|e| format!("studio tcp connect {addr}: {e}"))?.into_split();
    let out = format!("{}\n", serde_json::to_string(&json!({ "tool": tool, "arguments": args })).map_err(|e| e.to_string())?);
    write_half.write_all(out.as_bytes()).await.map_err(|e| e.to_string())?; write_half.flush().await.map_err(|e| e.to_string())?;
    let (mut reader, mut line) = (BufReader::new(read_half), String::new());
    if reader.read_line(&mut line).await.map_err(|e| e.to_string())? == 0 { return Err("studio tcp closed without response".into()); }
    let resp: Value = serde_json::from_str(line.trim()).map_err(|e| format!("studio tcp invalid json: {e}"))?;
    if let Some(err) = resp.get("error").filter(|v| !v.is_null()) { return Err(err.as_str().map(ToString::to_string).unwrap_or_else(|| err.to_string())); }
    Ok(resp.get("result").cloned().unwrap_or(resp))
}
async fn tool_studio_pair(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    let obj = args.as_object().ok_or("t2a_studio_pair arguments must be a JSON object")?;
    if obj.contains_key("code") || obj.contains_key("pairingCode") || obj.contains_key("pairing_code") {
        return Err("never send plaintext pairing code over MCP; compute proofHex locally using HMAC-SHA256".into());
    }
    let action = match obj.get("action") {
        Some(Value::String(s)) => s.as_str(),
        Some(_) => return Err("action must be a string".into()),
        None => "status",
    };
    if obj.contains_key("permission") || obj.contains_key("busy") || matches!(action, "start" | "set_permission" | "set_busy") {
        return Err("pairing challenge issuance, permission, and busy state are managed locally by Studio".into());
    }
    if let Some(addr) = native_studio_tcp_addr() {
        return match action {
            "pair" => {
                let nonce = obj.get("nonce").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("nonce is required")?;
                let proof_hex = obj.get("proofHex").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("proofHex is required")?;
                forward_studio_tcp(&addr, "t2a_studio_pair", &json!({ "action": "pair", "nonce": nonce, "proofHex": proof_hex })).await
            }
            "status" => forward_studio_tcp(&addr, "t2a_studio_pair", &json!({ "action": "status" })).await,
            "disconnect" => {
                let sid = obj.get("sessionId").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
                    .ok_or("sessionId is required for native Studio disconnect")?;
                forward_studio_tcp(&addr, "t2a_studio_pair", &json!({ "action": "disconnect", "sessionId": sid })).await
            }
            other => Err(format!("unsupported pair action '{other}'")),
        };
    }
    let val = match action {
        "pair" => {
            let role = match obj.get("role") {
                Some(v) => serde_json::from_value::<BridgeRole>(v.clone()).map_err(|_| "invalid role; expected 'bridge' or 'studio'")?,
                None => BridgeRole::Bridge,
            };
            let nonce = obj.get("nonce").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("nonce is required")?;
            let proof_hex = obj.get("proofHex").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("proofHex is required")?;
            serde_json::to_value(state.mcp_bridge.pair(PairRequest { role, nonce: nonce.into(), proof_hex: proof_hex.into() }).map_err(|e| e.to_string())?)
        }
        "disconnect" => {
            let sid = obj.get("sessionId").and_then(Value::as_str);
            serde_json::to_value(state.mcp_bridge.disconnect_session(sid).map_err(|e| e.to_string())?)
        }
        "status" => serde_json::to_value(state.mcp_bridge.status()),
        other => return Err(format!("unsupported pair action '{other}'")),
    };
    val.map_err(|e| e.to_string())
}
async fn tool_studio_control(state: &Arc<AppState>, args: &Value) -> Result<Value, String> {
    if let Some(addr) = native_studio_tcp_addr() { return forward_studio_tcp(&addr, "t2a_studio_command", args).await; }
    let req = BridgeCommandRequest {
        session_id: args.get("sessionId").and_then(Value::as_str).map(ToString::to_string),
        action: args.get("action").and_then(Value::as_str).ok_or("action is required")?.into(),
        payload: args.get("payload").cloned().unwrap_or(Value::Null), readonly: args.get("readonly").and_then(Value::as_bool),
    };
    serde_json::to_value(state.mcp_bridge.execute_command(req).await.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
