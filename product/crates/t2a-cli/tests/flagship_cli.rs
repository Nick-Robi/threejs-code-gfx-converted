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

const PNG: &[u8] = include_bytes!("../../../../assets/icons/icon-16.png");
const PAIR: &str = "t2a_studio_pair";
const COMMAND: &str = "t2a_studio_command";

fn tool_request(name: &str, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{"name":name,"arguments":arguments}})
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
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("spawn mcp");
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
    let fake = [b"\x89PNG\r\n\x1a\n".as_slice(), &[0; 25]].concat();
    let sheet = data_dir.join("sheet.png");
    for (bytes, valid) in [(fake.as_slice(), false), (PNG, true)] {
        for i in 0..4 { fs::write(data_dir.join(format!("view_{i:02}.png")), bytes).unwrap(); }
        for compose in [false, true] {
            let mut args = json!({"viewsDir":data_dir});
            if compose { args["outputPng"] = json!(sheet); }
            let response = rpc_roundtrip(&mut stdin, &mut stdout, tool_request("t2a_render_turnaround", args));
            assert_eq!(response["result"]["isError"], !valid, "compose={compose}, valid={valid}");
            assert_eq!(sheet.exists(), compose && valid);
            if valid { assert_eq!(response["result"]["structuredContent"]["capturedViews"].as_array().unwrap().len(), 4); }
        }
    }

    drop(stdin);
    assert!(child.wait().expect("wait").success());
    let _ = fs::remove_dir_all(&data_dir);
}

