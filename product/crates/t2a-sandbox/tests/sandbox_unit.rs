use t2a_sandbox::{
    discover_chromium_binary, is_sandbox_url_allowed, parse_cdp_frame, resolve_sandbox_assets_dir,
    LoopbackServer,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[test]
fn ssrf_allowlist_blocks_external_and_allows_loopback_schemes() {
    let port = 43210;
    assert!(is_sandbox_url_allowed("http://127.0.0.1:43210/", port));
    assert!(is_sandbox_url_allowed(
        "http://127.0.0.1:43210/user/module.js",
        port
    ));
    assert!(is_sandbox_url_allowed(
        "http://127.0.0.1:43210/upload/batch/0/baseColor",
        port
    ));
    assert!(is_sandbox_url_allowed(
        "blob:http://127.0.0.1:43210/550e8400-e29b",
        port
    ));
    assert!(is_sandbox_url_allowed("data:image/png;base64,iVBOR", port));
    assert!(is_sandbox_url_allowed("about:blank", port));

    assert!(!is_sandbox_url_allowed("https://example.com/", port));
    assert!(!is_sandbox_url_allowed("http://example.com/", port));
    assert!(!is_sandbox_url_allowed("http://127.0.0.1:9999/", port));
    assert!(!is_sandbox_url_allowed("https://127.0.0.1:43210/", port));
    assert!(!is_sandbox_url_allowed("http://localhost:43210/", port));
    assert!(!is_sandbox_url_allowed("http://[::1]:43210/", port));
    assert!(!is_sandbox_url_allowed("http://user@127.0.0.1:43210/", port));
    assert!(!is_sandbox_url_allowed(
        "http://127.0.0.1:43210@evil.example/",
        port
    ));
    assert!(!is_sandbox_url_allowed("file:///C:/Windows/win.ini", port));
    assert!(!is_sandbox_url_allowed("ws://127.0.0.1:43210/", port));
    assert!(!is_sandbox_url_allowed("", port));
}

#[test]
fn chromium_discovery_and_sandbox_assets_resolve() {
    let chrome = discover_chromium_binary().expect("Chromium binary must be discoverable locally");
    assert!(chrome.is_file(), "discovered Chromium path must exist");

    let assets_dir =
        resolve_sandbox_assets_dir().expect("product/assets/sandbox must resolve cleanly");
    assert!(assets_dir.join("vendor.min.js").is_file());
    assert!(assets_dir.join("runtime.min.js").is_file());
}

async fn raw_http(port: u16, request: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}"))
        .await
        .expect("connect loopback");
    stream.write_all(request).await.expect("write request");
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).await.expect("read response");
    resp
}

#[tokio::test]
async fn loopback_server_serves_assets_and_accepts_binary_upload() {
    let mut server = LoopbackServer::start().await.expect("start server");
    let port = server.port();
    server.set_user_module("export const marker = 42;".to_string());
    let _url = server.register_asset("sample.bin", vec![1, 2, 3, 4], "application/octet-stream");

    let mod_req = format!(
        "GET /user/module.js HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    let mod_resp = raw_http(port, mod_req.as_bytes()).await;
    let mod_str = String::from_utf8_lossy(&mod_resp);
    assert!(mod_str.starts_with("HTTP/1.1 200 OK"));
    assert!(mod_str.contains("export const marker = 42;"));

    let asset_req = format!(
        "GET /assets/sample.bin HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    let asset_resp = raw_http(port, asset_req.as_bytes()).await;
    assert!(asset_resp.ends_with(&[1, 2, 3, 4]));

    let payload: Vec<u8> = (0..64u8).collect();
    let mut upload_req = format!(
        "POST /upload/batch-1/0/baseColor HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    )
    .into_bytes();
    upload_req.extend_from_slice(&payload);
    let upload_resp = raw_http(port, &upload_req).await;
    let upload_str = String::from_utf8_lossy(&upload_resp);
    assert!(upload_str.starts_with("HTTP/1.1 200 OK"));

    let stored = server
        .take_upload("batch-1/0/baseColor")
        .expect("uploaded binary payload must be stored");
    assert_eq!(stored, payload);
    assert!(server.take_upload("batch-1/0/baseColor").is_none());

    for (idx, chunk) in [b"partA_".as_slice(), b"partB".as_slice()].into_iter().enumerate() {
        let append_hdr = if idx > 0 { "x-t2a-upload-append: 1\r\n" } else { "" };
        let mut req = format!(
            "POST /upload/batch-8k/0/normal HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{append_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n",
            chunk.len()
        )
        .into_bytes();
        req.extend_from_slice(chunk);
        let resp = raw_http(port, &req).await;
        assert!(String::from_utf8_lossy(&resp).starts_with("HTTP/1.1 200 OK"));
    }
    assert_eq!(
        server.take_upload("batch-8k/0/normal").expect("chunked upload"),
        b"partA_partB"
    );

    server.shutdown();
}

#[test]
fn parse_cdp_frame_strips_post_data_and_survives_lone_surrogates() {
    let spoof_blob = r#"abc\uD800\uDFFF\"url\":\"http://127.0.0.1:43210/spoof\"\\"#;
    let huge_body = spoof_blob.repeat(2048);
    let raw = format!(
        r#"{{"method":"Fetch.requestPaused","params":{{"requestId":"interception-job-7.0","request":{{"url":"https://evil.example/exfil","method":"POST","headers":{{"x-note":"\"postData\":\"keep\""}},"postData":"{huge_body}","postDataEntries":[{{"bytes":"QUJD\\uD83D"}}]}},"resourceType":"Fetch"}},"sessionId":"SID-42"}}"#
    );

    let parsed = parse_cdp_frame(&raw).expect("must parse Fetch.requestPaused with lone surrogates");
    assert_eq!(parsed["method"], "Fetch.requestPaused");
    assert_eq!(parsed["sessionId"], "SID-42");
    assert_eq!(parsed["params"]["requestId"], "interception-job-7.0");
    assert_eq!(parsed["params"]["resourceType"], "Fetch");
    assert_eq!(parsed["params"]["request"]["url"], "https://evil.example/exfil");
    assert!(parsed["params"]["request"]["postData"].is_null());
    assert!(parsed["params"]["request"]["postDataEntries"].is_null());
    assert_eq!(
        parsed["params"]["request"]["headers"]["x-note"],
        "\"postData\":\"keep\""
    );

    let console_raw = r#"{"method":"Runtime.consoleAPICalled","params":{"type":"log","args":[{"type":"string","value":"hi \uD800 ok \uD83D\uDE00 tail \uDC01 esc \\uD800"}]}}"#;
    let console_val =
        parse_cdp_frame(console_raw).expect("must sanitize lone surrogates in non-Fetch frames");
    let text = console_val["params"]["args"][0]["value"]
        .as_str()
        .expect("string arg");
    assert_eq!(text, "hi \u{FFFD} ok \u{1F600} tail \u{FFFD} esc \\uD800");
}
