use std::sync::Arc;
use std::time::Duration;
use serde_json::{json, Value};
use t2a_server::mcp_bridge::{hmac_sha256_hex, BridgeCommandRequest, BridgeError, BridgePermission, BridgeRole};
use t2a_server::mcp_protocol::{ERR_INVALID_REQUEST, ERR_PARSE, GUIDE_RESOURCE_URI, MCP_PROTOCOL_VERSION};
use t2a_server::{compute_role_proof, run_mcp_stdio_io, start_server, AppState, McpBridge, PairRequest, ServerConfig};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

fn temp_config(tag: &str) -> ServerConfig {
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    ServerConfig { host: "127.0.0.1".into(), port: 0, data_dir: std::env::temp_dir().join(format!("t2a-mcp-test-{tag}-{}-{ts}", std::process::id())), enable_blender: false, capture_width: 256, capture_height: 256 }
}

fn minimal_rgb_png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let crc32 = |data: &[u8]| -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data { c ^= u32::from(b); for _ in 0..8 { c = if (c & 1) != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } }
        !c
    };
    let chunk = |out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(tag); out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&out[start..]).to_be_bytes());
    };
    let mut raw = Vec::with_capacity((h as usize) * (1 + (w as usize) * 3));
    for _ in 0..h { raw.extend_from_slice(&[0]); for _ in 0..w { raw.extend_from_slice(&rgb); } }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in &raw { s1 = (s1 + u32::from(b)) % 65521; s2 = (s2 + s1) % 65521; }
    let (len, nlen) = (raw.len() as u16, !(raw.len() as u16));
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&len.to_le_bytes()); zlib.extend_from_slice(&nlen.to_le_bytes());
    zlib.extend_from_slice(&raw); zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes()); ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    chunk(&mut png, b"IHDR", &ihdr); chunk(&mut png, b"IDAT", &zlib); chunk(&mut png, b"IEND", &[]);
    png
}

async fn send_raw<W: tokio::io::AsyncWrite + Unpin, R: tokio::io::AsyncRead + Unpin>(writer: &mut W, reader: &mut BufReader<R>, raw: &str) -> Value {
    writer.write_all(raw.as_bytes()).await.expect("write");
    writer.write_all(b"\n").await.expect("newline");
    writer.flush().await.expect("flush");
    let mut line = String::new();
    assert!(reader.read_line(&mut line).await.expect("read") > 0);
    serde_json::from_str(&line).expect("parse")
}

async fn send_rpc<W: tokio::io::AsyncWrite + Unpin, R: tokio::io::AsyncRead + Unpin>(writer: &mut W, reader: &mut BufReader<R>, msg: Value) -> Value {
    send_raw(writer, reader, &serde_json::to_string(&msg).expect("ser")).await
}

