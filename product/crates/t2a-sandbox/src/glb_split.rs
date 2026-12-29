use std::collections::{HashMap, HashSet};

use crate::server::LoopbackServer;

type ExtractedGlbImage = (String, String, Vec<u8>);
struct GlbTemplate {
    root: serde_json::Value,
    bin: Vec<u8>,
}
type SplitGlbImages = (GlbTemplate, Vec<ExtractedGlbImage>);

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
        if let Some(final_glb) = rewrite_glb_image_uris(stripped_glb, &urls_by_key) {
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

fn view_bytes<'a>(
    bin: &'a [u8],
    view: &serde_json::Map<String, serde_json::Value>,
) -> Option<&'a [u8]> {
    let offset = match view.get("byteOffset") {
        Some(n) => usize::try_from(n.as_u64()?).ok()?,
        None => 0,
    };
    let len = usize::try_from(view.get("byteLength")?.as_u64()?).ok()?;
    bin.get(offset..offset.checked_add(len)?)
}

fn try_split_glb_images(glb: &[u8], prefix: &str) -> Option<SplitGlbImages> {
    if glb.len() < 28
        || &glb[0..4] != b"glTF"
        || u32::from_le_bytes(glb[4..8].try_into().ok()?) != 2
    {
        return None;
    }
    let json_len = u32::from_le_bytes(glb[12..16].try_into().ok()?) as usize;
    if &glb[16..20] != b"JSON" || json_len > glb.len() - 28 {
        return None;
    }
    let c1 = 20 + json_len;
    let bin_len = u32::from_le_bytes(glb[c1..c1 + 4].try_into().ok()?) as usize;
    if &glb[c1 + 4..c1 + 8] != b"BIN\0" || bin_len > glb.len() - c1 - 8 {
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
                .filter_map(|a| {
                    a.get("bufferView")
                        .and_then(|x| x.as_u64())
                        .map(|n| n as usize)
                })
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
            let bytes = view_bytes(bin, bv.as_object()?)?;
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
            extracted.push((key.clone(), mime, bytes.to_vec()));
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
            let bytes = view_bytes(bin, obj)?;
            let pad = (4 - (new_bin.len() % 4)) % 4;
            new_bin.resize(new_bin.len() + pad, 0);
            let new_off = new_bin.len();
            new_bin.extend_from_slice(bytes);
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
    root.as_object_mut()?.remove("__t2a_bin_b64");
    Some((GlbTemplate { root, bin: new_bin }, extracted))
}

fn rewrite_glb_image_uris(
    GlbTemplate { mut root, bin }: GlbTemplate,
    urls_by_key: &HashMap<String, String>,
) -> Option<Vec<u8>> {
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
    let total = 28usize
        .checked_add(json_bytes.len())?
        .checked_add(bin.len())?;
    let total_len = u32::try_from(total).ok()?;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total_len.to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Some(out)
}

#[cfg(test)]
mod audit_sandbox {
    use super::*;
    use serde_json::json;

    fn sample(image_offset: u64, vertex_offset: u64) -> Vec<u8> {
        let mut json = serde_json::to_vec(&json!({
            "__t2a_bin_b64": "stale",
            "buffers": [{"byteLength": 8}],
            "images": [{"bufferView": 0}],
            "bufferViews": [
                {"byteOffset": image_offset, "byteLength": 2},
                {"byteOffset": vertex_offset, "byteLength": 3}
            ]
        }))
        .unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bytes = b"glTF".to_vec();
        bytes.extend(2u32.to_le_bytes());
        bytes.extend((36 + json.len() as u32).to_le_bytes());
        bytes.extend((json.len() as u32).to_le_bytes());
        bytes.extend(b"JSON");
        bytes.extend(json);
        bytes.extend(8u32.to_le_bytes());
        bytes.extend(b"BIN\0");
        bytes.extend([1, 2, 0, 0, 3, 4, 5, 0]);
        bytes
    }

    #[test]
    fn invalid_image_range_declines_split() {
        assert!(try_split_glb_images(&sample(7, 4), "test").is_none());
        assert!(try_split_glb_images(&sample(u64::MAX, 4), "test").is_none());
    }

    #[test]
    fn invalid_retained_range_declines_split() {
        assert!(try_split_glb_images(&sample(0, 6), "test").is_none());
        assert!(try_split_glb_images(&sample(0, u64::MAX), "test").is_none());
    }

    #[test]
    fn compacted_bin_survives_uri_rewrite() {
        let (template, images) = try_split_glb_images(&sample(0, 4), "test").unwrap();
        assert_eq!(images[0].2, [1, 2]);
        let urls = HashMap::from([(images[0].0.clone(), "local.png".to_string())]);
        let bytes = rewrite_glb_image_uris(template, &urls).unwrap();
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let root: serde_json::Value = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
        assert!(root.get("__t2a_bin_b64").is_none());
        assert_eq!(root["images"][0]["uri"], "local.png");
        assert_eq!(root["bufferViews"][1]["byteOffset"], 0);
        assert_eq!(&bytes[28 + len..], &[3, 4, 5, 0]);
    }
}
