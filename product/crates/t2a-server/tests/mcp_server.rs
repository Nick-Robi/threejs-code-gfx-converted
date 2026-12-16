use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use t2a_server::mcp_bridge::{hmac_sha256_hex, BridgeError, BridgePermission, BridgeRole};
use t2a_server::mcp_protocol::{GUIDE_RESOURCE_URI, MCP_PROTOCOL_VERSION};
use t2a_server::{
    compute_role_proof, run_mcp_stdio_io, start_server, AppState, McpBridge, PairRequest,
    ServerConfig,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

fn temp_config(tag: &str) -> ServerConfig {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    ServerConfig {
        host: "127.0.0.1".into(),
        port: 0,
        data_dir: std::env::temp_dir().join(format!("t2a-mcp-test-{tag}-{}-{ts}", std::process::id())),
        enable_blender: false,
        capture_width: 256,
        capture_height: 256,
    }
}

async fn send_rpc<W, R>(writer: &mut W, reader: &mut BufReader<R>, msg: Value) -> Value
where
    W: tokio::io::AsyncWrite + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    let raw = serde_json::to_string(&msg).expect("serialize rpc");
    writer.write_all(raw.as_bytes()).await.expect("write rpc");
    writer.write_all(b"\n").await.expect("write newline");
    writer.flush().await.expect("flush rpc");
    let mut line = String::new();
    assert!(reader.read_line(&mut line).await.expect("read rpc") > 0);
    serde_json::from_str(&line).expect("parse rpc")
}

async fn call_tool<W, R>(writer: &mut W, reader: &mut BufReader<R>, id: u64, name: &str, args: Value) -> Value
where
    W: tokio::io::AsyncWrite + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    send_rpc(writer, reader, json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": name, "arguments": args }
    })).await
}

