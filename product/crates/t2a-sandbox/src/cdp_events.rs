use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use t2a_types::{BlockedRequestRecord, SandboxConsoleEntry};
use tokio::sync::mpsc;
use tracing::debug;
use url::Url;

#[derive(Debug, Default)]
pub(crate) struct CdpEventLog {
    pub(crate) console_errors: Vec<String>,
    pub(crate) console_logs: Vec<SandboxConsoleEntry>,
    pub(crate) blocked_requests: Vec<BlockedRequestRecord>,
}

pub(crate) fn fetch_enable_params(intercept_all: bool) -> Value {
    if intercept_all {
        json!({
            "patterns": [{ "urlPattern": "*", "requestStage": "Request" }]
        })
    } else {
        json!({
            "patterns": [
                { "urlPattern": "https://*", "requestStage": "Request" },
                { "urlPattern": "file://*", "requestStage": "Request" },
                { "urlPattern": "ftp://*", "requestStage": "Request" },
                { "urlPattern": "ws://*", "requestStage": "Request" },
                { "urlPattern": "wss://*", "requestStage": "Request" }
            ]
        })
    }
}

pub fn is_sandbox_url_allowed(raw_url: &str, allowed_port: u16) -> bool {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    match parsed.scheme() {
        "blob" | "data" | "about" => true,
        "http" => {
            parsed.username().is_empty()
                && parsed.password().is_none()
                && parsed.host_str() == Some("127.0.0.1")
                && parsed.port() == Some(allowed_port)
        }
        _ => false,
    }
}

pub(crate) fn format_remote_arg(arg: &Value) -> String {
    if let Some(v) = arg.get("value") {
        if let Some(s) = v.as_str() {
            return s.to_string();
        }
        return v.to_string();
    }
    if let Some(desc) = arg.get("description").and_then(Value::as_str) {
        return desc.to_string();
    }
    if let Some(unser) = arg.get("unserializableValue").and_then(Value::as_str) {
        return unser.to_string();
    }
    arg.get("type")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string()
}

pub(crate) fn format_exception_details(details: &Value) -> String {
    if let Some(desc) = details
        .pointer("/exception/description")
        .and_then(Value::as_str)
    {
        return desc.to_string();
    }
    if let Some(val) = details.pointer("/exception/value").and_then(Value::as_str) {
        return val.to_string();
    }
    let text = details
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("Uncaught browser exception");
    let line = details.get("lineNumber").and_then(Value::as_u64);
    let col = details.get("columnNumber").and_then(Value::as_u64);
    match (line, col) {
        (Some(l), Some(c)) => format!("{text} (line {l}:{c})"),
        _ => text.to_string(),
    }
}

fn send_fetch_decision(
    next_id: &AtomicU64,
    outbound_tx: &mpsc::UnboundedSender<String>,
    session_id: Option<&str>,
    request_id: &str,
    allowed: bool,
) {
    let id = next_id.fetch_add(1, Ordering::Relaxed);
    let mut payload = if allowed {
        json!({
            "id": id,
            "method": "Fetch.continueRequest",
            "params": { "requestId": request_id }
        })
    } else {
        json!({
            "id": id,
            "method": "Fetch.failRequest",
            "params": {
                "requestId": request_id,
                "errorReason": "BlockedByClient"
            }
        })
    };
    if let Some(sid) = session_id {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("sessionId".to_string(), Value::String(sid.to_string()));
        }
    }
    let _ = outbound_tx.send(payload.to_string());
}

pub(crate) fn handle_cdp_event(
    msg: &Value,
    allowed_port: u16,
    next_id: &AtomicU64,
    outbound_tx: &mpsc::UnboundedSender<String>,
    events: &Arc<Mutex<CdpEventLog>>,
) {
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        return;
    };
    let params = msg.get("params").unwrap_or(&Value::Null);
    match method {
        "Fetch.requestPaused" => {
            let Some(request_id) = params.get("requestId").and_then(Value::as_str) else {
                return;
            };
            let url = params
                .pointer("/request/url")
                .and_then(Value::as_str)
                .unwrap_or("");
            let resource_type = params
                .get("resourceType")
                .and_then(Value::as_str)
                .unwrap_or("Other")
                .to_string();
            let allowed = is_sandbox_url_allowed(url, allowed_port);
            if !allowed {
                debug!(url = %url, resource_type = %resource_type, "SSRF guard blocked request");
                let mut log = events.lock().unwrap_or_else(|e| e.into_inner());
                log.blocked_requests.push(BlockedRequestRecord {
                    url: url.to_string(),
                    resource_type,
                    reason: "BlockedByClient".to_string(),
                });
            }
            let sid = msg.get("sessionId").and_then(Value::as_str);
            send_fetch_decision(next_id, outbound_tx, sid, request_id, allowed);
        }
        "Runtime.consoleAPICalled" => {
            let kind = params
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("log")
                .to_string();
            let text = params
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(format_remote_arg)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let mut log = events.lock().unwrap_or_else(|e| e.into_inner());
            if kind == "error" || kind == "assert" {
                log.console_errors.push(text.clone());
            }
            log.console_logs.push(SandboxConsoleEntry { kind, text });
        }
        "Runtime.exceptionThrown" => {
            let details = params.get("exceptionDetails").unwrap_or(&Value::Null);
            let text = format_exception_details(details);
            let mut log = events.lock().unwrap_or_else(|e| e.into_inner());
            log.console_errors.push(text.clone());
            log.console_logs.push(SandboxConsoleEntry {
                kind: "exception".to_string(),
                text,
            });
        }
        _ => {}
    }
}
