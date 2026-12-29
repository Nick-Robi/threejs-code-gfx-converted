use std::collections::{HashMap, HashSet};

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;

use crate::server::LoopbackServer;

type ExtractedGlbImage = (String, String, Vec<u8>);
type SplitGlbImages = (serde_json::Value, Vec<ExtractedGlbImage>);

pub(crate) fn register_split_glb_assets(
    server: &LoopbackServer,
    glb_bytes: Vec<u8>,
    prefix: &str,
) -> (String, Vec<String>) {
    if let Some((stripped_glb, images)) = try_split_glb_images(&glb_bytes, prefix) {
        let mut keys = Vec::with_capacity(images.len() + 1);
        let mut urls_by_key = HashMap::with_capacity(images.len());
        for (key, mime, data) in images {
            let url = server.register_asset(key.clone(), data, &mime);
            urls_by_key.insert(key.clone(), url);
            keys.push(key);
        }
        if let Some(final_glb) = rewrite_glb_image_uris(&stripped_glb, &urls_by_key) {
            let main_key = format!("{prefix}.glb");
            let main_url = server.register_asset(main_key.clone(), final_glb, "model/gltf-binary");
            keys.push(main_key);
            return (main_url, keys);
        }
        for k in &keys {
            server.remove_asset(k);
        }
    }
    let main_key = format!("{prefix}.glb");
    let main_url = server.register_asset(main_key.clone(), glb_bytes, "model/gltf-binary");
    (main_url, vec![main_key])
}

fn try_split_glb_images(glb: &[u8], prefix: &str) -> Option<SplitGlbImages> {
    if glb.len() < 28
        || &glb[0..4] != b"glTF"
        || u32::from_le_bytes(glb[4..8].try_into().ok()?) != 2
    {
        return None;
    }
    let json_len = u32::from_le_bytes(glb[12..16].try_into().ok()?) as usize;
    if &glb[16..20] != b"JSON" || 20 + json_len + 8 > glb.len() {
        return None;
    }
    let c1 = 20 + json_len;
    let bin_len = u32::from_le_bytes(glb[c1..c1 + 4].try_into().ok()?) as usize;
    if &glb[c1 + 4..c1 + 8] != b"BIN\0" || c1 + 8 + bin_len > glb.len() {
        return None;
    }
    let bin = &glb[c1 + 8..c1 + 8 + bin_len];
    let mut root: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).ok()?;
    let uses_packed_ext = root
        .get("extensionsUsed")
        .and_then(|v| v.as_array())
        .is_some_and(|exts| {
            exts.iter().filter_map(|e| e.as_str()).any(|e| {
                matches!(
                    e,
                    "EXT_meshopt_compression" | "KHR_meshopt_compression" | "KHR_texture_basisu"
                )
            })
        });
    if uses_packed_ext {
        return None;
    }
    let used_by_acc: HashSet<usize> = root
        .get("accessors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("bufferView").and_then(|x| x.as_u64()).map(|n| n as usize))
                .collect()
        })
        .unwrap_or_default();
    let bvs_snapshot = root.get("bufferViews")?.as_array()?.clone();
    let mut img_bvs = HashSet::new();
    let mut extracted = Vec::new();
    {
        let imgs = root.get_mut("images")?.as_array_mut()?;
        for (idx, img) in imgs.iter_mut().enumerate() {
            let Some(bv_idx) = img
                .get("bufferView")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
            else {
                continue;
            };
            if used_by_acc.contains(&bv_idx) || bv_idx >= bvs_snapshot.len() {
                continue;
            }
            let bv = &bvs_snapshot[bv_idx];
            let off = bv.get("byteOffset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let len = bv.get("byteLength").and_then(|x| x.as_u64())? as usize;
            if off + len > bin.len() {
                return None;
            }
            let mime = img
                .get("mimeType")
                .and_then(|x| x.as_str())
                .unwrap_or("image/png")
                .to_string();
            let ext = if mime.contains("webp") {
                "webp"
            } else if mime.contains("jpeg") {
                "jpg"
            } else {
                "png"
            };
            let key = format!("{prefix}-img-{idx}.{ext}");
            extracted.push((key.clone(), mime, bin[off..off + len].to_vec()));
            img_bvs.insert(bv_idx);
            if let Some(obj) = img.as_object_mut() {
                obj.remove("bufferView");
                obj.insert(
                    "uri".to_string(),
                    serde_json::Value::String(format!("__t2a_key__:{key}")),
                );
            }
        }
    }
    if extracted.is_empty() {
        return None;
    }
    let mut new_bin = Vec::new();
    if let Some(bvs) = root.get_mut("bufferViews").and_then(|v| v.as_array_mut()) {
        for (idx, bv) in bvs.iter_mut().enumerate() {
            let Some(obj) = bv.as_object_mut() else {
                continue;
            };
            if img_bvs.contains(&idx) {
                obj.insert("byteOffset".to_string(), serde_json::json!(0));
                obj.insert("byteLength".to_string(), serde_json::json!(0));
                continue;
            }
            let off = obj.get("byteOffset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let len = obj.get("byteLength").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            if off + len > bin.len() {
                return None;
            }
            let pad = (4 - (new_bin.len() % 4)) % 4;
            new_bin.resize(new_bin.len() + pad, 0);
            let new_off = new_bin.len();
            new_bin.extend_from_slice(&bin[off..off + len]);
            obj.insert("byteOffset".to_string(), serde_json::json!(new_off));
        }
    }
    let bin_pad = (4 - (new_bin.len() % 4)) % 4;
    new_bin.resize(new_bin.len() + bin_pad, 0);
    if let Some(buf0) = root
        .get_mut("buffers")
        .and_then(|v| v.as_array_mut())
        .and_then(|a| a.get_mut(0))
        .and_then(|b| b.as_object_mut())
    {
        buf0.insert("byteLength".to_string(), serde_json::json!(new_bin.len()));
    }
    root.as_object_mut()?.insert(
        "__t2a_bin_b64".to_string(),
        serde_json::Value::String(BASE64_STANDARD.encode(&new_bin)),
    );
    Some((root, extracted))
}

fn rewrite_glb_image_uris(
    template: &serde_json::Value,
    urls_by_key: &HashMap<String, String>,
) -> Option<Vec<u8>> {
    let mut root = template.clone();
    let bin_b64 = root
        .as_object_mut()?
        .remove("__t2a_bin_b64")?
        .as_str()?
        .to_string();
    let bin = BASE64_STANDARD.decode(bin_b64).ok()?;
    if let Some(imgs) = root.get_mut("images").and_then(|v| v.as_array_mut()) {
        for img in imgs {
            if let Some(uri) = img
                .get("uri")
                .and_then(|u| u.as_str())
                .and_then(|s| s.strip_prefix("__t2a_key__:"))
            {
                let url = urls_by_key.get(uri)?.clone();
                img.as_object_mut()?
                    .insert("uri".to_string(), serde_json::Value::String(url));
            }
        }
    }
    let mut json_bytes = serde_json::to_vec(&root).ok()?;
    let json_pad = (4 - (json_bytes.len() % 4)) % 4;
    json_bytes.resize(json_bytes.len() + json_pad, b' ');
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Some(out)
}
