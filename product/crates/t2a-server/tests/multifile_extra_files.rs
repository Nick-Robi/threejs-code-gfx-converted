use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use t2a_server::{start_server, ServerConfig};
use t2a_types::{ConversionOptions, EngineTarget, SsaaFactor, TextureResolution};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn http_json(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, Value) {
    let mut sock = TcpStream::connect(addr).await.expect("connect");
    let payload = body.unwrap_or("").as_bytes();
    let head = if body.is_some() {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            payload.len()
        )
    } else {
        format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
    };
    sock.write_all(head.as_bytes()).await.expect("write head");
    if !payload.is_empty() {
        sock.write_all(payload).await.expect("write body");
    }
    sock.flush().await.expect("flush");
    let mut raw = Vec::new();
    sock.read_to_end(&mut raw).await.expect("read");
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("sep");
    let hdr = String::from_utf8_lossy(&raw[..split]);
    let status: u16 = hdr
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .expect("status")
        .parse()
        .expect("u16");
    let mut bytes = &raw[split + 4..];
    let body_vec = if hdr.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        let mut decoded = Vec::new();
        while let Some(p) = bytes.windows(2).position(|w| w == b"\r\n") {
            let n = usize::from_str_radix(String::from_utf8_lossy(&bytes[..p]).trim(), 16).unwrap_or(0);
            bytes = &bytes[p + 2..];
            if n == 0 || bytes.len() < n {
                break;
            }
            decoded.extend_from_slice(&bytes[..n]);
            bytes = &bytes[(n + 2).min(bytes.len())..];
        }
        decoded
    } else {
        bytes.to_vec()
    };
    let parsed: Value = serde_json::from_slice(&body_vec).expect("json response");
    (status, parsed)
}

#[tokio::test]
async fn post_jobs_resolves_nested_entry_and_parent_extra_files() {
    let data_dir: PathBuf = std::env::temp_dir().join(format!(
        "t2a-server-multifile-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&data_dir);
    fs::create_dir_all(&data_dir).expect("create temp dir");

    let srv = start_server(ServerConfig {
        host: "127.0.0.1".to_string(),
        port: 0,
        data_dir: data_dir.clone(),
        enable_blender: false,
        capture_width: 512,
        capture_height: 512,
    })
    .await
    .expect("start server");

    let entry_tsx = r##"
import { ACCENT_COLOR, BOX_SIZE } from "../shared/palette";
export default function NestedProp() {
  return (
    <mesh name="nested_cube" position={[0, BOX_SIZE * 0.5, 0]}>
      <boxGeometry args={[BOX_SIZE, BOX_SIZE, BOX_SIZE]} />
      <meshStandardMaterial color={ACCENT_COLOR} roughness={0.35} metalness={0.2} />
    </mesh>
  );
}
"##;
    let palette_ts = r##"
export const ACCENT_COLOR = "#0ea5e9";
export const BOX_SIZE = 0.85;
"##;

    let options = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };

    let req_body = json!({
        "sourceCode": entry_tsx,
        "fileName": "scenes/entry.tsx",
        "extraFiles": {
            "shared/palette.ts": palette_ts
        },
        "options": options
    })
    .to_string();

    let (status, created) = http_json(srv.addr, "POST", "/api/jobs", Some(&req_body)).await;
    assert_eq!(status, 201, "POST /api/jobs failed: {created}");
    let job_id = created["jobId"].as_str().expect("jobId").to_string();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    let final_detail = loop {
        let (st, detail) = http_json(srv.addr, "GET", &format!("/api/jobs/{job_id}"), None).await;
        assert_eq!(st, 200);
        let state = detail["status"].as_str().unwrap_or("");
        if matches!(state, "completed" | "failed" | "cancelled") {
            break detail;
        }
        assert!(tokio::time::Instant::now() < deadline, "job timed out: {detail}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    };

    assert_eq!(final_detail["status"], "completed", "job detail: {final_detail}");
    assert_eq!(
        final_detail["parityReport"]["passed"],
        true,
        "parity failed: {}",
        final_detail["parityReport"]
    );

    srv.shutdown();
    let _ = fs::remove_dir_all(&data_dir);
}