#[tokio::test]
async fn mcp_stdio_full_lifecycle_and_pairing_security() {
    let cfg = temp_config("stdio");
    let state = Arc::new(AppState::from_config(&cfg).expect("app state"));
    let (mut writer, server_in) = tokio::io::duplex(256 * 1024);
    let (server_out, client_out) = tokio::io::duplex(256 * 1024);
    let srv_state = Arc::clone(&state);
    let handle = tokio::spawn(async move {
        run_mcp_stdio_io(srv_state, BufReader::new(server_in), server_out).await.expect("mcp stdio loop");
    });
    let mut reader = BufReader::new(client_out);

    let init = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} })).await;
    assert_eq!(init["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);
    assert_eq!(init["result"]["serverInfo"]["name"], "three2asset");

    writer.write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n").await.expect("notify");
    writer.flush().await.expect("flush");

    let ping = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })).await;
    assert_eq!(ping["id"], 2);
    assert!(ping["error"].is_null());

    let tools = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" })).await;
    let names: Vec<&str> = tools["result"]["tools"].as_array().expect("tools").iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names.len(), 10);
    for expected in [
        "t2a_design_from_prompt", "t2a_customize_character", "t2a_generate_material_3d",
        "t2a_render_turnaround", "t2a_translate_export", "t2a_inspect_asset",
        "t2a_verify_quality", "t2a_studio_pair", "t2a_studio_control", "t2a_run_nedo_cloth",
    ] {
        assert!(names.contains(&expected), "missing tool {expected}");
    }

    let guide = send_rpc(&mut writer, &mut reader, json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": { "uri": GUIDE_RESOURCE_URI } })).await;
    assert!(guide["result"]["contents"][0]["text"].as_str().expect("guide").contains("T2A_Assembly"));

    let prompt_res = send_rpc(&mut writer, &mut reader, json!({
        "jsonrpc": "2.0", "id": 5, "method": "prompts/get",
        "params": { "name": "three2asset_authoring_guide", "arguments": { "subject": "cyber ranger" } }
    })).await;
    assert!(prompt_res["result"]["messages"][0]["content"]["text"].as_str().expect("prompt").contains("cyber ranger"));

    let designed = call_tool(&mut writer, &mut reader, 6, "t2a_design_from_prompt", json!({ "prompt": "tall slim teal explorer with a backpack" })).await;
    assert_eq!(designed["result"]["isError"], false);
    assert_eq!(designed["result"]["structuredContent"]["engine"], "flagship");
    let model_src = designed["result"]["structuredContent"]["model"].as_str().expect("model").to_string();
    assert!(model_src.contains("const DETAILED = true;"));

    let inspected = call_tool(&mut writer, &mut reader, 7, "t2a_inspect_asset", json!({ "sourceCode": model_src })).await;
    assert_eq!(inspected["result"]["isError"], false);
    assert!(inspected["result"]["structuredContent"]["sourceHash"].as_str().is_some_and(|h| h.len() == 64));

    let customized = call_tool(&mut writer, &mut reader, 8, "t2a_customize_character", json!({ "sourceCode": model_src, "heightM": 1.72, "primaryColor": "#2563bc" })).await;
    assert_eq!(customized["result"]["isError"], false);
    assert_eq!(customized["result"]["structuredContent"]["spec"]["palette"]["primary"], "#2563bc");

    let mat3d = call_tool(&mut writer, &mut reader, 9, "t2a_generate_material_3d", json!({ "preset": "cutaway_brick", "orientation": "wall" })).await;
    assert_eq!(mat3d["result"]["isError"], false);
    assert_eq!(mat3d["result"]["structuredContent"]["orientation"], "wall");
    assert!(mat3d["result"]["structuredContent"]["sourceCode"].as_str().expect("mat").contains("T2A_Layer_"));

    let turnaround = call_tool(&mut writer, &mut reader, 10, "t2a_render_turnaround", json!({ "sourceCode": model_src, "heightCm": 168.0, "headRatio": 6.55 })).await;
    assert_eq!(turnaround["result"]["isError"], false);
    assert_eq!(turnaround["result"]["structuredContent"]["landmarks"].as_array().expect("landmarks").len(), 9);

    let start_pair = call_tool(&mut writer, &mut reader, 11, "t2a_studio_pair", json!({ "action": "start", "permission": "inspect" })).await;
    let code = start_pair["result"]["structuredContent"]["code"].as_str().expect("code").to_string();
    assert_eq!(code.len(), 36);

    let bad_pair = call_tool(&mut writer, &mut reader, 12, "t2a_studio_pair", json!({ "action": "pair", "role": "bridge", "nonce": "nonce-0001", "proofHex": "00".repeat(32) })).await;
    assert_eq!(bad_pair["result"]["isError"], true);

    let nonce = "nonce-valid-001";
    let proof = compute_role_proof(&code, BridgeRole::Bridge, nonce);
    let good_pair = call_tool(&mut writer, &mut reader, 13, "t2a_studio_pair", json!({ "action": "pair", "role": "bridge", "nonce": nonce, "proofHex": proof })).await;
    assert_eq!(good_pair["result"]["isError"], false);
    let session_id = good_pair["result"]["structuredContent"]["sessionId"].as_str().expect("sid").to_string();
    assert_eq!(good_pair["result"]["structuredContent"]["studioProofHex"], compute_role_proof(&code, BridgeRole::Studio, nonce));

    let replay_nonce = "nonce-replay-002";
    let replay_pair = call_tool(&mut writer, &mut reader, 14, "t2a_studio_pair", json!({
        "action": "pair", "role": "bridge", "nonce": replay_nonce,
        "proofHex": compute_role_proof(&code, BridgeRole::Bridge, replay_nonce)
    })).await;
    assert_eq!(replay_pair["result"]["isError"], true);

    let blocked_edit = call_tool(&mut writer, &mut reader, 15, "t2a_studio_control", json!({
        "sessionId": session_id, "action": "set_lighting", "payload": { "lighting": "golden-hour" }
    })).await;
    assert_eq!(blocked_edit["result"]["isError"], true);

    let inspect_ok = call_tool(&mut writer, &mut reader, 16, "t2a_studio_control", json!({ "sessionId": session_id, "action": "inspect" })).await;
    assert_eq!(inspect_ok["result"]["isError"], false);

    let _ = call_tool(&mut writer, &mut reader, 17, "t2a_studio_pair", json!({ "action": "set_permission", "permission": "control" })).await;
    let _ = call_tool(&mut writer, &mut reader, 18, "t2a_studio_pair", json!({ "action": "set_busy", "busy": true })).await;
    let busy_edit = call_tool(&mut writer, &mut reader, 19, "t2a_studio_control", json!({
        "sessionId": session_id, "action": "set_lighting", "payload": { "lighting": "night-neon" }
    })).await;
    assert_eq!(busy_edit["result"]["isError"], true);

    let _ = call_tool(&mut writer, &mut reader, 20, "t2a_studio_pair", json!({ "action": "set_busy", "busy": false })).await;
    let edit_ok = call_tool(&mut writer, &mut reader, 21, "t2a_studio_control", json!({
        "sessionId": session_id, "action": "set_lighting", "payload": { "lighting": "night-neon" }
    })).await;
    assert_eq!(edit_ok["result"]["isError"], false);
    assert_eq!(edit_ok["result"]["structuredContent"]["journalLen"], 1);
    assert_eq!(edit_ok["result"]["structuredContent"]["result"]["studioState"]["lighting"], "night-neon");

    let undo_ok = call_tool(&mut writer, &mut reader, 22, "t2a_studio_control", json!({ "sessionId": session_id, "action": "undo" })).await;
    assert_eq!(undo_ok["result"]["isError"], false);
    assert_eq!(undo_ok["result"]["structuredContent"]["result"]["studioState"]["lighting"], "khronos-pbr-neutral");

    drop(writer);
    handle.await.expect("stdio task exit");
    let _ = std::fs::remove_dir_all(&cfg.data_dir);
}

