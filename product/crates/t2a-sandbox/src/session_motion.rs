use super::SandboxSession;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::time::Duration;
use t2a_types::{MotionInfo, MotionSample, T2aError, T2aResult};

impl SandboxSession {
    pub async fn native_frame(&self, index: usize) -> T2aResult<serde_json::Value> {
        self.page
            .cdp
            .evaluate_json(
                &format!("globalThis.__T2A_RUST_BRIDGE__.captureNative({index})"),
                Duration::from_secs(120),
            )
            .await
    }

    pub async fn native_blob(&self, id: u32, length: usize) -> T2aResult<Vec<u8>> {
        if !(1..=268_435_456).contains(&length) {
            return Err(T2aError::Sandbox("invalid native buffer size".into()));
        }
        let mut bytes = Vec::with_capacity(length);
        while bytes.len() < length {
            let offset = bytes.len();
            let chunk = (length - offset).min(3 * 1024 * 1024);
            let encoded: String = self
                .page
                .cdp
                .evaluate_json(
                    &format!("globalThis.__T2A_RUST_BRIDGE__.nativeBlob({id},{offset},{chunk})"),
                    Duration::from_secs(60),
                )
                .await?;
            STANDARD
                .decode_vec(encoded, &mut bytes)
                .map_err(|e| T2aError::Sandbox(e.to_string()))?;
            if bytes.len() != offset + chunk {
                return Err(T2aError::Sandbox("truncated native buffer".into()));
            }
        }
        Ok(bytes)
    }

    pub async fn native_close(&self) -> T2aResult<()> {
        self.page
            .cdp
            .evaluate_json(
                "globalThis.__T2A_RUST_BRIDGE__.nativeClose()",
                Duration::from_secs(30),
            )
            .await
    }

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
