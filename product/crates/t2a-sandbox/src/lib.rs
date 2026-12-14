mod bake;
pub mod browser;
pub mod capture;
pub mod cdp;
mod cdp_events;
mod cdp_frame;
mod discovery;
mod glb_split;
mod page;
pub mod server;
mod server_assets;
pub mod session;

pub const CRATE_NAME: &str = "t2a-sandbox";

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub use browser::{discover_chromium_binary, ChromiumLaunchConfig, ChromiumProcess};
pub use capture::{
    capture_glb_showcase_renders, capture_glb_views, pass_dir_name, CaptureViewsOptions,
    CapturedViewFiles,
};
pub use cdp::{is_sandbox_url_allowed, CdpClient};
pub use cdp_frame::parse_cdp_frame;
pub use server::{resolve_sandbox_assets_dir, LoopbackServer};
pub use session::{
    probe_browser_gpu, probe_browser_gpu_detailed, ExtractSceneOptions, SandboxLaunchOptions,
    SandboxSession,
};
