use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use t2a_types::{T2aError, T2aResult};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout, Instant};
use tracing::debug;

pub use crate::discovery::discover_chromium_binary;

static PROFILE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct ChromiumLaunchConfig {
    pub executable: Option<PathBuf>,
    pub startup_timeout_ms: u64,
    pub extra_args: Vec<String>,
}

impl Default for ChromiumLaunchConfig {
    fn default() -> Self {
        Self {
            executable: None,
            startup_timeout_ms: 20_000,
            extra_args: Vec::new(),
        }
    }
}

pub struct ChromiumProcess {
    child: Option<Child>,
    ws_url: String,
    user_data_dir: PathBuf,
    stderr_task: Option<JoinHandle<()>>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DevToolsVersionResponse {
    web_socket_debugger_url: Option<String>,
}

fn create_unique_profile_dir() -> T2aResult<PathBuf> {
    let pid = std::process::id();
    let seq = PROFILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("t2a-chrome-{pid}-{nanos}-{seq}"));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn parse_devtools_ws_line(line: &str) -> Option<String> {
    let idx = line.find("DevTools listening on ")?;
    let ws = line[idx + "DevTools listening on ".len()..].trim();
    if ws.starts_with("ws://") || ws.starts_with("wss://") {
        Some(ws.to_string())
    } else {
        None
    }
}

async fn fetch_json_version_ws(port: u16) -> Option<String> {
    let addr = format!("127.0.0.1:{port}");
    let mut stream = timeout(Duration::from_millis(800), TcpStream::connect(&addr))
        .await
        .ok()?
        .ok()?;
    let req = format!(
        "GET /json/version HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.ok()?;
    let mut buf = Vec::new();
    timeout(Duration::from_millis(800), stream.read_to_end(&mut buf))
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&buf);
    let (_, body) = text.split_once("\r\n\r\n")?;
    let json_start = body.find('{')?;
    let json_end = body.rfind('}')?;
    let parsed: DevToolsVersionResponse =
        serde_json::from_str(&body[json_start..=json_end]).ok()?;
    parsed.web_socket_debugger_url
}

async fn poll_active_port_ws(profile_dir: &Path) -> Option<String> {
    let path = profile_dir.join("DevToolsActivePort");
    let raw = tokio::fs::read_to_string(&path).await.ok()?;
    let mut lines = raw.lines();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    if let Some(ws) = fetch_json_version_ws(port).await {
        return Some(ws);
    }
    let ws_path = lines.next()?.trim();
    if ws_path.starts_with('/') {
        Some(format!("ws://127.0.0.1:{port}{ws_path}"))
    } else {
        None
    }
}

fn format_stderr_tail(tail: &Arc<Mutex<VecDeque<String>>>) -> String {
    let guard = tail.lock().unwrap_or_else(|e| e.into_inner());
    guard.iter().cloned().collect::<Vec<_>>().join(" | ")
}

fn remove_dir_best_effort(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

fn chromium_platform_sandbox_args(
    exe_path: &str,
    is_linux: bool,
    force_no_sandbox: bool,
) -> Vec<&'static str> {
    let is_playwright_bin = exe_path.to_ascii_lowercase().contains("ms-playwright");
    let mut args = Vec::new();
    if is_playwright_bin {
        // WHY(platform): Windows AppContainer blocks Chromium helpers launched from %LOCALAPPDATA%\ms-playwright.
        args.push("--no-sandbox");
    } else if is_linux || force_no_sandbox {
        // WHY(platform): Linux AppArmor userns restrictions abort Chromium's zygote without `--no-sandbox`.
        args.push("--no-sandbox");
    }
    if is_linux {
        // WHY(platform): Linux CI and container runners have small `/dev/shm` mounts that crash Chromium canvas captures.
        args.push("--disable-dev-shm-usage");
    }
    args
}

impl ChromiumProcess {
    pub async fn launch(config: &ChromiumLaunchConfig) -> T2aResult<Self> {
        let exe = match &config.executable {
            Some(path) => path.clone(),
            None => discover_chromium_binary()?,
        };
        let user_data_dir = create_unique_profile_dir()?;
        debug!(executable = %exe.display(), profile = %user_data_dir.display(), "launching Chromium");

        let exe_str = exe.to_string_lossy();
        let force_no_sandbox = std::env::var("T2A_CHROME_NO_SANDBOX")
            .map(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
            .unwrap_or(false);

        let mut cmd = Command::new(&exe);
        cmd.arg("--headless=new")
            .arg("--enable-unsafe-webgpu")
            .arg("--ignore-gpu-blocklist")
            .arg("--enable-unsafe-swiftshader")
            .arg("--disable-gpu-sandbox")
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", user_data_dir.display()))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-background-networking")
            .arg("--disable-component-update")
            .arg("--disable-default-apps")
            .arg("--disable-extensions")
            .arg("--disable-sync")
            .arg("--mute-audio")
            .arg("--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1");
        for arg in chromium_platform_sandbox_args(
            &exe_str,
            cfg!(target_os = "linux"),
            force_no_sandbox,
        ) {
            cmd.arg(arg);
        }
        cmd.args(&config.extra_args)
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|err| {
            remove_dir_best_effort(&user_data_dir);
            T2aError::Sandbox(format!("failed to spawn {}: {err}", exe.display()))
        })?;