#[tokio::test]
async fn mcp_flagship_wardrobe_material_turnaround_and_nedo() {
    let cfg = temp_config("flagship");
    let state = Arc::new(AppState::from_config(&cfg).expect("app state"));
    let (mut writer, server_in) = tokio::io::duplex(256 * 1024);
    let (server_out, client_out) = tokio::io::duplex(256 * 1024);
    let srv_state = Arc::clone(&state);
    let handle = tokio::spawn(async move {
        run_mcp_stdio_io(srv_state, BufReader::new(server_in), server_out).await.expect("mcp stdio");
    });
    let mut reader = BufReader::new(client_out);

    let anime = call_tool(&mut writer, &mut reader, 1, "t2a_design_from_prompt", json!({ "prompt": "anime shrine maiden with crimson hair" })).await;
    assert_eq!(anime["result"]["isError"], false);
    assert_eq!(anime["result"]["structuredContent"]["artStyle"], "anime");
    assert_eq!(anime["result"]["structuredContent"]["archetype"], "anime_shrine_maiden");

    let realistic = call_tool(&mut writer, &mut reader, 2, "t2a_design_from_prompt", json!({ "prompt": "realistic 182cm pilot wearing blazer" })).await;
    assert_eq!(realistic["result"]["isError"], false);
    assert_eq!(realistic["result"]["structuredContent"]["artStyle"], "realistic");
    assert_eq!(realistic["result"]["structuredContent"]["archetype"], "realistic_atelier");

    let legacy = call_tool(&mut writer, &mut reader, 3, "t2a_design_from_prompt", json!({ "prompt": "teal explorer", "engine": "legacy" })).await;
    assert_eq!(legacy["result"]["isError"], false);
    let legacy_src = legacy["result"]["structuredContent"]["model"].as_str().expect("legacy src");
    let legacy_cust = call_tool(&mut writer, &mut reader, 4, "t2a_customize_character", json!({ "sourceCode": legacy_src, "primaryColor": "#2563bc" })).await;
    assert_eq!(legacy_cust["result"]["isError"], false);
    assert_eq!(legacy_cust["result"]["structuredContent"]["spec"]["primary"], "#2563bc");

    let swapped = call_tool(&mut writer, &mut reader, 5, "t2a_customize_character", json!({
        "prompt": "anime vanguard heroine", "hairStyle": "twin_tails", "headwear": "catears", "top": "cuirass",
        "outerwear": "cape", "bottom": "pleated_skirt", "footwear": "combat_boots", "accessory": "katana",
        "lightingMood": "neon_rim", "clothPreset": "silk", "hairColor": "#1e938f", "outlineWidth": 0.002,
        "spec": { "proportions": { "waist": 0.9 } }
    })).await;
    assert_eq!(swapped["result"]["isError"], false);
    let sp = &swapped["result"]["structuredContent"]["spec"];
    assert_eq!(sp["wardrobe"]["hair_style"], "twin_tails");
    assert_eq!(sp["wardrobe"]["top"], "cuirass");
    assert_eq!(sp["wardrobe"]["outerwear"], "cape");
    assert_eq!(sp["wardrobe"]["accessory"], "katana");
    assert_eq!(sp["shading"]["lighting_mood"], "neon_rim");
    assert_eq!(sp["physics"]["cloth_preset"], "silk");
    assert_eq!(sp["palette"]["hair"], "#1e938f");

    for preset in ["mossy_cobblestone", "forest_floor", "scifi_hull", "anime_plaid"] {
        let mat = call_tool(&mut writer, &mut reader, 6, "t2a_generate_material_3d", json!({ "preset": preset })).await;
        assert_eq!(mat["result"]["isError"], false, "preset {preset} failed");
        assert_eq!(mat["result"]["structuredContent"]["preset"], preset);
        assert!(mat["result"]["structuredContent"]["model"].as_str().expect("model").contains("buildFlagshipAsset"));
    }

    let nedo = call_tool(&mut writer, &mut reader, 7, "t2a_run_nedo_cloth", json!({
        "prompt": "anime girl in pleated skirt", "clothPreset": "pleated", "steps": 20, "wind": [0.4, 0.0, -0.2]
    })).await;
    assert_eq!(nedo["result"]["isError"], false);
    let nc = &nedo["result"]["structuredContent"];
    assert_eq!(nc["penetrations"], 0);
    assert_eq!(nc["allFinite"], true);
    assert!(nc["payload"]["particleCount"].as_u64().unwrap_or(0) > 0);

    let views_dir = cfg.data_dir.join("views");
    let out_png = cfg.data_dir.join("turnaround_sheet.png");
    std::fs::create_dir_all(&views_dir).expect("views dir");
    let sheet = call_tool(&mut writer, &mut reader, 8, "t2a_render_turnaround", json!({
        "viewsDir": views_dir.to_string_lossy(), "outputPng": out_png.to_string_lossy(),
        "heightCm": 170.0, "headRatio": 6.8, "title": "MCP Sheet"
    })).await;
    assert_eq!(sheet["result"]["isError"], false);
    assert!(out_png.is_file());
    assert!(std::fs::read(&out_png).expect("png").starts_with(&[0x89, b'P', b'N', b'G']));

    drop(writer);
    handle.await.expect("stdio task exit");
    let _ = std::fs::remove_dir_all(&cfg.data_dir);
}

