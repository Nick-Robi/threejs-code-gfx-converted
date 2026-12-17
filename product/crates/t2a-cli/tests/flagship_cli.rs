use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use serde_json::{json, Value};
use t2a_server::mcp_bridge::{compute_role_proof, BridgeRole};

fn bin() -> &'static str { env!("CARGO_BIN_EXE_three2asset") }

fn temp_dir(tag: &str) -> PathBuf {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("t2a-cli-flagship-{tag}-{}-{ts}", std::process::id()))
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

fn rpc_roundtrip(stdin: &mut impl Write, stdout: &mut impl BufRead, req: Value) -> Value {
    let encoded = serde_json::to_string(&req).expect("serialize rpc");
    writeln!(stdin, "{encoded}").expect("write rpc");
    stdin.flush().expect("flush rpc");
    let mut line = String::new();
    assert!(stdout.read_line(&mut line).expect("read rpc") > 0);
    serde_json::from_str(&line).expect("parse rpc")
}

#[test]
fn cli_mcp_stdio_flagship_and_nedo() {
    let data_dir = temp_dir("mcp");
    let mut child = Command::new(bin()).args(["mcp", "--data-dir", &data_dir.to_string_lossy()])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("spawn mcp");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    let init = rpc_roundtrip(&mut stdin, &mut stdout, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }));
    assert_eq!(init["result"]["serverInfo"]["name"], "three2asset");
    writeln!(stdin, "{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}}").expect("notify");
    stdin.flush().expect("flush");

    let tools = rpc_roundtrip(&mut stdin, &mut stdout, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let names: Vec<&str> = tools["result"]["tools"].as_array().expect("tools").iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names.len(), 10);
    assert!(names.contains(&"t2a_run_nedo_cloth") && names.contains(&"t2a_studio_command"));

    let design = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": { "name": "t2a_design_from_prompt", "arguments": { "prompt": "anime vanguard heroine with twin tails" } }
    }));
    assert_eq!(design["result"]["isError"], false);
    assert_eq!(design["result"]["structuredContent"]["spec"]["wardrobe"]["hair_style"], "twin_tails");

    let nedo = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": { "name": "t2a_run_nedo_cloth", "arguments": { "clothPreset": "pleated", "steps": 16 } }
    }));
    assert_eq!((nedo["result"]["isError"].as_bool(), nedo["result"]["structuredContent"]["penetrations"].as_u64()), (Some(false), Some(0)));
    assert!(nedo["result"]["structuredContent"]["payload"]["particleCount"].as_u64().unwrap_or(0) > 0);

    drop(stdin);
    assert!(child.wait().expect("wait").success());
    let _ = fs::remove_dir_all(&data_dir);
}

