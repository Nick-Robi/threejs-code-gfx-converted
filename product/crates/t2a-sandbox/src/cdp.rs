use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use t2a_types::{BlockedRequestRecord, SandboxConsoleEntry, T2aError, T2aResult};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout, Instant};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;
use tracing::warn;

pub use crate::cdp_events::is_sandbox_url_allowed;
use crate::cdp_events::{
    fetch_enable_params, format_exception_details, handle_cdp_event, CdpEventLog,
};
use crate::cdp_frame::parse_cdp_frame;

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

struct PendingRequest<'a> {
    pending: &'a PendingMap,
    id: u64,
}

impl Drop for PendingRequest<'_> {
    fn drop(&mut self) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
    }
}

pub struct CdpClient {
    next_id: Arc<AtomicU64>,
    outbound_tx: mpsc::UnboundedSender<String>,
    pending: PendingMap,
    events: Arc<Mutex<CdpEventLog>>,
    session_id: String,
    target_id: String,
    reader_task: JoinHandle<()>,
    writer_task: JoinHandle<()>,
}

impl CdpClient {
    pub async fn connect_and_attach(ws_url: &str, allowed_port: u16) -> T2aResult<Self> {
        let mut ws_cfg = WebSocketConfig::default();
        ws_cfg.max_message_size = None;
        ws_cfg.max_frame_size = None;

        let (ws_stream, _) =
            tokio_tungstenite::connect_async_with_config(ws_url, Some(ws_cfg), false)
                .await
                .map_err(|err| {
                    T2aError::Sandbox(format!("CDP WebSocket connect failed ({ws_url}): {err}"))
                })?;

        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<String>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let events = Arc::new(Mutex::new(CdpEventLog::default()));
        let next_id = Arc::new(AtomicU64::new(1));

        let writer_task = tokio::spawn(async move {
            while let Some(text) = outbound_rx.recv().await {
                if ws_sink.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
            let _ = ws_sink.close().await;
        });

        let pending_reader = Arc::clone(&pending);
        let events_reader = Arc::clone(&events);
        let next_id_reader = Arc::clone(&next_id);
        let outbound_reader = outbound_tx.clone();

        let reader_task = tokio::spawn(async move {
            while let Some(Ok(frame)) = ws_source.next().await {
                let text = match frame {
                    Message::Text(t) => t,
                    Message::Close(_) => break,
                    _ => continue,
                };
                let Some(val) = parse_cdp_frame(text.as_str()) else {
                    warn!(
                        bytes = text.len(),
                        "dropping unparseable CDP WebSocket frame"
                    );
                    continue;
                };
                if let Some(id) = val.get("id").and_then(Value::as_u64) {
                    let tx = pending_reader
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&id);
                    if let Some(sender) = tx {
                        if let Some(err) = val.get("error") {
                            let _ = sender.send(Err(err.to_string()));
                        } else {
                            let res = val.get("result").cloned().unwrap_or(Value::Null);
                            let _ = sender.send(Ok(res));
                        }
                    }
                } else {
                    handle_cdp_event(
                        &val,
                        allowed_port,
                        &next_id_reader,
                        &outbound_reader,
                        &events_reader,
                    );
                }
            }
            let mut guard = pending_reader.lock().unwrap_or_else(|e| e.into_inner());
            for (_, sender) in guard.drain() {
                let _ = sender.send(Err("CDP WebSocket closed".to_string()));
            }
        });

        let mut client = Self {
            next_id,
            outbound_tx,
            pending,
            events,
            session_id: String::new(),
            target_id: String::new(),
            reader_task,
            writer_task,
        };

        let created = client
            .send_raw(
                None,
                "Target.createTarget",
                json!({ "url": "about:blank" }),
                Duration::from_secs(10),
            )
            .await?;
        let target_id = created
            .get("targetId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                T2aError::Sandbox("Target.createTarget returned no targetId".to_string())
            })?
            .to_string();