#[tokio::test]
async fn mcp_http_loopback_routes_and_rfc4231_hmac() {
    assert_eq!(hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    let bridge = McpBridge::new();
    let expired = bridge.start_pairing_with_ttl(BridgePermission::Control, Duration::from_millis(1));
    tokio::time::sleep(Duration::from_millis(15)).await;
    let err = bridge.pair(PairRequest {
        role: BridgeRole::Bridge, nonce: "nonce-expired-01".into(),
        proof_hex: compute_role_proof(&expired.code, BridgeRole::Bridge, "nonce-expired-01"),
    });
    assert_eq!(err.unwrap_err(), BridgeError::CodeExpired);

    let cfg = temp_config("http");
    let data_dir = cfg.data_dir.clone();
    let srv = start_server(cfg).await.expect("start loopback server");
    let status_json = http_json(srv.addr, "GET", "/api/mcp/status", None).await;
    assert_eq!(status_json["paired"], false);
    let start = http_json(srv.addr, "POST", "/api/mcp/pair", Some(json!({ "action": "start", "permission": "control" }))).await;
    let code = start["code"].as_str().expect("code");
    let nonce = "http-nonce-0001";
    let paired = http_json(srv.addr, "POST", "/api/mcp/pair", Some(json!({
        "action": "pair", "role": "bridge", "nonce": nonce, "proofHex": compute_role_proof(code, BridgeRole::Bridge, nonce)
    }))).await;
    assert_eq!(paired["paired"], true);
    let sid = paired["sessionId"].as_str().expect("sid");
    let cmd = http_json(srv.addr, "POST", "/api/mcp/command", Some(json!({
        "sessionId": sid, "action": "set_scene", "payload": { "activeScene": "anime_hero.js" }
    }))).await;
    assert_eq!(cmd["ok"], true);
    assert_eq!(cmd["journalLen"], 1);
    let disc = http_json(srv.addr, "POST", "/api/mcp/disconnect", Some(json!({}))).await;
    assert_eq!(disc["paired"], false);
    srv.shutdown();
    let _ = std::fs::remove_dir_all(&data_dir);
}

async fn http_json(addr: std::net::SocketAddr, method: &str, path: &str, body: Option<Value>) -> Value {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let payload = body.map(|v| serde_json::to_string(&v).expect("json")).unwrap_or_default();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len());
    stream.write_all(req.as_bytes()).await.expect("write http");
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.expect("read http");
    let text = String::from_utf8_lossy(&buf);
    let (_, json_body) = text.split_once("\r\n\r\n").expect("http header/body split");
    serde_json::from_str(json_body).expect("parse json response")
}
