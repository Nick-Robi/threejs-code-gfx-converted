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

const PNG: &[u8] = include_bytes!("../../../../assets/icons/icon-16.png");
const PAIR: &str = "t2a_studio_pair";
const COMMAND: &str = "t2a_studio_command";

fn stdio(state: &Arc<AppState>) -> (tokio::io::DuplexStream, BufReader<tokio::io::DuplexStream>, tokio::task::JoinHandle<()>) {
    let (writer, input) = tokio::io::duplex(256 * 1024);
    let (output, reader) = tokio::io::duplex(256 * 1024);
    let state = Arc::clone(state);
    let handle = tokio::spawn(async move { run_mcp_stdio_io(state, BufReader::new(input), output).await.unwrap() });
    (writer, BufReader::new(reader), handle)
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
    let (mut writer, mut reader, handle) = stdio(&state);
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
    assert_eq!(pair_props["sessionId"]["type"], "string");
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

    for (args, error) in [
        (json!({"action":"start","permission":"Control"}), "managed locally by Studio"),
        (json!({"action":"start"}), "managed locally by Studio"),
        (json!({"action":"pair","code":"123456"}), "never send plaintext pairing code"),
        (json!({"action":"pair","pairingCode":"123456"}), "never send plaintext pairing code"),
        (json!({"action":"pair","permission":"control","nonce":"nonce-0001","proofHex":"00".repeat(32)}), "managed locally by Studio"),
    ] {
        let reply = call_tool(&mut writer, &mut reader, 13, PAIR, args).await;
        assert_eq!(reply["result"]["isError"], true);
        assert!(reply["result"]["content"][0]["text"].as_str().unwrap().contains(error));
    }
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

    drop(writer); handle.await.expect("exit"); drop(state);
    std::fs::remove_dir_all(&cfg.data_dir).unwrap();
}