#[test]
fn cli_flagship_code_only_with_overrides() {
    let out_dir = temp_dir("code-only");
    let output = Command::new(bin()).args([
        "flagship", "--prompt", "anime vanguard heroine", "--out", &out_dir.to_string_lossy(),
        "--hair", "twin_tails", "--top", "cuirass", "--bottom", "pleated_skirt",
        "--footwear", "combat_boots", "--outerwear", "cape", "--headwear", "catears",
        "--accessory", "katana", "--lighting", "neon_rim", "--code-only",
    ]).output().expect("run flagship --code-only");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let report: Value = serde_json::from_slice(&output.stdout).expect("parse json");
    assert_eq!((report["codeOnly"].as_bool(), report["usedBlender"].as_bool()), (Some(true), Some(false)));
    assert_eq!(report["spec"]["wardrobe"]["hair_style"], "twin_tails");
    assert_eq!(report["spec"]["shading"]["lighting_mood"], "neon_rim");
    assert!(out_dir.join("spec.json").is_file() && out_dir.join("concept.js").is_file() && out_dir.join("model.js").is_file());
    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn cli_turnaround_rejects_empty_and_composes_calibrated_png() {
    let dir = temp_dir("turnaround");
    let (views_dir, out_png) = (dir.join("views"), dir.join("sheet.png"));
    fs::create_dir_all(&views_dir).expect("views dir");

    let fail_empty = Command::new(bin()).args([
        "turnaround", "--views-dir", &views_dir.to_string_lossy(), "--out", &out_png.to_string_lossy(),
        "--height-cm", "172", "--head-ratio", "7.0", "--title", "CLI Empty Test",
    ]).output().expect("run turnaround empty");
    assert!(!fail_empty.status.success(), "empty viewsDir must fail");

    let png = minimal_rgb_png(8, 8, [120, 180, 90]);
    for name in ["view_00.png", "view_01.png", "view_02.png", "view_03.png", "view_04.png", "view_06.png", "view_07.png", "view_08.png"] {
        fs::write(views_dir.join(name), &png).expect("write view");
    }
    let output = Command::new(bin()).args([
        "turnaround", "--views-dir", &views_dir.to_string_lossy(), "--out", &out_png.to_string_lossy(),
        "--height-cm", "172", "--head-ratio", "7.0", "--title", "CLI Turnaround Test",
    ]).output().expect("run turnaround");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let res: Value = serde_json::from_slice(&output.stdout).expect("parse json");
    assert!(res["width"].as_u64().unwrap_or(0) > 0 && res["height"].as_u64().unwrap_or(0) > 0);
    assert_eq!((res["heightCm"].as_f64(), res["viewsLoaded"].as_u64()), (Some(172.0), Some(8)));
    assert!(fs::read(&out_png).expect("read png").starts_with(&[0x89, b'P', b'N', b'G']));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_mcp_forwards_studio_commands_over_tcp_with_mutual_hmac() {
    let secret = "T2A-ABCD-1234";
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock studio");
    let addr = listener.local_addr().expect("local addr");
    let server = thread::spawn(move || {
        for idx in 0..3 {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            reader.read_line(&mut line).expect("read req");
            let req: Value = serde_json::from_str(line.trim()).expect("parse req");
            let reply = match (idx, req["tool"].as_str()) {
                (0, Some("t2a_studio_pair")) => {
                    assert!(req["arguments"].get("code").is_none(), "plaintext code leaked over TCP!");
                    let nonce = req["arguments"]["nonce"].as_str().expect("nonce");
                    let got = req["arguments"]["proofHex"].as_str().expect("proofHex");
                    assert_eq!(got, compute_role_proof(secret, BridgeRole::Bridge, nonce));
                    let studio_proof = compute_role_proof(secret, BridgeRole::Studio, nonce);
                    json!({ "result": { "paired": true, "sessionId": "sid-native-42", "studioProofHex": studio_proof } })
                }
                (1, Some("t2a_studio_command")) => json!({ "result": { "ok": true, "sessionId": req["arguments"]["sessionId"] } }),
                (2, Some("t2a_studio_pair")) => {
                    assert!(req["arguments"].get("code").is_none(), "plaintext code leaked over TCP!");
                    json!({ "result": { "paired": true, "sessionId": "sid-bad", "studioProofHex": "ff".repeat(32) } })
                }
                _ => json!({ "error": "unexpected tool" }),
            };
            writeln!(stream, "{reply}").expect("write studio resp");
        }
    });

    let data_dir = temp_dir("mcp-tcp");
    let mut child = Command::new(bin()).args(["mcp", "--data-dir", &data_dir.to_string_lossy()])
        .env("T2A_STUDIO_TCP_ADDR", addr.to_string())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("spawn mcp");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    let plaintext = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 0, "method": "tools/call",
        "params": { "name": "t2a_studio_pair", "arguments": { "action": "pair", "code": secret } }
    }));
    assert_eq!(plaintext["result"]["isError"], true, "MCP must reject plaintext pairing codes");
    let request = |id: u32, nonce: &str| json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": "t2a_studio_pair", "arguments": {
            "action": "pair", "nonce": nonce, "proofHex": compute_role_proof(secret, BridgeRole::Bridge, nonce)
        } }
    });
    let verified_session = |reply: &Value, nonce: &str| {
        let data = &reply["result"]["structuredContent"];
        assert_eq!(reply["result"]["isError"], false);
        assert_eq!(data["paired"], true);
        let proof = data["studioProofHex"].as_str().expect("studioProofHex");
        (proof == compute_role_proof(secret, BridgeRole::Studio, nonce)).then(|| data["sessionId"].clone())
    };
    let nonce = "cli-pair-nonce-01";
    let pair = rpc_roundtrip(&mut stdin, &mut stdout, request(1, nonce));
    let sid = verified_session(&pair, nonce).expect("valid studio proof");
    assert_eq!(sid, "sid-native-42");

    let missing_sid = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": "t2a_studio_control", "arguments": { "action": "inspect" } }
    }));
    assert_eq!(missing_sid["result"]["isError"], true);

    let cmd = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": { "name": "t2a_studio_command", "arguments": { "sessionId": sid, "action": "inspect" } }
    }));
    assert_eq!((cmd["result"]["isError"].as_bool(), cmd["result"]["structuredContent"]["ok"].as_bool()), (Some(false), Some(true)));

    let fresh = "cli-pair-nonce-02";
    let forged = rpc_roundtrip(&mut stdin, &mut stdout, request(4, fresh));
    assert!(verified_session(&forged, fresh).is_none(), "client must reject forged studioProofHex");

    drop(stdin);
    assert!(child.wait().expect("wait").success());
    server.join().expect("mock studio join");
    let _ = fs::remove_dir_all(&data_dir);
}
