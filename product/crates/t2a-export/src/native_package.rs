use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::Path;

use gltf::binary::{Glb, Header};
use serde_json::{json, Value};
use t2a_ir::sha256_hex;
use t2a_types::{T2aError, T2aResult};

#[path = "native_geometry.rs"]
mod geometry;

const EXTENSION: &str = "T2A_native_materials";

fn error(e: impl std::fmt::Display) -> T2aError {
    T2aError::Export(format!("native glTF: {e}"))
}

fn array<'a>(v: &'a Value, k: &str) -> T2aResult<&'a [Value]> {
    v[k].as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| error(format!("missing {k} array")))
}

fn paths(manifest: &Value) -> T2aResult<BTreeSet<&str>> {
    let mut refs = Vec::new();
    for texture in array(manifest, "textures")? {
        refs.push(&texture["data"]);
    }
    for d in array(manifest, "draws")? {
        refs.extend([&d["vs"], &d["fs"], &d["indices"]]);
        for a in array(d, "attributes")? {
            refs.extend(array(a, "data")?);
        }
        for b in array(d, "bindings")? {
            if b["kind"] == "uniform" {
                refs.extend(array(b, "data")?);
            }
        }
    }
    refs.into_iter()
        .map(|v| {
            v.as_str()
                .ok_or_else(|| error("expected native file reference"))
        })
        .collect()
}

pub(super) fn read_verified(dir: &Path, name: &str) -> T2aResult<Vec<u8>> {
    let (hash, suffix) = name
        .strip_prefix("data/")
        .and_then(|n| n.split_once('.'))
        .ok_or_else(|| error("bad file path"))?;
    if !matches!(suffix, "bin" | "wgsl")
        || hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(error("invalid digest or file type"));
    }
    let path = dir.join(name).canonicalize()?;
    if !path.starts_with(dir) {
        return Err(error("path outside material output"));
    }
    let bytes = fs::read(path)?;
    if bytes.is_empty() || sha256_hex(&bytes) != hash {
        return Err(error("resource checksum mismatch"));
    }
    Ok(bytes)
}

pub fn write(dir: &Path, manifest: &Value, canonical: &Path) -> T2aResult<()> {
    let dir = dir.canonicalize()?;
    let input = fs::read(canonical)?;
    let mut glb = Glb::from_slice(&input).map_err(error)?;
    let root: Value = serde_json::from_slice(&glb.json)?;
    let bin = glb
        .bin
        .take()
        .ok_or_else(|| error("missing binary buffer"))?
        .into_owned();
    if array(&root, "buffers")?.len() != 1
        || !root["buffers"][0]["uri"].is_null()
        || root["buffers"][0]["byteLength"]
            .as_u64()
            .is_none_or(|n| (bin.len() as u64).checked_sub(n).is_none_or(|p| p > 3))
        || root["images"]
            .as_array()
            .is_some_and(|images| images.iter().any(|i| !i["uri"].is_null()))
        || !root["extensions"][EXTENSION].is_null()
    {
        return Err(error("expected a self-contained canonical model"));
    }
    emit(&dir, manifest, root, bin, false)
}

pub fn write_raw(dir: &Path, manifest: &Value) -> T2aResult<()> {
    let root = json!({"asset":{"version":"2.0","generator":"Three2Asset raw components"},"bufferViews":[],"buffers":[{}]});
    emit(&dir.canonicalize()?, manifest, root, Vec::new(), true)
}

fn emit(
    dir: &Path,
    manifest: &Value,
    mut root: Value,
    mut bin: Vec<u8>,
    raw: bool,
) -> T2aResult<()> {
    let mut files = json!({});
    let views = root["bufferViews"]
        .as_array_mut()
        .ok_or_else(|| error("missing views"))?;
    for name in paths(manifest)? {
        let bytes = read_verified(dir, name)?;
        bin.resize(bin.len().next_multiple_of(4), 0);
        files[name] = json!(views.len());
        views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":bytes.len()}));
        bin.extend_from_slice(&bytes);
    }
    if raw {
        geometry::populate(&mut root, &files, &bin, manifest)?;
    }
    root["buffers"][0]["byteLength"] = json!(bin.len());
    if root["extensionsUsed"].is_null() {
        root["extensionsUsed"] = json!([]);
    }
    let used = root["extensionsUsed"]
        .as_array_mut()
        .ok_or_else(|| error("invalid extensionsUsed"))?;
    if used.iter().any(|e| e == EXTENSION) {
        return Err(error("already contains native data"));
    }
    used.push(json!(EXTENSION));
    if !root["extensions"].is_null() && !root["extensions"].is_object() {
        return Err(error("invalid extension table"));
    }
    root["extensions"][EXTENSION] = json!({"manifest":manifest,"files":files});
    let json = serde_json::to_vec(&root)?;
    if 28 + json.len().next_multiple_of(4) + bin.len().next_multiple_of(4) > u32::MAX as usize {
        return Err(error("GLB exceeds the 4 GiB format limit"));
    }
    let glb = Glb {
        header: Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: Cow::Owned(json),
        bin: Some(Cow::Borrowed(&bin)),
    };
    glb.to_writer(File::create(dir.join("asset.glb"))?)
        .map_err(error)?;
    root["buffers"][0]["uri"] = json!("asset.bin");
    fs::write(dir.join("asset.bin"), &bin)?;
    fs::write(dir.join("asset.gltf"), serde_json::to_vec_pretty(&root)?)?;
    Ok(())
}