#[tokio::test]
async fn mcp_flagship_nedo_outdir_turnaround_validation_and_translate_export() {
    let cfg = temp_config("flagship");
    let state = Arc::new(AppState::from_config(&cfg).expect("app state"));
    let (mut writer, mut reader, handle) = stdio(&state);
    let args = json!({"prompt":"anime girl in pleated skirt","clothPreset":"pleated","steps":12,"wind":[0.4,0.0,-0.2],"outDir":cfg.data_dir});
    let nedo = call_tool(&mut writer, &mut reader, 1, "t2a_run_nedo_cloth", args).await;
    assert_eq!(nedo["result"]["isError"], false);
    assert_eq!(nedo["result"]["structuredContent"]["steps"], 12);
    assert!(cfg.data_dir.join("physics/tiny_nedo_webgpu.json").is_file());
    assert!(cfg.data_dir.join("physics/nedo_report.json").is_file());
    let views_dir = cfg.data_dir.join("views");
    let out_png = cfg.data_dir.join("turnaround_sheet.png");
    let fake = [b"\x89PNG\r\n\x1a\n".as_slice(), &[0; 25]].concat();
    for invalid in ["missing", "empty", "signature only"] {
        if invalid == "empty" { std::fs::create_dir_all(&views_dir).unwrap(); }
        if invalid == "signature only" {
            for i in 0..4 { std::fs::write(views_dir.join(format!("view_{i:02}.png")), &fake).unwrap(); }
        }
        for args in [json!({"viewsDir":views_dir}), json!({"viewsDir":views_dir,"outputPng":out_png})] {
            let response = call_tool(&mut writer, &mut reader, 25, "t2a_render_turnaround", args).await;
            assert_eq!(response["result"]["isError"], true, "{invalid}");
            assert!(!out_png.exists());
        }
    }
    for name in ["view_00.png", "view_01.png", "view_02.png", "view_03.png"] { std::fs::write(views_dir.join(name), PNG).expect("write cardinal view"); }
    let valid_no_out = call_tool(&mut writer, &mut reader, 23, "t2a_render_turnaround", json!({"viewsDir":views_dir})).await;
    assert_eq!(valid_no_out["result"]["isError"], false);
    assert_eq!(valid_no_out["result"]["structuredContent"]["capturedViews"].as_array().expect("views").len(), 4);
    let composed = call_tool(&mut writer, &mut reader, 24, "t2a_render_turnaround", json!({"viewsDir":views_dir,"outputPng":out_png})).await;
    assert_eq!(composed["result"]["isError"], false);
    assert_eq!(composed["result"]["structuredContent"]["viewsLoaded"], 4);
    for name in ["head_00.png", "head_01.png", "head_02.png", "head_03.png"] { std::fs::write(views_dir.join(name), PNG).expect("write head view"); }
    let sheet = call_tool(&mut writer, &mut reader, 3, "t2a_render_turnaround", json!({
        "viewsDir": views_dir.to_string_lossy(), "outputPng": out_png.to_string_lossy(),
        "heightCm": 170.0, "headRatio": 6.8, "boneCount": 104, "title": "MCP Sheet"
    })).await;
    assert_eq!(sheet["result"]["isError"], false);
    assert_eq!(sheet["result"]["structuredContent"]["viewsLoaded"], 8);
    assert!(std::fs::read(&out_png).expect("png").starts_with(&[0x89, b'P', b'N', b'G']));
    let dry = call_tool(&mut writer, &mut reader, 4, "t2a_translate_export", json!({"prompt":"anime vanguard heroine","exportVrm":true,"dryRun":true})).await;
    assert_eq!(dry["result"]["isError"], false);
    assert_eq!(dry["result"]["structuredContent"]["mode"], "flagship");

    drop(writer); handle.await.expect("exit"); drop(state);
    std::fs::remove_dir_all(&cfg.data_dir).unwrap();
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
    assert_eq!(bridge.disconnect_session(None).unwrap_err(), BridgeError::NotPaired);
    let _paired = bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "good-nonce-01".into(), proof_hex: compute_role_proof(&ch2.code, BridgeRole::Bridge, "good-nonce-01") }).expect("pair");
    let ch3 = bridge.start_pairing(BridgePermission::Inspect);
    assert!(matches!(bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "good-nonce-01".into(), proof_hex: compute_role_proof(&ch3.code, BridgeRole::Bridge, "good-nonce-01") }), Err(BridgeError::InvalidNonce(_))));
    let paired2 = bridge.pair(PairRequest { role: BridgeRole::Bridge, nonce: "good-nonce-02".into(), proof_hex: compute_role_proof(&ch3.code, BridgeRole::Bridge, "good-nonce-02") }).expect("pair 2");
    let missing_sid = bridge.execute_command(BridgeCommandRequest { session_id: None, action: "inspect".into(), payload: Value::Null, readonly: Some(true) }).await.unwrap_err();
    assert_eq!(missing_sid, BridgeError::SessionMismatch);
    let end = bridge.execute_command(BridgeCommandRequest { session_id: Some(paired2.session_id), action: "disconnect".into(), payload: Value::Null, readonly: None }).await.unwrap();
    assert!(end.ok && end.result == json!({"paired":false}) && !bridge.status().paired);
    let cfg = temp_config("http");
    let srv = start_server(cfg.clone()).await.expect("start server");
    for forbidden_body in [
        json!({"action":"start"}), json!({"action":"start","permission":"Control"}), json!({"permission":"Control"}),
        json!({"action":"set_permission","permission":"control"}), json!({"action":"set_busy","busy":true}),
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
    for (permission, nonce) in [(BridgePermission::Inspect, "http-inspect"), (BridgePermission::Control, "http-control")] {
        let code = srv.state.mcp_bridge.start_pairing(permission).code;
        let args = json!({"action":"pair","role":"bridge","nonce":nonce,"proofHex":compute_role_proof(&code, BridgeRole::Bridge, nonce)});
        let (st, paired) = http_json_status(srv.addr, "POST", "/api/mcp/pair", Some(args)).await;
        assert_eq!((st, paired["paired"].as_bool(), &paired["permission"]), (200, Some(true), &json!(permission)));
        assert_eq!(paired["studioProofHex"], compute_role_proof(&code, BridgeRole::Studio, nonce));
        let sid = paired["sessionId"].as_str().unwrap();
        let edit = json!({"action":"set_scene","sessionId":sid,"payload":{"activeScene":"anime_hero.js"}});
        let (st, cmd) = http_json_status(srv.addr, "POST", "/api/mcp/command", Some(edit)).await;
        if permission == BridgePermission::Inspect { assert_eq!(st, 403); continue; }
        assert_eq!((st, cmd["ok"].as_bool(), cmd["journalLen"].as_u64()), (200, Some(true), Some(1)));
        assert_eq!(http_json_status(srv.addr, "POST", "/api/mcp/command", Some(json!({"action":"inspect"}))).await.0, 401);
        let (st, disc) = http_json_status(srv.addr, "POST", "/api/mcp/pair", Some(json!({"action":"disconnect","sessionId":sid}))).await;
        assert_eq!((st, disc["paired"].as_bool(), disc["permission"].as_str()), (200, Some(false), Some("inspect")));
    }
    srv.shutdown(); tokio::task::yield_now().await;
    let _ = std::fs::remove_dir_all(&cfg.data_dir);
}