async fn call_tool<W: tokio::io::AsyncWrite + Unpin, R: tokio::io::AsyncRead + Unpin>(writer: &mut W, reader: &mut BufReader<R>, id: u64, name: &str, args: Value) -> Value {
    send_rpc(writer, reader, json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": args } })).await
}

#[tokio::test]
async fn mcp_stdio_full_lifecycle_strict_jsonrpc_and_pairing_security() {
    let cfg = temp_config("stdio");
    let state = Arc::new(AppState::from_config(&cfg).expect("app state"));
    let (mut writer, server_in) = tokio::io::duplex(256 * 1024);
    let (server_out, client_out) = tokio::io::duplex(256 * 1024);
    let srv_state = Arc::clone(&state);
    let handle = tokio::spawn(async move { run_mcp_stdio_io(srv_state, BufReader::new(server_in), server_out).await.expect("stdio") });
    let mut reader = BufReader::new(client_out);

    let parse_err = send_raw(&mut writer, &mut reader, "{not-valid-json").await;
    assert_eq!((parse_err["id"].is_null(), parse_err["error"]["code"].as_i64()), (true, Some(ERR_PARSE)));
    assert_eq!(send_raw(&mut writer, &mut reader, "123").await["error"]["code"], ERR_INVALID_REQUEST);
    let empty_obj = send_raw(&mut writer, &mut reader, "{}").await;
    assert_eq!((empty_obj["id"].is_null(), empty_obj["error"]["code"].as_i64()), (true, Some(ERR_INVALID_REQUEST)));
    let bad_ver = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "1.0", "id": 91, "method": "ping" })).await;
    assert_eq!((bad_ver["id"].as_i64(), bad_ver["error"]["code"].as_i64()), (Some(91), Some(ERR_INVALID_REQUEST)));
    let no_method = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 92 })).await;
    assert_eq!((no_method["id"].as_i64(), no_method["error"]["code"].as_i64()), (Some(92), Some(ERR_INVALID_REQUEST)));
    for bad_id in [json!(true), json!([]), json!({})] {
        let resp = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": bad_id, "method": "ping" })).await;
        assert_eq!((resp["id"].is_null(), resp["error"]["code"].as_i64()), (true, Some(ERR_INVALID_REQUEST)));
    }
    for (req_id, bad_params) in [(json!(93), json!(null)), (json!("req-94"), json!(42)), (json!(95), json!("bad")), (json!(96), json!(true))] {
        let resp = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": req_id, "method": "ping", "params": bad_params })).await;
        assert_eq!((resp["id"].clone(), resp["error"]["code"].as_i64()), (req_id, Some(ERR_INVALID_REQUEST)));
    }

    let init = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} })).await;
    assert_eq!(init["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);
    writer.write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n").await.expect("notify");
    writer.flush().await.expect("flush");
    assert!(send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })).await["error"].is_null());
    assert!(send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": "ping-str", "method": "ping" })).await["error"].is_null());
    assert!(send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": "ping-obj", "method": "ping", "params": {} })).await["error"].is_null());

    let tools = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" })).await;
    let tool_arr = tools["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tool_arr.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names.len(), 10);
    for expected in ["t2a_design_from_prompt", "t2a_customize_character", "t2a_generate_material_3d", "t2a_render_turnaround", "t2a_translate_export", "t2a_inspect_asset", "t2a_verify_quality", "t2a_studio_pair", "t2a_studio_command", "t2a_run_nedo_cloth"] {
        assert!(names.contains(&expected), "missing tool {expected}");
    }
    let pair_schema = tool_arr.iter().find(|t| t["name"] == "t2a_studio_pair").expect("pair schema");
    let pair_props = pair_schema["inputSchema"]["properties"].as_object().expect("pair props");
    assert!(!pair_props.contains_key("code") && !pair_props.contains_key("pairingCode") && !pair_props.contains_key("permission"));
    assert!(pair_props.contains_key("nonce") && pair_props.contains_key("proofHex"));
    let pair_actions: Vec<&str> = pair_props["action"]["enum"].as_array().expect("enum").iter().filter_map(Value::as_str).collect();
    assert!(!pair_actions.contains(&"start") && pair_actions.contains(&"pair"));
    let guide = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": { "uri": GUIDE_RESOURCE_URI } })).await;
    assert!(guide["result"]["contents"][0]["text"].as_str().expect("guide").contains("T2A_Assembly"));
    let prompt_res = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 5, "method": "prompts/get", "params": { "name": "three2asset_authoring_guide", "arguments": { "subject": "cyber ranger" } } })).await;
    assert!(prompt_res["result"]["messages"][0]["content"]["text"].as_str().expect("prompt").contains("cyber ranger"));

    let designed = call_tool(&mut writer, &mut reader, 6, "t2a_design_from_prompt", json!({ "prompt": "tall slim teal explorer with a backpack" })).await;
    assert_eq!(designed["result"]["isError"], false);
    let model_src = designed["result"]["structuredContent"]["model"].as_str().expect("model").to_string();
    assert_eq!(call_tool(&mut writer, &mut reader, 7, "t2a_inspect_asset", json!({ "sourceCode": model_src })).await["result"]["isError"], false);
    let cust = call_tool(&mut writer, &mut reader, 8, "t2a_customize_character", json!({ "sourceCode": model_src, "heightM": 1.72, "primaryColor": "#2563bc" })).await;
    assert_eq!(cust["result"]["structuredContent"]["spec"]["palette"]["primary"], "#2563bc");

    let mat_floor = call_tool(&mut writer, &mut reader, 9, "t2a_generate_material_3d", json!({ "preset": "cutaway_brick", "orientation": "floor" })).await;
    let mat_wall = call_tool(&mut writer, &mut reader, 10, "t2a_generate_material_3d", json!({ "preset": "cutaway_brick", "orientation": "wall" })).await;
    let mat_ceil = call_tool(&mut writer, &mut reader, 11, "t2a_generate_material_3d", json!({ "preset": "cutaway_brick", "orientation": "ceiling" })).await;
    let mat_bad = call_tool(&mut writer, &mut reader, 12, "t2a_generate_material_3d", json!({ "preset": "cutaway_brick", "orientation": "diagonal" })).await;
    assert_eq!((mat_floor["result"]["isError"].as_bool(), mat_wall["result"]["isError"].as_bool(), mat_ceil["result"]["isError"].as_bool(), mat_bad["result"]["isError"].as_bool()), (Some(false), Some(false), Some(false), Some(true)));
    assert!(mat_wall["result"]["structuredContent"]["model"].as_str().expect("wall").contains("root.rotation.x = Math.PI / 2"));
    assert!(mat_wall["result"]["structuredContent"]["concept"].as_str().expect("wall concept").contains("root.rotation.x = Math.PI / 2"));
    assert!(mat_ceil["result"]["structuredContent"]["model"].as_str().expect("ceil").contains("root.rotation.x = Math.PI"));
    assert_ne!(mat_floor["result"]["structuredContent"]["sourceHash"], mat_wall["result"]["structuredContent"]["sourceHash"]);

    let reject_start = call_tool(&mut writer, &mut reader, 13, "t2a_studio_pair", json!({ "action": "start", "permission": "Control" })).await;
    let reject_start_plain = call_tool(&mut writer, &mut reader, 130, "t2a_studio_pair", json!({ "action": "start" })).await;
    let reject_code = call_tool(&mut writer, &mut reader, 131, "t2a_studio_pair", json!({ "action": "pair", "code": "123456" })).await;
    let reject_pcode = call_tool(&mut writer, &mut reader, 132, "t2a_studio_pair", json!({ "action": "pair", "pairingCode": "123456" })).await;
    let reject_perm_field = call_tool(&mut writer, &mut reader, 133, "t2a_studio_pair", json!({ "action": "pair", "permission": "control", "nonce": "nonce-0001", "proofHex": "00".repeat(32) })).await;
    for r in [&reject_start, &reject_start_plain, &reject_code, &reject_pcode, &reject_perm_field] { assert_eq!(r["result"]["isError"], true); }
    assert!(reject_start["result"]["content"][0]["text"].as_str().expect("msg").contains("managed locally by Studio"));
    assert!(reject_code["result"]["content"][0]["text"].as_str().expect("msg").contains("never send plaintext pairing code"));
    assert_eq!((state.mcp_bridge.status().permission, state.mcp_bridge.status().has_pending_code), (BridgePermission::Inspect, false));

    let code = state.mcp_bridge.start_pairing(BridgePermission::Inspect).code;
    assert_eq!(call_tool(&mut writer, &mut reader, 14, "t2a_studio_pair", json!({ "action": "pair", "role": "bridge", "nonce": "nonce-0001", "proofHex": "00".repeat(32) })).await["result"]["isError"], true);
    let nonce = "nonce-valid-001";
    let good_pair = call_tool(&mut writer, &mut reader, 15, "t2a_studio_pair", json!({ "action": "pair", "role": "bridge", "nonce": nonce, "proofHex": compute_role_proof(&code, BridgeRole::Bridge, nonce) })).await;
    assert_eq!(good_pair["result"]["isError"], false);
    let session_id = good_pair["result"]["structuredContent"]["sessionId"].as_str().expect("sid").to_string();
    assert_eq!(good_pair["result"]["structuredContent"]["studioProofHex"], compute_role_proof(&code, BridgeRole::Studio, nonce));
    assert_eq!(call_tool(&mut writer, &mut reader, 16, "t2a_studio_pair", json!({ "action": "pair", "role": "bridge", "nonce": "nonce-replay-002", "proofHex": compute_role_proof(&code, BridgeRole::Bridge, "nonce-replay-002") })).await["result"]["isError"], true);

    assert_eq!(call_tool(&mut writer, &mut reader, 17, "t2a_studio_command", json!({ "action": "inspect" })).await["result"]["isError"], true);
    assert_eq!(call_tool(&mut writer, &mut reader, 18, "t2a_studio_command", json!({ "sessionId": session_id, "action": "set_lighting", "payload": { "lighting": "golden-hour" }, "readonly": true })).await["result"]["isError"], true);
    assert_eq!(call_tool(&mut writer, &mut reader, 19, "t2a_studio_control", json!({ "sessionId": session_id, "action": "inspect" })).await["result"]["isError"], false);

    let reject_perm = call_tool(&mut writer, &mut reader, 20, "t2a_studio_pair", json!({ "action": "set_permission", "permission": "control" })).await;
    let reject_busy = call_tool(&mut writer, &mut reader, 21, "t2a_studio_pair", json!({ "action": "set_busy", "busy": true })).await;
    assert_eq!((reject_perm["result"]["isError"].as_bool(), reject_busy["result"]["isError"].as_bool()), (Some(true), Some(true)));
    assert!(reject_perm["result"]["content"][0]["text"].as_str().expect("msg").contains("managed locally by Studio"));

    state.mcp_bridge.set_permission(BridgePermission::Control);
    state.mcp_bridge.set_busy(true);
    assert_eq!(call_tool(&mut writer, &mut reader, 22, "t2a_studio_command", json!({ "sessionId": session_id, "action": "set_lighting", "payload": { "lighting": "night-neon" } })).await["result"]["isError"], true);
    state.mcp_bridge.set_busy(false);
    let edit_ok = call_tool(&mut writer, &mut reader, 23, "t2a_studio_command", json!({ "sessionId": session_id, "action": "set_lighting", "payload": { "lighting": "night-neon" } })).await;
    assert_eq!((edit_ok["result"]["isError"].as_bool(), edit_ok["result"]["structuredContent"]["journalLen"].as_u64()), (Some(false), Some(1)));
    let undo_ok = call_tool(&mut writer, &mut reader, 24, "t2a_studio_command", json!({ "sessionId": session_id, "action": "undo" })).await;
    assert_eq!(undo_ok["result"]["structuredContent"]["result"]["studioState"]["lighting"], "khronos-pbr-neutral");

    drop(writer); handle.await.expect("exit");
    let _ = std::fs::remove_dir_all(&cfg.data_dir);
}

