use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_three2asset")
}

fn temp_dir(tag: &str) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("t2a-cli-flagship-{tag}-{}-{ts}", std::process::id()))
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
    let mut child = Command::new(bin())
        .args(["mcp", "--data-dir", &data_dir.to_string_lossy()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn three2asset mcp");

    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    let init = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}
    }));
    assert_eq!(init["result"]["serverInfo"]["name"], "three2asset");

    writeln!(stdin, "{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}}").expect("notify");
    stdin.flush().expect("flush");

    let tools = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/list"
    }));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(names.len(), 10);
    assert!(names.contains(&"t2a_run_nedo_cloth"));
    assert!(names.contains(&"t2a_design_from_prompt"));

    let design = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {
            "name": "t2a_design_from_prompt",
            "arguments": { "prompt": "anime vanguard heroine with twin tails" }
        }
    }));
    assert_eq!(design["result"]["isError"], false);
    assert_eq!(design["result"]["structuredContent"]["engine"], "flagship");
    assert_eq!(design["result"]["structuredContent"]["spec"]["wardrobe"]["hair_style"], "twin_tails");

    let nedo = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": {
            "name": "t2a_run_nedo_cloth",
            "arguments": { "clothPreset": "pleated", "steps": 16 }
        }
    }));
    assert_eq!(nedo["result"]["isError"], false);
    assert_eq!(nedo["result"]["structuredContent"]["penetrations"], 0);
    assert_eq!(nedo["result"]["structuredContent"]["allFinite"], true);
    assert!(nedo["result"]["structuredContent"]["payload"]["particleCount"].as_u64().unwrap_or(0) > 0);

    drop(stdin);
    let status = child.wait().expect("wait child");
    assert!(status.success());
    let _ = fs::remove_dir_all(&data_dir);
}

#[test]
fn cli_flagship_code_only_with_overrides() {
    let out_dir = temp_dir("code-only");
    let output = Command::new(bin())
        .args([
            "flagship",
            "--prompt", "anime vanguard heroine",
            "--out", &out_dir.to_string_lossy(),
            "--hair", "twin_tails",
            "--top", "cuirass",
            "--bottom", "pleated_skirt",
            "--footwear", "combat_boots",
            "--outerwear", "cape",
            "--headwear", "catears",
            "--accessory", "katana",
            "--lighting", "neon_rim",
            "--code-only",
        ])
        .output()
        .expect("run three2asset flagship --code-only");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let report: Value = serde_json::from_slice(&output.stdout).expect("parse flagship json");
    assert_eq!(report["codeOnly"], true);
    assert_eq!(report["usedBlender"], false);
    assert_eq!(report["spec"]["wardrobe"]["hair_style"], "twin_tails");
    assert_eq!(report["spec"]["wardrobe"]["top"], "cuirass");
    assert_eq!(report["spec"]["wardrobe"]["bottom"], "pleated_skirt");
    assert_eq!(report["spec"]["wardrobe"]["footwear"], "combat_boots");
    assert_eq!(report["spec"]["wardrobe"]["outerwear"], "cape");
    assert_eq!(report["spec"]["wardrobe"]["headwear"], "catears");
    assert_eq!(report["spec"]["wardrobe"]["accessory"], "katana");
    assert_eq!(report["spec"]["shading"]["lighting_mood"], "neon_rim");
    assert!(out_dir.join("spec.json").is_file());
    assert!(out_dir.join("concept.js").is_file());
    assert!(out_dir.join("model.js").is_file());
    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn cli_turnaround_composes_calibrated_png() {
    let dir = temp_dir("turnaround");
    let views_dir = dir.join("views");
    let out_png = dir.join("sheet.png");
    fs::create_dir_all(&views_dir).expect("views dir");

    let output = Command::new(bin())
        .args([
            "turnaround",
            "--views-dir", &views_dir.to_string_lossy(),
            "--out", &out_png.to_string_lossy(),
            "--height-cm", "172",
            "--head-ratio", "7.0",
            "--title", "CLI Turnaround Test",
        ])
        .output()
        .expect("run three2asset turnaround");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let res: Value = serde_json::from_slice(&output.stdout).expect("parse turnaround json");
    assert!(res["width"].as_u64().unwrap_or(0) > 0);
    assert!(res["height"].as_u64().unwrap_or(0) > 0);
    assert_eq!(res["heightCm"], 172.0);
    assert!(out_png.is_file());
    assert!(fs::read(&out_png).expect("read png").starts_with(&[0x89, b'P', b'N', b'G']));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_mcp_forwards_studio_commands_over_tcp() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock studio");
    let addr = listener.local_addr().expect("local addr");
    let server = thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            reader.read_line(&mut line).expect("read req");
            let req: Value = serde_json::from_str(line.trim()).expect("parse studio req");
            let reply = match req["tool"].as_str() {
                Some("t2a_studio_pair") => json!({ "result": { "sessionId": "sid-native-42" } }),
                Some("t2a_studio_command") => json!({ "result": { "ok": true, "sessionId": req["arguments"]["sessionId"] } }),
                _ => json!({ "error": "unexpected tool" }),
            };
            writeln!(stream, "{reply}").expect("write studio resp");
        }
    });

    let data_dir = temp_dir("mcp-tcp");
    let mut child = Command::new(bin())
        .args(["mcp", "--data-dir", &data_dir.to_string_lossy()])
        .env("T2A_STUDIO_TCP_ADDR", addr.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn three2asset mcp");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    let pair = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "t2a_studio_pair", "arguments": { "action": "pair", "code": "T2A-ABCD-1234" } }
    }));
    assert_eq!(pair["result"]["isError"], false);
    assert_eq!(pair["result"]["structuredContent"]["sessionId"], "sid-native-42");

    let missing_sid = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": "t2a_studio_control", "arguments": { "action": "inspect" } }
    }));
    assert_eq!(missing_sid["result"]["isError"], true);

    let cmd = rpc_roundtrip(&mut stdin, &mut stdout, json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": { "name": "t2a_studio_command", "arguments": { "sessionId": "sid-native-42", "action": "inspect" } }
    }));
    assert_eq!(cmd["result"]["isError"], false);
    assert_eq!(cmd["result"]["structuredContent"]["ok"], true);

    drop(stdin);
    assert!(child.wait().expect("wait").success());
    server.join().expect("mock studio join");
    let _ = fs::remove_dir_all(&data_dir);
}