async fn http_json_status(addr: std::net::SocketAddr, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let payload = body.map(|v| serde_json::to_string(&v).expect("json")).unwrap_or_default();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len());
    stream.write_all(req.as_bytes()).await.expect("write");
    let mut text = String::new();
    stream.read_to_string(&mut text).await.unwrap();
    let (hdr, json_body) = text.split_once("\r\n\r\n").expect("http split");
    let status = hdr.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(json_body).expect("parse json"))
}

async fn local_tool(state: &Arc<AppState>, name: &str, args: Value) -> Value {
    let req = json!({"jsonrpc":"2.0", "method":"tools/call", "id":1, "params":{"name":name, "arguments":args}});
    t2a_server::handle_rpc_request(state, serde_json::from_value(req).unwrap()).await.unwrap().result.unwrap()
}

#[tokio::test]
async fn nedo_reports_detailed_garments_and_writes_both_artifacts() {
    let cfg = temp_config("garments");
    let state = Arc::new(AppState::from_config(&cfg).unwrap());
    let slacks = json!(["slacksL", "slacksR"]);
    for (name, prompt, particles, meshes) in [
        ("vanguard", "anime vanguard heroine", 1408, json!(["asymmetric_pleated_skirt"])),
        ("swapped", "anime character twin tails wearing blazer cape slacks and sneakers with thigh pouch", 1680, slacks.clone()),
        ("atelier", "realistic atelier character", 1680, slacks),
    ] {
        let dir = cfg.data_dir.join(name);
        let spec = t2a_ir::flagship::interpret_flagship(prompt);
        let response = local_tool(&state, "t2a_run_nedo_cloth", json!({"spec":spec, "steps":28, "outDir":dir})).await;
        assert_eq!(response["isError"], false, "{name}: {}", response["structuredContent"]["error"]);
        let report = &response["structuredContent"];
        assert_eq!(report["steps"], 28);
        assert_eq!(report["particleCount"], particles, "{name}");
        assert_eq!(report["payload"]["garmentMeshes"], meshes);
        assert_eq!(report["payload"]["restParticles"].as_array().unwrap().len(), particles);
        assert_eq!(report["bodyTriangleIntersections"], 0);
        assert_eq!(report["interLayerIntersections"], 0);
        let stretch = report["meanRelativeEdgeStretch"].as_f64().unwrap();
        println!("{name} particles={particles} stretch={stretch}");
        assert!(stretch > 0.0 && stretch < 0.01, "{name}: {stretch}");
        let saved: t2a_runtime::NedoDrapeOutcome = serde_json::from_slice(&std::fs::read(dir.join("physics/nedo_report.json")).unwrap()).unwrap();
        let live: t2a_runtime::NedoDrapeOutcome = serde_json::from_value(report.clone()).unwrap();
        assert_eq!(saved.payload, live.payload);
        assert_eq!(saved.mean_relative_edge_stretch, live.mean_relative_edge_stretch);
        assert_eq!(std::fs::read_to_string(dir.join("physics/tiny_nedo_webgpu.json")).unwrap(), live.payload.to_json_pretty().unwrap());
    }
    drop(state);
    std::fs::remove_dir_all(cfg.data_dir).unwrap();
}

