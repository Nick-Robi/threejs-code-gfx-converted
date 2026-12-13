use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{json, Value};
use t2a_ir::load_gold_fixture_source;
use t2a_server::{start_server, ServerConfig};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-server-test-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp server data dir");
    dir
}

struct HttpResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn send_http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    json_body: Option<&str>,
) -> HttpResponse {
    let mut stream = TcpStream::connect(addr).await.expect("connect server");
    let body_bytes = json_body.map(str::as_bytes).unwrap_or(&[]);
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n"
    );
    if json_body.is_some() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body_bytes.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.expect("write header");
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).await.expect("write body");
    }
    stream.flush().await.expect("flush request");

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read response");
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP response header separator");
    let head = String::from_utf8_lossy(&raw[..sep]);
    let mut lines = head.lines();
    let status_line = lines.next().expect("status line");
    let status: u16 = status_line.split_whitespace().nth(1).expect("status").parse().expect("u16");
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let body_raw = &raw[sep + 4..];
    let body = if headers.get("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        decode_chunked(body_raw)
    } else {
        body_raw.to_vec()
    };
    HttpResponse { status, headers, body }
}

fn decode_chunked(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
        let len_str = String::from_utf8_lossy(&data[..pos]);
        let size = usize::from_str_radix(len_str.trim().split(';').next().unwrap_or("0"), 16)
            .unwrap_or(0);
        data = &data[pos + 2..];
        if size == 0 || data.len() < size {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[(size + 2).min(data.len())..];
    }
    out
}

async fn collect_sse_events(addr: SocketAddr, path: &str) -> (u16, String, Vec<Value>) {
    let mut stream = TcpStream::connect(addr).await.expect("connect SSE");
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nAccept: text/event-stream\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.expect("write SSE req");
    stream.flush().await.expect("flush SSE req");

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).await.expect("read status");
    let status: u16 = status_line.split_whitespace().nth(1).expect("SSE status").parse().expect("u16");
    let (mut content_type, mut chunked) = (String::new(), false);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).await.expect("read header");
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-type") {
                content_type = v.trim().to_string();
            } else if k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    let mut body_bytes = Vec::new();
    tokio::time::timeout(Duration::from_secs(180), reader.read_to_end(&mut body_bytes))
        .await
        .expect("SSE stream must reach terminal state within timeout")
        .expect("read SSE stream");
    let decoded = if chunked { decode_chunked(&body_bytes) } else { body_bytes };
    let events: Vec<Value> = String::from_utf8_lossy(&decoded)
        .lines()
        .filter_map(|line| line.strip_prefix("data:").map(str::trim))
        .filter(|s| !s.is_empty())
        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
        .collect();
    (status, content_type, events)
}

