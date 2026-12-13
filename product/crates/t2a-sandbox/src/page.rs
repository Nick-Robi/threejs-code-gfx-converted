use std::collections::HashMap;
use std::time::Duration;

use t2a_types::{T2aError, T2aResult};

use crate::browser::{ChromiumLaunchConfig, ChromiumProcess};
use crate::cdp::CdpClient;
use crate::server::LoopbackServer;

pub(crate) struct SandboxPage {
    pub(crate) browser: ChromiumProcess,
    pub(crate) cdp: CdpClient,
    pub(crate) server: LoopbackServer,
}

impl SandboxPage {
    pub(crate) async fn boot(
        width: u32,
        height: u32,
        timeout_ms: u64,
        user_files: HashMap<String, String>,
    ) -> T2aResult<Self> {
        let server = LoopbackServer::start().await?;
        if !user_files.is_empty() {
            server.set_user_files(user_files);
        }
        let launch_cfg = ChromiumLaunchConfig {
            startup_timeout_ms: timeout_ms.clamp(5_000, 30_000),
            ..ChromiumLaunchConfig::default()
        };
        let browser = ChromiumProcess::launch(&launch_cfg).await?;
        let cdp = match CdpClient::connect_and_attach(browser.ws_url(), server.port()).await {
            Ok(c) => c,
            Err(err) => {
                let mut b = browser;
                b.shutdown().await;
                return Err(err);
            }
        };

        let page = Self {
            browser,
            cdp,
            server,
        };
        if let Err(err) = page.initialize_runtime(width, height, timeout_ms).await {
            page.close().await;
            return Err(err);
        }
        Ok(page)
    }

    async fn initialize_runtime(&self, width: u32, height: u32, timeout_ms: u64) -> T2aResult<()> {
        let dur = Duration::from_millis(timeout_ms.max(5_000));
        self.cdp.set_viewport(width, height).await?;
        self.cdp.navigate(&self.server.base_url(), dur).await?;
        self.cdp
            .wait_for_expr(
                "Boolean(globalThis.__T2A_SANDBOX_READY__ || globalThis.__T2A_SANDBOX_BOOT_ERROR__)",
                dur,
            )
            .await?;
        let boot_error: Option<String> = self
            .cdp
            .evaluate_json(
                "globalThis.__T2A_SANDBOX_BOOT_ERROR__ ?? null",
                Duration::from_secs(5),
            )
            .await?;
        if let Some(err) = boot_error {
            return Err(T2aError::Sandbox(format!("sandbox boot failed: {err}")));
        }
        Ok(())
    }

    pub(crate) async fn close(mut self) {
        self.cdp.close_browser().await;
        self.server.shutdown();
        self.browser.shutdown().await;
    }
}