async fn pair_control(state: &Arc<AppState>, nonce: &str) -> String {
    let code = state.mcp_bridge.start_pairing(BridgePermission::Control).code;
    let proof = compute_role_proof(&code, BridgeRole::Bridge, nonce);
    let result = local_tool(state, PAIR, json!({"action":"pair","nonce":nonce,"proofHex":proof})).await;
    result["structuredContent"]["sessionId"].as_str().unwrap().into()
}

#[tokio::test]
async fn status_never_exposes_session_credentials() {
    let cfg = temp_config("status");
    let server = start_server(cfg.clone()).await.unwrap();
    let sid = pair_control(&server.state, "status-nonce").await;
    let edit = json!({"action":"set_scene", "sessionId":sid, "payload":{"metadata":{"token":sid},"activeScene":"public.js"}});
    assert_eq!(local_tool(&server.state, COMMAND, edit).await["isError"], false);
    for (method, path, body) in [
        ("GET", "/api/mcp/status", None),
        ("POST", "/api/mcp/pair", Some(json!({"action":"status"}))),
        ("POST", "/api/mcp/command", Some(json!({"action":"status","sessionId":sid}))),
    ] {
        let (code, response) = http_json_status(server.addr, method, path, body).await;
        assert_eq!(code, 200);
        assert!(!response.to_string().contains(&sid), "{path} leaked sessionId");
        let status = response.get("result").unwrap_or(&response);
        assert_eq!(status["studioState"]["activeScene"], "public.js");
        assert_eq!(status["activeSession"]["permission"], "control");
        assert_eq!(status["activeSession"]["role"], "bridge");
        assert!(status["activeSession"]["pairedAtEpochMs"].is_u64());
        assert!(status["activeSession"].get("sessionId").is_none());
    }
    for tool in [PAIR, COMMAND] {
        let response = local_tool(&server.state, tool, json!({"action":"status","sessionId":sid})).await;
        assert_eq!(response["isError"], false);
        assert!(!response.to_string().contains(&sid), "{tool} leaked sessionId");
    }
    server.shutdown(); tokio::task::yield_now().await;
    let _ = std::fs::remove_dir_all(cfg.data_dir);
}

#[tokio::test]
async fn disconnect_requires_exact_session_and_resets_control() {
    let cfg = temp_config("disconnect");
    let srv = start_server(cfg.clone()).await.unwrap();
    let bridge = &srv.state.mcp_bridge;
    for route in ["/api/mcp/disconnect", "/api/mcp/pair", "/api/mcp/command", PAIR, COMMAND] {
        let sid = pair_control(&srv.state, route).await;
        if route == "/api/mcp/disconnect" {
            assert_eq!(http_json_status(srv.addr, "POST", route, None).await.0, 401);
        }
        let wrong = format!("{}{}", &sid[..35], if sid.ends_with('a') { 'b' } else { 'a' });
        for token in [None, Some(""), Some(&wrong), Some(&sid)] {
            let valid = token == Some(sid.as_str());
            let mut args = json!({"action":"disconnect"});
            if let Some(id) = token { args["sessionId"] = json!(id); }
            if route.starts_with('/') {
                let (code, response) = http_json_status(srv.addr, "POST", route, Some(args)).await;
                assert_eq!(code, if valid { 200 } else { 401 }, "{route}");
                if valid { assert_eq!(response.get("result").unwrap_or(&response)["paired"], false); }
            } else {
                let response = local_tool(&srv.state, route, args).await;
                assert_eq!(response["isError"], !valid, "{route}");
                let data = &response["structuredContent"];
                if valid { assert_eq!(data.get("result").unwrap_or(data)["paired"], false); }
            }
            let status = bridge.status();
            assert_eq!(status.paired, !valid, "{route}");
            assert_eq!(status.permission, if valid { BridgePermission::Inspect } else { BridgePermission::Control });
            assert!(!status.has_pending_code && status.journal_len == 0);
        }
    }
    srv.shutdown(); tokio::task::yield_now().await;
    let _ = std::fs::remove_dir_all(cfg.data_dir);
}