#[tokio::test]
async fn live_axum_routes_sse_artifacts_and_security() {
    let data_dir = temp_data_dir("api-routes");
    let server = start_server(ServerConfig {
        host: "127.0.0.1".to_string(),
        port: 0,
        data_dir: data_dir.clone(),
        enable_blender: false,
        capture_width: 512,
        capture_height: 512,
    })
    .await
    .expect("start axum server on port 0");
    let addr = server.addr;

    let health = send_http(addr, "GET", "/api/health", None).await;
    assert_eq!(health.status, 200);
    let health_json: Value = serde_json::from_slice(&health.body).expect("health JSON");
    assert_eq!(health_json["status"], "ok");
    assert_eq!(health_json["environment"]["pureRustQaAvailable"], true);

    let fixtures_res = send_http(addr, "GET", "/api/fixtures", None).await;
    assert_eq!(fixtures_res.status, 200);
    let fixtures_json: Value = serde_json::from_slice(&fixtures_res.body).expect("fixtures JSON");
    let fixtures_arr = fixtures_json["fixtures"].as_array().expect("fixtures array");
    assert_eq!(fixtures_arr.len(), 18, "expected all 18 Gold+Ultra-HD fixtures");
    assert!(fixtures_arr.iter().any(|f| f["id"] == "01-kitbash-turret"));
    assert!(fixtures_arr.iter().any(|f| f["id"] == "08-wasteland-war-interceptor"));
    assert!(fixtures_arr.iter().any(|f| f["id"] == "09-celestial-armillary-chronometer"));
    assert!(fixtures_arr.iter().any(|f| f["id"] == "10-karakuri-shogun-mecha-shrine"));

    let crystal = load_gold_fixture_source("03-tsl-webgpu-crystal").expect("load crystal");
    let analyze_body = json!({
        "sourceCode": crystal.source,
        "fileName": crystal.descriptor.file_name,
    })
    .to_string();
    let analyze_res = send_http(addr, "POST", "/api/analyze", Some(&analyze_body)).await;
    assert_eq!(analyze_res.status, 200);
    let analyze_json: Value = serde_json::from_slice(&analyze_res.body).expect("analyze JSON");
    assert_eq!(analyze_json["analysis"]["rendererMode"], "webgpu-tsl");
    assert_eq!(analyze_json["sourceHash"].as_str().map(str::len), Some(64));

    let colab_ok = send_http(
        addr,
        "POST",
        "/api/colab/batch-script",
        Some(r#"{"gpu":"G4","fixtures":["01-kitbash-turret","07-abyssal-sunken-galleon"]}"#),
    )
    .await;
    assert_eq!(colab_ok.status, 200);
    let colab_json: Value = serde_json::from_slice(&colab_ok.body).expect("colab JSON");
    assert!(colab_json["command"]
        .as_str()
        .unwrap_or("")
        .contains("colab-safe-run -Gpu G4"));

    let colab_blocked = send_http(addr, "POST", "/api/colab/batch-script", Some(r#"{"gpu":"A100"}"#)).await;
    assert_eq!(colab_blocked.status, 400);

    let turret = load_gold_fixture_source("01-kitbash-turret").expect("load turret");
    let opts = t2a_types::ConversionOptions {
        targets: vec![t2a_types::EngineTarget::CanonicalGlb],
        resolution: t2a_types::TextureResolution::Res512,
        ssaa_factor: t2a_types::SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: true,
        ..t2a_types::ConversionOptions::default()
    };
    let create_body = json!({
        "sourceCode": turret.source,
        "fileName": turret.descriptor.file_name,
        "options": opts
    })
    .to_string();
    let create_res = send_http(addr, "POST", "/api/jobs", Some(&create_body)).await;
    assert_eq!(create_res.status, 201);
    let create_json: Value = serde_json::from_slice(&create_res.body).expect("create job JSON");
    let job_id = create_json["jobId"].as_str().expect("jobId").to_string();

    let (sse_status, sse_ct, sse_events) =
        collect_sse_events(addr, &format!("/api/jobs/{job_id}/events")).await;
    assert_eq!(sse_status, 200);
    assert!(sse_ct.contains("text/event-stream"), "unexpected SSE content-type: {sse_ct}");
    assert!(sse_events.len() >= 5, "expected >= 5 SSE events, got {}", sse_events.len());
    assert_eq!(
        sse_events.last().and_then(|e| e["status"].as_str()),
        Some("completed"),
        "last SSE event should be completed: {sse_events:?}"
    );

    let jobs_res = send_http(addr, "GET", "/api/jobs", None).await;
    assert_eq!(jobs_res.status, 200);
    let jobs_json: Value = serde_json::from_slice(&jobs_res.body).expect("jobs JSON");
    assert!(jobs_json["jobs"]
        .as_array()
        .expect("jobs list")
        .iter()
        .any(|j| j["jobId"] == job_id && j["status"] == "completed"));

    let detail_res = send_http(addr, "GET", &format!("/api/jobs/{job_id}"), None).await;
    assert_eq!(detail_res.status, 200);
    let detail_json: Value = serde_json::from_slice(&detail_res.body).expect("job detail JSON");
    assert_eq!(detail_json["status"], "completed");
    assert!(detail_json["manifest"].is_object());
    assert_eq!(
        detail_json["parityReport"]["passed"],
        true,
        "parity failed: {}",
        detail_json["parityReport"]
    );
    assert!(detail_json["artifacts"]["canonicalGlbUrl"].is_string());

    let glb_res = send_http(
        addr,
        "GET",
        &format!("/api/jobs/{job_id}/artifacts/canonical/asset.glb"),
        None,
    )
    .await;
    assert_eq!(glb_res.status, 200);
    assert_eq!(
        glb_res.headers.get("content-type").map(String::as_str),
        Some("model/gltf-binary")
    );
    assert_eq!(&glb_res.body[..4], b"glTF");

    let sheet_res = send_http(
        addr,
        "GET",
        &format!("/api/jobs/{job_id}/artifacts/qa-contact-sheet.png"),
        None,
    )
    .await;
    assert_eq!(sheet_res.status, 200);
    assert_eq!(
        sheet_res.headers.get("content-type").map(String::as_str),
        Some("image/png")
    );
    assert_eq!(&sheet_res.body[..8], b"\x89PNG\r\n\x1a\n");

    let trav1 = send_http(
        addr,
        "GET",
        &format!("/api/jobs/{job_id}/artifacts/../../etc/passwd"),
        None,
    )
    .await;
    assert_eq!(trav1.status, 403, "literal .. traversal must return 403");

    let trav2 = send_http(
        addr,
        "GET",
        &format!("/api/jobs/{job_id}/artifacts/%2e%2e%2fsecret.txt"),
        None,
    )
    .await;
    assert_eq!(trav2.status, 403, "encoded .. traversal must return 403");

    let outside = data_dir.join("outside-secret.txt");
    fs::write(&outside, b"secret").expect("write outside secret");
    let link_target = data_dir.join("artifacts").join(&job_id).join("symlink_escape.txt");
    #[cfg(windows)]
    let link_ok = std::os::windows::fs::symlink_file(&outside, &link_target).is_ok();
    #[cfg(unix)]
    let link_ok = std::os::unix::fs::symlink(&outside, &link_target).is_ok();
    if link_ok {
        let sym = send_http(addr, "GET", &format!("/api/jobs/{job_id}/artifacts/symlink_escape.txt"), None).await;
        assert_eq!(sym.status, 403, "symlink escape must return 403");
    }

    let cancel_done = send_http(addr, "POST", &format!("/api/jobs/{job_id}/cancel"), None).await;
    assert_eq!(cancel_done.status, 200);
    let cancel_missing = send_http(addr, "POST", "/api/jobs/nonexistent-id/cancel", None).await;
    assert_eq!(cancel_missing.status, 404);

    server.shutdown();
    let _ = fs::remove_dir_all(&data_dir);
}