        let attached = client
            .send_raw(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target_id, "flatten": true }),
                Duration::from_secs(10),
            )
            .await?;
        let session_id = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                T2aError::Sandbox("Target.attachToTarget returned no sessionId".to_string())
            })?
            .to_string();

        client.target_id = target_id;
        client.session_id = session_id;

        client
            .send_page("Page.enable", json!({}), Duration::from_secs(10))
            .await?;
        client
            .send_page("Runtime.enable", json!({}), Duration::from_secs(10))
            .await?;
        client.set_fetch_intercept_all(true).await?;

        Ok(client)
    }

    pub async fn set_fetch_intercept_all(&self, intercept_all: bool) -> T2aResult<()> {
        let _ = self
            .send_page("Fetch.disable", json!({}), Duration::from_secs(5))
            .await;
        self.send_page(
            "Fetch.enable",
            fetch_enable_params(intercept_all),
            Duration::from_secs(10),
        )
        .await?;
        Ok(())
    }

    async fn send_raw(
        &self,
        session_id: Option<&str>,
        method: &str,
        params: Value,
        wait_timeout: Duration,
    ) -> T2aResult<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, tx);
        let _request = PendingRequest {
            pending: &self.pending,
            id,
        };

        let mut payload = json!({
            "id": id,
            "method": method,
            "params": params
        });
        if let Some(sid) = session_id {
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("sessionId".to_string(), Value::String(sid.to_string()));
            }
        }
        self.outbound_tx
            .send(payload.to_string())
            .map_err(|_| T2aError::Sandbox(format!("CDP channel closed sending {method}")))?;

        match timeout(wait_timeout, rx).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(err))) => Err(T2aError::Sandbox(format!("CDP {method} failed: {err}"))),
            Ok(Err(_)) => Err(T2aError::Sandbox(format!("CDP {method} response dropped"))),
            Err(_) => Err(T2aError::Sandbox(format!(
                "CDP {method} timed out after {}ms",
                wait_timeout.as_millis()
            ))),
        }
    }

    pub async fn send_page(
        &self,
        method: &str,
        params: Value,
        wait_timeout: Duration,
    ) -> T2aResult<Value> {
        self.send_raw(Some(&self.session_id), method, params, wait_timeout)
            .await
    }

    pub async fn set_viewport(&self, width: u32, height: u32) -> T2aResult<()> {
        self.send_page(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": width,
                "height": height,
                "deviceScaleFactor": 1,
                "mobile": false
            }),
            Duration::from_secs(10),
        )
        .await?;
        Ok(())
    }

    pub async fn navigate(&self, url: &str, wait_timeout: Duration) -> T2aResult<()> {
        let res = self
            .send_page("Page.navigate", json!({ "url": url }), wait_timeout)
            .await?;
        if let Some(err_text) = res.get("errorText").and_then(Value::as_str) {
            if !err_text.is_empty() {
                return Err(T2aError::Sandbox(format!(
                    "Page.navigate({url}) failed: {err_text}"
                )));
            }
        }
        Ok(())
    }

    pub async fn evaluate_json<T: DeserializeOwned>(
        &self,
        expr: &str,
        wait_timeout: Duration,
    ) -> T2aResult<T> {
        let res = self
            .send_page(
                "Runtime.evaluate",
                json!({
                    "expression": expr,
                    "awaitPromise": true,
                    "returnByValue": true,
                    "userGesture": true
                }),
                wait_timeout,
            )
            .await?;
        if let Some(details) = res.get("exceptionDetails") {
            return Err(T2aError::Sandbox(format!(
                "JS evaluation error: {}",
                format_exception_details(details)
            )));
        }
        let value = res.pointer("/result/value").cloned().unwrap_or(Value::Null);
        serde_json::from_value(value)
            .map_err(|err| T2aError::Sandbox(format!("CDP JSON deserialize error: {err}")))
    }

    pub async fn wait_for_expr(&self, expr: &str, wait_timeout: Duration) -> T2aResult<()> {
        let deadline = Instant::now() + wait_timeout;
        let wrapped = format!("Boolean({expr})");
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let errs = self.console_errors();
                let suffix = if errs.is_empty() {
                    String::new()
                } else {
                    format!("; console errors: {}", errs.join(" | "))
                };
                return Err(T2aError::Sandbox(format!(
                    "timed out waiting for expression `{expr}` after {}ms{suffix}",
                    wait_timeout.as_millis()
                )));
            }
            let step_timeout = remaining.min(Duration::from_secs(5));
            if let Ok(true) = self.evaluate_json::<bool>(&wrapped, step_timeout).await {
                return Ok(());
            }
            sleep(Duration::from_millis(25)).await;
        }
    }

    pub fn console_errors(&self) -> Vec<String> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .console_errors
            .clone()
    }

    pub fn console_logs(&self) -> Vec<SandboxConsoleEntry> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .console_logs
            .clone()
    }

    pub fn blocked_requests(&self) -> Vec<BlockedRequestRecord> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .blocked_requests
            .clone()
    }

    pub async fn close_browser(&self) {
        if !self.target_id.is_empty() {
            let _ = self
                .send_raw(
                    None,
                    "Target.closeTarget",
                    json!({ "targetId": self.target_id }),
                    Duration::from_millis(800),
                )
                .await;
        }
        let _ = self
            .send_raw(None, "Browser.close", json!({}), Duration::from_millis(800))
            .await;
    }
}

impl Drop for CdpClient {
    fn drop(&mut self) {
        self.reader_task.abort();
        self.writer_task.abort();
    }
}

#[cfg(test)]
mod audit_sandbox_tests;