#[tokio::test]
async fn mcp_flagship_nedo_outdir_turnaround_validation_and_translate_export() {
    let cfg = temp_config("flagship");
    let state = Arc::new(AppState::from_config(&cfg).expect("app state"));
    let (mut writer, server_in) = tokio::io::duplex(256 * 1024);
    let (server_out, client_out) = tokio::io::duplex(256 * 1024);
    let srv_state = Arc::clone(&state);
    let handle = tokio::spawn(async move { run_mcp_stdio_io(srv_state, BufReader::new(server_in), server_out).await.expect("stdio") });
    let mut reader = BufReader::new(client_out);

    let nedo_dir = cfg.data_dir.join("nedo_out");
    let nedo = call_tool(&mut writer, &mut reader, 1, "t2a_run_nedo_cloth", json!({
        "prompt": "anime girl in pleated skirt", "clothPreset": "pleated", "steps": 12,
        "wind": [0.4, 0.0, -0.2], "outDir": nedo_dir.to_string_lossy()
    })).await;
    assert_eq!(nedo["result"]["isError"], false);
    assert_eq!(nedo["result"]["structuredContent"]["steps"], 12);
    assert!(nedo_dir.join("physics").join("tiny_nedo_webgpu.json").is_file());
    assert!(nedo_dir.join("physics").join("nedo_report.json").is_file());

    let missing_dir = cfg.data_dir.join("missing_views");
    let views_dir = cfg.data_dir.join("views");
    let out_png = cfg.data_dir.join("turnaround_sheet.png");
    assert_eq!(call_tool(&mut writer, &mut reader, 20, "t2a_render_turnaround", json!({ "viewsDir": missing_dir.to_string_lossy() })).await["result"]["isError"], true, "nonexistent viewsDir without outputPng must fail");
    assert_eq!(call_tool(&mut writer, &mut reader, 21, "t2a_render_turnaround", json!({ "viewsDir": missing_dir.to_string_lossy(), "outputPng": out_png.to_string_lossy() })).await["result"]["isError"], true, "nonexistent viewsDir with outputPng must fail");
    std::fs::create_dir_all(&views_dir).expect("views dir");
    assert_eq!(call_tool(&mut writer, &mut reader, 22, "t2a_render_turnaround", json!({ "viewsDir": views_dir.to_string_lossy() })).await["result"]["isError"], true, "empty viewsDir without outputPng must fail");
    let empty_sheet = call_tool(&mut writer, &mut reader, 2, "t2a_render_turnaround", json!({ "viewsDir": views_dir.to_string_lossy(), "outputPng": out_png.to_string_lossy() })).await;
    assert_eq!(empty_sheet["result"]["isError"], true, "empty viewsDir with outputPng must fail");

    let png = minimal_rgb_png(8, 8, [90, 140, 210]);
    for name in ["view_00.png", "view_01.png", "view_02.png", "view_03.png"] { std::fs::write(views_dir.join(name), &png).expect("write cardinal view"); }
    let valid_no_out = call_tool(&mut writer, &mut reader, 23, "t2a_render_turnaround", json!({ "viewsDir": views_dir.to_string_lossy() })).await;
    assert_eq!(valid_no_out["result"]["isError"], false);
    assert_eq!(valid_no_out["result"]["structuredContent"]["capturedViews"].as_array().expect("views").len(), 4);
    for name in ["head_00.png", "head_01.png", "head_02.png", "head_03.png"] { std::fs::write(views_dir.join(name), &png).expect("write head view"); }
    let sheet = call_tool(&mut writer, &mut reader, 3, "t2a_render_turnaround", json!({
        "viewsDir": views_dir.to_string_lossy(), "outputPng": out_png.to_string_lossy(),
        "heightCm": 170.0, "headRatio": 6.8, "boneCount": 104, "title": "MCP Sheet"
    })).await;
    assert_eq!(sheet["result"]["isError"], false);
    assert_eq!(sheet["result"]["structuredContent"]["viewsLoaded"], 8);
    assert!(std::fs::read(&out_png).expect("png").starts_with(&[0x89, b'P', b'N', b'G']));

    let dry = call_tool(&mut writer, &mut reader, 4, "t2a_translate_export", json!({
        "prompt": "anime vanguard heroine", "exportVrm": true, "dryRun": true
    })).await;
    assert_eq!(dry["result"]["isError"], false);
    assert_eq!(dry["result"]["structuredContent"]["mode"], "flagship");

    drop(writer); handle.await.expect("exit");
    let _ = std::fs::remove_dir_all(&cfg.data_dir);
}