        let stderr = child.stderr.take().ok_or_else(|| {
            T2aError::Sandbox("Chromium process stderr pipe unavailable".to_string())
        })?;
        let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(32)));
        let tail_clone = Arc::clone(&stderr_tail);
        let (ws_tx, mut ws_rx) = oneshot::channel::<String>();

        let stderr_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            let mut tx = Some(ws_tx);
            while let Ok(Some(line)) = reader.next_line().await {
                if let Some(ws) = parse_devtools_ws_line(&line) {
                    if let Some(sender) = tx.take() {
                        let _ = sender.send(ws);
                    }
                }
                let mut guard = tail_clone.lock().unwrap_or_else(|e| e.into_inner());
                if guard.len() >= 32 {
                    guard.pop_front();
                }
                guard.push_back(line);
            }
        });

        let deadline = Instant::now() + Duration::from_millis(config.startup_timeout_ms.max(1000));
        let ws_url = loop {
            if let Ok(ws) = ws_rx.try_recv() {
                break ws;
            }
            if let Some(ws) = poll_active_port_ws(&user_data_dir).await {
                break ws;
            }
            if let Ok(Some(status)) = child.try_wait() {
                let tail = format_stderr_tail(&stderr_tail);
                stderr_task.abort();
                remove_dir_best_effort(&user_data_dir);
                return Err(T2aError::Sandbox(format!(
                    "Chromium exited before DevTools ready ({status}): {tail}"
                )));
            }
            if Instant::now() >= deadline {
                let _ = child.kill().await;
                let tail = format_stderr_tail(&stderr_tail);
                stderr_task.abort();
                remove_dir_best_effort(&user_data_dir);
                return Err(T2aError::Sandbox(format!(
                    "timed out waiting for Chromium DevTools endpoint after {}ms: {tail}",
                    config.startup_timeout_ms
                )));
            }
            sleep(Duration::from_millis(25)).await;
        };

        debug!(ws_url = %ws_url, "Chromium DevTools ready");
        Ok(Self {
            child: Some(child),
            ws_url,
            user_data_dir,
            stderr_task: Some(stderr_task),
            stderr_tail,
        })
    }

    pub fn ws_url(&self) -> &str {
        &self.ws_url
    }

    pub fn stderr_summary(&self) -> String {
        format_stderr_tail(&self.stderr_tail)
    }

    pub async fn shutdown(&mut self) {
        if let Some(mut child) = self.child.take() {
            let waited = timeout(Duration::from_millis(1200), child.wait()).await;
            if waited.is_err() {
                let _ = child.kill().await;
                let _ = timeout(Duration::from_millis(1000), child.wait()).await;
            }
        }
        if let Some(task) = self.stderr_task.take() {
            task.abort();
        }
        // WHY(platform): Windows Chromium helper processes hold user-data-dir locks briefly after exit.
        for _ in 0..8 {
            if !self.user_data_dir.exists() || std::fs::remove_dir_all(&self.user_data_dir).is_ok()
            {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    }
}

impl Drop for ChromiumProcess {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
        }
        if let Some(task) = self.stderr_task.take() {
            task.abort();
        }
        remove_dir_best_effort(&self.user_data_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::chromium_platform_sandbox_args;

    #[test]
    fn linux_system_chrome_disables_zygote_sandbox_and_dev_shm() {
        assert_eq!(
            chromium_platform_sandbox_args("/usr/bin/google-chrome", true, false),
            vec!["--no-sandbox", "--disable-dev-shm-usage"]
        );
        assert_eq!(
            chromium_platform_sandbox_args(
                "/home/runner/.cache/ms-playwright/chromium-1200/chrome-linux/chrome",
                true,
                false
            ),
            vec!["--no-sandbox", "--disable-dev-shm-usage"]
        );
        assert!(chromium_platform_sandbox_args(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            false,
            false
        )
        .is_empty());
        assert_eq!(
            chromium_platform_sandbox_args(
                r"C:\Users\dev\AppData\Local\ms-playwright\chromium-1200\chrome-win64\chrome.exe",
                false,
                false
            ),
            vec!["--no-sandbox"]
        );
        assert_eq!(
            chromium_platform_sandbox_args(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                false,
                true
            ),
            vec!["--no-sandbox"]
        );
    }
}
