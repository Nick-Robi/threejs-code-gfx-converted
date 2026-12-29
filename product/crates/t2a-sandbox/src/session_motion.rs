use super::SandboxSession;
use std::time::Duration;
use t2a_types::{MotionInfo, MotionSample, T2aResult};

impl SandboxSession {
    pub async fn motion_info(&self) -> T2aResult<Option<MotionInfo>> {
        self.page
            .cdp
            .evaluate_json(
                "globalThis.__T2A_RUST_BRIDGE__.motionInfo()",
                Duration::from_secs(30),
            )
            .await
    }

    pub async fn motion_frame(&self, index: usize) -> T2aResult<Vec<MotionSample>> {
        self.page
            .cdp
            .evaluate_json(
                &format!("globalThis.__T2A_RUST_BRIDGE__.motionFrame({index})"),
                Duration::from_secs(60),
            )
            .await
    }
}