#[test]
fn cli_mcp_nedo_uses_exported_character_specs() {
    let data_dir = temp_dir("nedo-specs");
    let mut child = Command::new(bin()).args(["mcp", "--data-dir"]).arg(&data_dir)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let slacks = json!(["slacksL", "slacksR"]);
    for (name, prompt, particles, meshes) in [
        ("vanguard", "anime vanguard heroine", 1408, json!(["asymmetric_pleated_skirt"])),
        ("swapped", "anime character twin tails wearing blazer cape slacks and sneakers with thigh pouch", 1680, slacks.clone()),
        ("atelier", "realistic atelier character", 1680, slacks),
    ] {
        let dir = data_dir.join(name);
        let output = Command::new(bin()).args(["flagship", "--prompt", prompt, "--code-only", "--out"]).arg(&dir).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let read_json = |path: &str| serde_json::from_slice::<Value>(&fs::read(dir.join(path)).unwrap()).unwrap();
        let args = json!({"spec":read_json("spec.json"), "steps":28, "outDir":dir});
        let reply = rpc_roundtrip(&mut stdin, &mut stdout, tool_request("t2a_run_nedo_cloth", args));
        let report = &reply["result"]["structuredContent"];
        assert_eq!(reply["result"]["isError"], false, "{name}: {}", report["error"]);
        let saved = read_json("physics/nedo_report.json");
        let payload = read_json("physics/tiny_nedo_webgpu.json");
        for result in [report, &saved] {
            assert_eq!(result["steps"], 28);
            assert_eq!(result["particleCount"], particles, "{name}");
            assert_eq!(result["bodyTriangleIntersections"], 0);
            assert_eq!(result["interLayerIntersections"], 0);
            let stretch = result["meanRelativeEdgeStretch"].as_f64().unwrap();
            assert!(stretch > 0.0 && stretch < 0.01, "{name}: {stretch}");
        }
        for data in [&report["payload"], &saved["payload"], &payload] {
            assert_eq!(data["garmentMeshes"], meshes);
            assert_eq!(data["particleCount"], particles);
            assert_eq!(data["particles"].as_array().unwrap().len(), particles);
        }
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
    fs::remove_dir_all(data_dir).unwrap();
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

    for name in ["view_00.png", "view_01.png", "view_02.png", "view_03.png", "view_04.png", "view_06.png", "view_07.png", "view_08.png"] {
        fs::write(views_dir.join(name), PNG).expect("write view");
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
    let server = thread::spawn(move || loop {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let req: Value = serde_json::from_str(&line).unwrap();
        let args = &req["arguments"];
        assert!(args.get("code").is_none(), "plaintext code leaked over TCP");
        let forged = args["nonce"] == "forged-nonce";
        let reply = match (req["tool"].as_str().unwrap(), args["action"].as_str().unwrap()) {
            (PAIR, "pair") => {
                let nonce = args["nonce"].as_str().unwrap();
                assert_eq!(args["proofHex"], compute_role_proof(secret, BridgeRole::Bridge, nonce));
                let proof = if forged { "ff".repeat(32) } else { compute_role_proof(secret, BridgeRole::Studio, nonce) };
                json!({"result":{"paired":true, "sessionId":"sid-native-42", "studioProofHex":proof}})
            }
            (PAIR, "status") => {
                assert_eq!(args, &json!({"action":"status"}));
                json!({"result":{"paired":true, "permission":"control"}})
            }
            (COMMAND, "inspect") => {
                assert_eq!(args["sessionId"], "sid-native-42");
                json!({"result":{"ok":true}})
            }
            (PAIR | COMMAND, "disconnect") => {
                assert!(args["sessionId"].as_str().is_some_and(|s| !s.trim().is_empty()), "missing forwarded sessionId");
                if args["sessionId"] == "sid-native-42" { json!({"result":{"paired":false}}) } else { json!({"error":"wrong session"}) }
            }
            _ => panic!("unexpected Studio request"),
        };
        writeln!(stream, "{reply}").unwrap();
        if forged { break; }
    });
    let data_dir = temp_dir("mcp-tcp");
    let mut child = Command::new(bin()).args(["mcp", "--data-dir"]).arg(&data_dir).env("T2A_STUDIO_TCP_ADDR", addr.to_string())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut call = |tool, args| rpc_roundtrip(&mut stdin, &mut stdout, tool_request(tool, args))["result"].take();
    assert_eq!(call(PAIR, json!({"action":"pair","code":secret}))["isError"], true);
    let proof = |nonce| json!({"action":"pair","nonce":nonce,"proofHex":compute_role_proof(secret, BridgeRole::Bridge, nonce)});
    let verified_session = |reply: Value, nonce: &str| {
        let data = &reply["structuredContent"];
        assert_eq!(reply["isError"], false);
        assert_eq!(data["paired"], true);
        (data["studioProofHex"].as_str().unwrap() == compute_role_proof(secret, BridgeRole::Studio, nonce)).then(|| data["sessionId"].clone())
    };
    let sid = verified_session(call(PAIR, proof("cli-nonce")), "cli-nonce").unwrap();
    assert_eq!(sid, "sid-native-42");
    assert_eq!(call("t2a_studio_control", json!({"action":"inspect"}))["isError"], true);
    assert_eq!(call(COMMAND, json!({"action":"inspect","sessionId":sid}))["structuredContent"]["ok"], true);
    assert_eq!(call(PAIR, json!({"action":"status","sessionId":sid}))["structuredContent"]["permission"], "control");
    for tool in [PAIR, COMMAND] {
        assert_eq!(call(tool, json!({"action":"disconnect"}))["isError"], true);
        assert_eq!(call(tool, json!({"action":"disconnect","sessionId":" "}))["isError"], true);
        assert_eq!(call(tool, json!({"action":"disconnect","sessionId":"incorrect"}))["isError"], true);
        assert_eq!(call(tool, json!({"action":"disconnect","sessionId":sid}))["structuredContent"]["paired"], false);
    }
    assert!(verified_session(call(PAIR, proof("forged-nonce")), "forged-nonce").is_none());
    drop(stdin);
    assert!(child.wait().unwrap().success());
    server.join().unwrap();
    let _ = fs::remove_dir_all(&data_dir);
}

async fn studio_call(srv: &t2a_server::RunningServer, route: &str, args: Value, success: bool) -> Value {
    if !route.starts_with('/') {
        let input = format!("{}\n", tool_request(route, args));
        let mut output = Vec::new();
        t2a_server::run_mcp_stdio_io(srv.state.clone(), input.as_bytes(), &mut output).await.unwrap();
        let response: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(response["result"]["isError"], !success, "{route}");
        return response;
    }
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(srv.addr).await.unwrap();
    let (method, body) = if args.is_null() { ("GET", String::new()) } else { ("POST", args.to_string()) };
    let req = format!("{method} {route} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", srv.addr, body.len());
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    let (headers, json) = reply.split_once("\r\n\r\n").unwrap();
    assert_eq!(headers.split_whitespace().nth(1).unwrap(), if success { "200" } else { "401" }, "{route}");
    serde_json::from_str(json).unwrap()
}

#[tokio::test]
async fn local_studio_sessions_are_private_and_disconnect_only_with_their_token() {
    let data_dir = temp_dir("local-pair");
    let srv = t2a_server::start_server(t2a_server::ServerConfig { port:0, data_dir:data_dir.clone(), ..Default::default() }).await.unwrap();
    for route in [PAIR, COMMAND, "/api/mcp/pair", "/api/mcp/disconnect", "/api/mcp/command"] {
        let code = srv.state.mcp_bridge.start_pairing(t2a_server::BridgePermission::Control).code;
        let args = json!({"action":"pair","nonce":route,"proofHex":compute_role_proof(&code, BridgeRole::Bridge, route)});
        let pair = studio_call(&srv, "/api/mcp/pair", args, true).await;
        let sid = pair["sessionId"].as_str().unwrap();
        for (path, body) in [("/api/mcp/status", Value::Null), ("/api/mcp/pair", json!({"action":"status"})),
                             (PAIR, json!({"action":"status"})), (COMMAND, json!({"action":"status","sessionId":sid}))] {
            let response = studio_call(&srv, path, body, true).await;
            assert!(!response.to_string().contains(sid), "{path} exposed the token");
        }
        for args in [json!({"action":"disconnect"}), json!({"action":"disconnect","sessionId":"incorrect"})] {
            studio_call(&srv, route, args, false).await;
            let status = srv.state.mcp_bridge.status();
            assert!(status.paired && status.permission == t2a_server::BridgePermission::Control);
        }
        studio_call(&srv, route, json!({"action":"disconnect","sessionId":sid}), true).await;
        let status = srv.state.mcp_bridge.status();
        assert!(!status.paired && status.permission == t2a_server::BridgePermission::Inspect);
    }
    srv.shutdown();
    tokio::task::yield_now().await;
    let _ = fs::remove_dir_all(data_dir);
}
