use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use serde_json::json;
use t2a_types::{
    BakeChannelKind, PrepareBakeGroupsPayload, PrepareBakeGroupsResponse, RawBakedAovBuffers,
    RawBakedAovMeta, T2aError, T2aResult,
};

use crate::page::SandboxPage;
use crate::server::LoopbackServer;

static BATCH_COUNTER: AtomicU64 = AtomicU64::new(1);

fn bytes_to_f32_le(bytes: &[u8], expected_floats: usize, label: &str) -> T2aResult<Vec<f32>> {
    if !bytes.len().is_multiple_of(4) {
        return Err(T2aError::Sandbox(format!(
            "AOV channel {label} byte length {} is not a multiple of 4",
            bytes.len()
        )));
    }
    let floats: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&chunk| f32::from_le_bytes(chunk))
        .collect();
    if floats.len() != expected_floats {
        return Err(T2aError::Sandbox(format!(
            "AOV channel {label} float count mismatch: got {}, expected {expected_floats}",
            floats.len()
        )));
    }
    Ok(floats)
}

fn decode_aov_channel(
    server: &LoopbackServer,
    uploaded: bool,
    upload_key: &str,
    b64_fallback: Option<&str>,
    expected_floats: usize,
    label: &str,
) -> T2aResult<Vec<f32>> {
    if uploaded {
        let bytes = server.take_upload(upload_key).ok_or_else(|| {
            T2aError::Sandbox(format!(
                "missing uploaded binary buffer for AOV channel {label} ({upload_key})"
            ))
        })?;
        return bytes_to_f32_le(&bytes, expected_floats, label);
    }
    let b64 = b64_fallback.ok_or_else(|| {
        T2aError::Sandbox(format!("missing base64 fallback for AOV channel {label}"))
    })?;
    let bytes = BASE64_STANDARD
        .decode(b64)
        .map_err(|err| T2aError::Sandbox(format!("base64 decode failed for {label}: {err}")))?;
    bytes_to_f32_le(&bytes, expected_floats, label)
}

pub(crate) async fn prepare_bake_groups_on_page(
    page: &SandboxPage,
    payload: &PrepareBakeGroupsPayload,
    timeout_ms: u64,
) -> T2aResult<(String, PrepareBakeGroupsResponse)> {
    let batch_token = format!("aov-{}", BATCH_COUNTER.fetch_add(1, Ordering::Relaxed));
    let upload_base_url = format!("{}/upload/{batch_token}", page.server.base_url());

    let mut prepared = payload.clone();
    prepared.options.skip_browser_jfa = true;
    prepared.options.upload_base_url = Some(upload_base_url);

    let payload_bytes = serde_json::to_vec(&prepared)?;
    let asset_key = format!("bake-payload-{batch_token}.json");
    let payload_url =
        page.server
            .register_asset(asset_key.clone(), payload_bytes, "application/json");
    let url_json = serde_json::to_string(&payload_url)?;
    let expr = format!(
        "(async () => {{ \
            const res = await fetch({url_json}); \
            if (!res.ok) throw new Error('Failed to fetch bake payload: ' + res.status); \
            const body = await res.json(); \
            return globalThis.__T2A_RUST_BRIDGE__.prepareBakeGroups(body); \
        }})()"
    );

    let res: T2aResult<PrepareBakeGroupsResponse> = page
        .cdp
        .evaluate_json(&expr, Duration::from_millis(timeout_ms.max(60_000)))
        .await;
    page.server.remove_asset(&asset_key);
    let resp = res?;
    Ok((batch_token, resp))
}

pub(crate) async fn bake_material_raw_aov_on_page(
    page: &SandboxPage,
    prefix: &str,
    index: usize,
    timeout_ms: u64,
) -> T2aResult<(RawBakedAovMeta, RawBakedAovBuffers)> {
    let upload_base_url = format!("{}/upload/{prefix}", page.server.base_url());
    let opts_json = json!({
        "skipBrowserJfa": true,
        "uploadBaseUrl": upload_base_url
    })
    .to_string();
    let expr = format!("globalThis.__T2A_RUST_BRIDGE__.bakeMaterialRawAov({index}, {opts_json})");
    // WHY(platform): Chromium Mojo IPC caps Fetch.requestPaused bodies below 64-256 MiB AOV uploads.
    page.cdp.set_fetch_intercept_all(false).await?;
    let eval_res: T2aResult<RawBakedAovMeta> = page
        .cdp
        .evaluate_json(&expr, Duration::from_millis(timeout_ms.max(120_000)))
        .await;
    let restore_res = page.cdp.set_fetch_intercept_all(true).await;
    let meta = eval_res?;
    restore_res?;

    let expected_floats = (meta.bake_width as usize)
        .checked_mul(meta.bake_height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| T2aError::Sandbox("AOV texture dimensions overflow".to_string()))?;

    let base_color = decode_aov_channel(
        &page.server,
        meta.channels_uploaded,
        &format!("{prefix}/{index}/baseColor"),
        meta.base_color_b64.as_deref(),
        expected_floats,
        "baseColor",
    )?;
    let normal = decode_aov_channel(
        &page.server,
        meta.channels_uploaded,
        &format!("{prefix}/{index}/normal"),
        meta.normal_b64.as_deref(),
        expected_floats,
        "normal",
    )?;
    let orm = decode_aov_channel(
        &page.server,
        meta.channels_uploaded,
        &format!("{prefix}/{index}/orm"),
        meta.orm_b64.as_deref(),
        expected_floats,
        "orm",
    )?;
    let emissive = decode_aov_channel(
        &page.server,
        meta.channels_uploaded,
        &format!("{prefix}/{index}/emissive"),
        meta.emissive_b64.as_deref(),
        expected_floats,
        "emissive",
    )?;
    let coverage = decode_aov_channel(
        &page.server,
        meta.channels_uploaded,
        &format!("{prefix}/{index}/coverage"),
        meta.coverage_b64.as_deref(),
        expected_floats,
        "coverage",
    )?;

    let mut extra_channels = BTreeMap::new();
    for &kind in &meta.extra_channels {
        let chan_key = match kind {
            BakeChannelKind::Clearcoat => "clearcoat",
            BakeChannelKind::ClearcoatNormal => "clearcoatNormal",
            BakeChannelKind::Transmission => "transmission",
            BakeChannelKind::Sheen => "sheen",
            BakeChannelKind::Iridescence => "iridescence",
            BakeChannelKind::Anisotropy => "anisotropy",
            BakeChannelKind::Specular => "specular",
            _ => continue,
        };
        let buf = decode_aov_channel(
            &page.server,
            meta.channels_uploaded,
            &format!("{prefix}/{index}/{chan_key}"),
            meta.extra_channels_b64.get(&kind).map(String::as_str),
            expected_floats,
            chan_key,
        )?;
        extra_channels.insert(kind, buf);
    }

    let buffers = RawBakedAovBuffers {
        meta: meta.clone(),
        base_color,
        normal,
        orm,
        emissive,
        coverage,
        extra_channels,
    };
    Ok((meta, buffers))
}

pub(crate) async fn dispose_bake_groups_on_page(page: &SandboxPage) -> T2aResult<()> {
    let _: serde_json::Value = page
        .cdp
        .evaluate_json(
            "globalThis.__T2A_RUST_BRIDGE__.disposeBakeGroups()",
            Duration::from_secs(10),
        )
        .await?;
    Ok(())
}