#[tokio::test]
async fn mcp_http_loopback_routes_bruteforce_throttle_and_rfc4231_hmac() {
    assert_eq!(hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    let bridge = McpBridge::new();
    let expired = bridge.start_pairing_with_ttl(BridgePermission::Control, Duration::from_millis(1));
    tokio::time::sleep(Duration::from_millis(15)).await;
    assert_eq!(bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "nonce-expired-01".into(), proof_hex: compute_role_proof(&expired.code, BridgeRole::Bridge, "nonce-expired-01") }).unwrap_err(), BridgeError::CodeExpired);

    let challenge = bridge.start_pairing(BridgePermission::Control);
    for i in 0..5 {
        let err = bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: format!("bad-nonce-{i:02}"), proof_hex: "00".repeat(32) }).unwrap_err();
        assert_eq!(err, BridgeError::InvalidProof);
    }
    assert!(!bridge.status().has_pending_code);
    let after = bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "valid-too-late".into(), proof_hex: compute_role_proof(&challenge.code, BridgeRole::Bridge, "valid-too-late") }).unwrap_err();
    assert_eq!(after, BridgeError::NoPendingCode);

    let ch2 = bridge.start_pairing(BridgePermission::Control);
    let _paired = bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "good-nonce-01".into(), proof_hex: compute_role_proof(&ch2.code, BridgeRole::Bridge, "good-nonce-01") }).expect("pair");
    let ch3 = bridge.start_pairing(BridgePermission::Inspect);
    assert!(matches!(bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "good-nonce-01".into(), proof_hex: compute_role_proof(&ch3.code, BridgeRole::Bridge, "good-nonce-01") }), Err(BridgeError::InvalidNonce(_))));
    let _paired2 = bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "good-nonce-02".into(), proof_hex: compute_role_proof(&ch3.code, BridgeRole::Bridge, "good-nonce-02") }).expect("pair 2");
    let missing_sid = bridge.execute_command(BridgeCommandRequest { session_id: None, action: "inspect".into(), payload: Value::Null, readonly: Some(true) }).await.unwrap_err();
    assert_eq!(missing_sid, BridgeError::SessionMismatch);

    let cfg = temp_config("http");
    let data_dir = cfg.data_dir.clone();
    let srv = start_server(cfg).await.expect("start server");
    for forbidden_body in [
        json!({ "action": "start" }),
        json!({ "action": "start", "permission": "Control" }),
        json!({ "permission": "Control" }),
        json!({ "action": "set_permission", "permission": "control" }),
        json!({ "action": "set_busy", "busy": true }),
    ] {
        let (st, resp) = http_json_status(srv.addr, "POST", "/api/mcp/pair", Some(forbidden_body)).await;
        assert_eq!(st, 403);
        assert!(resp.get("code").is_none());
        assert!(resp["error"]["message"].as_str().unwrap_or("").contains("managed locally by Studio"));
        assert_eq!((srv.state.mcp_bridge.status().permission, srv.state.mcp_bridge.status().has_pending_code), (BridgePermission::Inspect, false));
    }
    for code_body in [json!({ "action": "pair", "code": "123456" }), json!({ "code": "123456" }), json!({ "action": "pair", "pairingCode": "123456" })] {
        let (st, resp) = http_json_status(srv.addr, "POST", "/api/mcp/pair", Some(code_body)).await;
        assert_eq!(st, 400);
        assert!(resp["error"]["message"].as_str().unwrap_or("").contains("never send plaintext pairing code"));
    }

    let inspect_ch = srv.state.mcp_bridge.start_pairing(BridgePermission::Inspect);
    let (insp_st, insp_pair) = http_json_status(srv.addr, "POST", "/api/mcp/pair", Some(json!({ "action": "pair", "role": "bridge", "nonce": "http-inspect-01", "proofHex": compute_role_proof(&inspect_ch.code, BridgeRole::Bridge, "http-inspect-01") }))).await;
    assert_eq!((insp_st, insp_pair["paired"].as_bool(), insp_pair["permission"].as_str()), (200, Some(true), Some("inspect")));
    assert_eq!(insp_pair["studioProofHex"], compute_role_proof(&inspect_ch.code, BridgeRole::Studio, "http-inspect-01"));
    let insp_sid = insp_pair["sessionId"].as_str().expect("inspect sid");
    let (block_st, _) = http_json_status(srv.addr, "POST", "/api/mcp/command", Some(json!({ "sessionId": insp_sid, "action": "set_scene", "payload": { "activeScene": "blocked.js" } }))).await;
    assert_eq!(block_st, 403);

    let ctrl_ch = srv.state.mcp_bridge.start_pairing(BridgePermission::Control);
    let (ctrl_st, paired) = http_json_status(srv.addr, "POST", "/api/mcp/pair", Some(json!({ "action": "pair", "role": "bridge", "nonce": "http-nonce-0001", "proofHex": compute_role_proof(&ctrl_ch.code, BridgeRole::Bridge, "http-nonce-0001") }))).await;
    assert_eq!((ctrl_st, paired["permission"].as_str()), (200, Some("control")));
    assert_eq!(paired["studioProofHex"], compute_role_proof(&ctrl_ch.code, BridgeRole::Studio, "http-nonce-0001"));
    let sid = paired["sessionId"].as_str().expect("sid");
    let (cmd_status, cmd) = http_json_status(srv.addr, "POST", "/api/mcp/command", Some(json!({ "sessionId": sid, "action": "set_scene", "payload": { "activeScene": "anime_hero.js" } }))).await;
    assert_eq!((cmd_status, cmd["ok"].as_bool(), cmd["journalLen"].as_u64()), (200, Some(true), Some(1)));
    let (no_sid_status, _) = http_json_status(srv.addr, "POST", "/api/mcp/command", Some(json!({ "action": "inspect" }))).await;
    assert_eq!(no_sid_status, 401);
    let (disc_st, disc) = http_json_status(srv.addr, "POST", "/api/mcp/pair", Some(json!({ "action": "disconnect" }))).await;
    assert_eq!((disc_st, disc["paired"].as_bool(), disc["permission"].as_str()), (200, Some(false), Some("inspect")));
    srv.shutdown();
    let _ = std::fs::remove_dir_all(&data_dir);
}

async fn http_json_status(addr: std::net::SocketAddr, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let payload = body.map(|v| serde_json::to_string(&v).expect("json")).unwrap_or_default();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len());
    stream.write_all(req.as_bytes()).await.expect("write");
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.expect("read");
    let text = String::from_utf8_lossy(&buf);
    let (hdr, json_body) = text.split_once("\r\n\r\n").expect("http split");
    let status = hdr.lines().next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    (status, serde_json::from_str(json_body).expect("parse json"))
}
